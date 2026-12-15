use super::providers::ProviderConfig;
use reqwest::blocking::{Client, Response};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    #[serde(default = "complete_by_default")]
    pub status: MessageStatus,
}

fn complete_by_default() -> MessageStatus {
    MessageStatus::Complete
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MessageStatus {
    Streaming,
    Complete,
    Stopped,
    Interrupted,
}

pub fn build_chat_request(
    provider: &ProviderConfig,
    messages: &[ChatMessage],
) -> Result<serde_json::Value, String> {
    super::providers::validate(provider)?;
    let messages: Vec<_> = messages
        .iter()
        .filter(|message| message.status != MessageStatus::Streaming)
        .map(|message| {
            serde_json::json!({
                "role": message.role,
                "content": message.content
            })
        })
        .collect();
    Ok(serde_json::json!({
        "model": provider.model,
        "messages": messages,
        "stream": true,
        "temperature": provider.temperature,
        "top_p": provider.top_p,
        "max_tokens": provider.max_tokens
    }))
}

pub async fn send_chat_async(
    provider: &ProviderConfig,
    messages: &[ChatMessage],
) -> Result<reqwest::Response, String> {
    let mut client_builder = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(provider.timeout_seconds));
    if let Some((host, addresses)) = super::providers::remote_provider_dns_pin(provider)? {
        client_builder = client_builder.resolve_to_addrs(&host, &addresses);
    }
    let client = client_builder
        .build()
        .map_err(|e| format!("Could not create HTTP client: {e}"))?;
    let mut request = client.post(format!(
        "{}/chat/completions",
        provider.base_url.trim_end_matches('/')
    ));
    if let Some(key) = super::providers::provider_api_key(provider)? {
        request = request.bearer_auth(key);
    }
    for (name, value) in &provider.custom_headers {
        if !name.trim().is_empty() {
            request = request.header(name.as_str(), value.as_str());
        }
    }
    let body = build_chat_request(provider, messages)?;
    request
        .json(&body)
        .send()
        .await
        .map_err(classify_reqwest_error)
}

pub fn send_chat_blocking(
    provider: &ProviderConfig,
    messages: &[ChatMessage],
) -> Result<Response, String> {
    let mut client_builder = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(provider.timeout_seconds));
    if let Some((host, addresses)) = super::providers::remote_provider_dns_pin(provider)? {
        client_builder = client_builder.resolve_to_addrs(&host, &addresses);
    }
    let client = client_builder
        .build()
        .map_err(|e| format!("Could not create HTTP client: {e}"))?;
    let mut request = client.post(format!(
        "{}/chat/completions",
        provider.base_url.trim_end_matches('/')
    ));
    if let Some(key) = super::providers::provider_api_key(provider)? {
        request = request.bearer_auth(key);
    }
    for (name, value) in &provider.custom_headers {
        if !name.trim().is_empty() {
            request = request.header(name.as_str(), value.as_str());
        }
    }
    let body = build_chat_request(provider, messages)?;
    request.json(&body).send().map_err(classify_reqwest_error)
}

pub fn classify_reqwest_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "Request timeout".into()
    } else if error.is_connect() {
        "Connection refused or host unreachable".into()
    } else if error.is_decode() {
        "Invalid response".into()
    } else {
        format!("Network error: {error}")
    }
}

#[derive(Default)]
pub struct SseParser {
    buffer: Vec<u8>,
}

impl SseParser {
    pub fn push(&mut self, chunk: &[u8]) -> (Vec<String>, bool) {
        self.buffer.extend_from_slice(chunk);
        let mut deltas = Vec::new();
        let mut done = false;
        while let Some((start, end)) = event_delimiter(&self.buffer) {
            let event = self.buffer[..start].to_vec();
            self.buffer.drain(..end);
            let (mut event_deltas, event_done) = parse_sse_event(&event);
            deltas.append(&mut event_deltas);
            done |= event_done;
        }
        (deltas, done)
    }

    pub fn finish(&mut self) -> (Vec<String>, bool) {
        if self.buffer.is_empty() {
            return (Vec::new(), false);
        }
        let event = std::mem::take(&mut self.buffer);
        parse_sse_event(&event)
    }
}

fn event_delimiter(bytes: &[u8]) -> Option<(usize, usize)> {
    let lf = bytes.windows(2).position(|pair| pair == b"\n\n");
    let crlf = bytes.windows(4).position(|part| part == b"\r\n\r\n");
    match (lf, crlf) {
        (Some(lf), Some(crlf)) if crlf <= lf => Some((crlf, crlf + 4)),
        (Some(lf), _) => Some((lf, lf + 2)),
        (None, Some(crlf)) => Some((crlf, crlf + 4)),
        (None, None) => None,
    }
}

fn parse_sse_event(bytes: &[u8]) -> (Vec<String>, bool) {
    let Ok(event) = std::str::from_utf8(bytes) else {
        return (Vec::new(), false);
    };
    let mut data_lines = Vec::new();
    for line in event.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(data) = line.strip_prefix("data:") {
            data_lines.push(data.strip_prefix(' ').unwrap_or(data));
        }
    }
    if data_lines.is_empty() {
        return (Vec::new(), false);
    }
    let data = data_lines.join("\n");
    if data.trim() == "[DONE]" {
        return (Vec::new(), true);
    }
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(&data) {
        let content = value.pointer("/choices/0/delta/content");
        let deltas = match content {
            Some(serde_json::Value::String(text)) => vec![text.clone()],
            Some(serde_json::Value::Array(parts)) => parts
                .iter()
                .filter_map(|part| part.get("text").and_then(|text| text.as_str()))
                .map(str::to_string)
                .collect(),
            _ => Vec::new(),
        };
        (deltas, false)
    } else {
        (Vec::new(), false)
    }
}

#[cfg(test)]
mod sse_tests {
    use super::*;

    #[test]
    fn handles_utf8_split_between_chunks() {
        let mut parser = SseParser::default();
        let event = "data: {\"choices\":[{\"delta\":{\"content\":\"🦀\"}}]}\n\n";
        let bytes = event.as_bytes();
        let split = bytes.iter().position(|byte| *byte == 0x9f).unwrap() + 1;
        let (first, done) = parser.push(&bytes[..split]);
        assert!(first.is_empty());
        assert!(!done);
        let (second, done) = parser.push(&bytes[split..]);
        assert_eq!(second, vec!["🦀"]);
        assert!(!done);
    }

    #[test]
    fn preserves_last_delta_before_done_and_flushes_final_event() {
        let mut parser = SseParser::default();
        let (deltas, done) = parser
            .push(b"data: {\"choices\":[{\"delta\":{\"content\":\"last\"}}]}\n\ndata: [DONE]\n\n");
        assert_eq!(deltas, vec!["last"]);
        assert!(done);

        let (deltas, done) =
            parser.push(b"data: {\"choices\":[{\"delta\":{\"content\":\"tail\"}}]}");
        assert!(deltas.is_empty());
        assert!(!done);
        let (deltas, done) = parser.finish();
        assert_eq!(deltas, vec!["tail"]);
        assert!(!done);
    }

    #[test]
    fn accepts_crlf_event_boundaries() {
        let mut parser = SseParser::default();
        let (deltas, done) = parser.push(
            b"data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\r\n\r\ndata: [DONE]\r\n\r\n",
        );
        assert_eq!(deltas, vec!["ok"]);
        assert!(done);
    }
}

pub fn parse_sse_delta(chunk: &str) -> Vec<String> {
    let mut parser = SseParser::default();
    let (mut deltas, _) = parser.push(chunk.as_bytes());
    let (mut final_deltas, _) = parser.finish();
    deltas.append(&mut final_deltas);
    deltas
}

pub fn parse_chat_response(body: &serde_json::Value) -> Result<String, String> {
    body.pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| "Invalid response: missing choices[0].message.content".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_real_chat_payload() {
        let provider = super::super::providers::ProviderConfig {
            model: "test-model".into(),
            ..super::super::providers::ProviderConfig::default()
        };
        let messages = vec![ChatMessage {
            role: "user".into(),
            content: "Hello".into(),
            status: MessageStatus::Complete,
        }];
        let body = build_chat_request(&provider, &messages).unwrap();
        assert_eq!(body["model"], "test-model");
        assert_eq!(body["messages"][0]["content"], "Hello");
        assert!(body["messages"][0].get("status").is_none());
        assert_eq!(body["stream"], true);
    }

    #[test]
    fn excludes_incomplete_assistant_placeholder_from_request() {
        let provider = super::super::providers::ProviderConfig {
            model: "test-model".into(),
            ..super::super::providers::ProviderConfig::default()
        };
        let messages = vec![
            ChatMessage {
                role: "user".into(),
                content: "Question".into(),
                status: MessageStatus::Complete,
            },
            ChatMessage {
                role: "assistant".into(),
                content: String::new(),
                status: MessageStatus::Streaming,
            },
        ];
        let body = build_chat_request(&provider, &messages).unwrap();
        assert_eq!(body["messages"].as_array().unwrap().len(), 1);
        assert_eq!(body["messages"][0]["role"], "user");
    }

    #[test]
    fn parses_sse_delta() {
        let chunk = "data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\ndata: [DONE]\n";
        assert_eq!(parse_sse_delta(chunk), vec!["Hello"]);
    }

    #[test]
    fn incremental_sse_handles_chunk_boundaries() {
        let mut parser = SseParser::default();
        let (first, done) = parser.push(b"data: {\"choices\":[{\"delta\":{");
        assert!(first.is_empty());
        assert!(!done);
        let (second, done) = parser.push(b"\"content\":\"Live\"}}]}\n\ndata: [DONE]\n\n");
        assert_eq!(second, vec!["Live"]);
        assert!(done);
    }

    #[test]
    fn sends_chat_request_to_mock_server() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 4096];
            let _ = stream.read(&mut buffer).unwrap();
            let body = r#"{"choices":[{"message":{"content":"Mock answer"}}]}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(response.as_bytes()).unwrap();
        });
        let provider = super::super::providers::ProviderConfig {
            base_url: format!("http://{address}/v1"),
            model: "mock-model".into(),
            ..super::super::providers::ProviderConfig::default()
        };
        let messages = vec![ChatMessage {
            role: "user".into(),
            content: "Hello".into(),
            status: MessageStatus::Complete,
        }];
        let response = send_chat_blocking(&provider, &messages).unwrap();
        assert_eq!(response.status().as_u16(), 200);
        server.join().unwrap();
    }

    #[test]
    fn chat_client_does_not_follow_provider_redirects() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            thread,
        };
        let destination = TcpListener::bind("127.0.0.1:0").unwrap();
        destination.set_nonblocking(true).unwrap();
        let destination_address = destination.local_addr().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 4096];
            let _ = stream.read(&mut buffer).unwrap();
            let response = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://{destination_address}/redirected\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(response.as_bytes()).unwrap();
        });
        let provider = super::super::providers::ProviderConfig {
            base_url: format!("http://{address}/v1"),
            model: "mock-model".into(),
            ..super::super::providers::ProviderConfig::default()
        };
        let messages = vec![ChatMessage {
            role: "user".into(),
            content: "Hello".into(),
            status: MessageStatus::Complete,
        }];

        let response = send_chat_blocking(&provider, &messages).unwrap();

        assert_eq!(response.status().as_u16(), 302);
        assert!(matches!(
            destination.accept(),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock
        ));
        server.join().unwrap();
    }

    #[test]
    fn parses_non_stream_response() {
        let body = serde_json::json!({"choices":[{"message":{"content":"Answer"}}]});
        assert_eq!(parse_chat_response(&body).unwrap(), "Answer");
    }
}
