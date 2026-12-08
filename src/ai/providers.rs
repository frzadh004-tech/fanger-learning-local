use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, time::Duration};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum ProviderKind {
    Local,
    Remote,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    pub name: String,
    pub kind: ProviderKind,
    pub base_url: String,
    pub model: String,
    pub timeout_seconds: u64,
    pub context_length: u32,
    pub max_tokens: u32,
    pub temperature: f32,
    pub top_p: f32,
    pub enabled: bool,
    pub is_default: bool,
    pub api_key_stored: bool,
    pub custom_headers: Vec<(String, String)>,
    pub last_test: Option<String>,
    #[serde(default)]
    pub test_history: Vec<String>,
    #[serde(default)]
    pub latency_ms: Option<u128>,
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self {
            id: "provider-1".into(),
            name: "Local llama.cpp".into(),
            kind: ProviderKind::Local,
            base_url: "http://127.0.0.1:8080/v1".into(),
            model: String::new(),
            timeout_seconds: 30,
            context_length: 4096,
            max_tokens: 1024,
            temperature: 0.7,
            top_p: 0.9,
            enabled: true,
            is_default: true,
            api_key_stored: false,
            custom_headers: Vec::new(),
            last_test: None,
            test_history: Vec::new(),
            latency_ms: None,
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ProviderStore {
    pub providers: Vec<ProviderConfig>,
    pub active_provider: Option<String>,
}

impl ProviderStore {
    pub fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|p| p.join("fanger-academy").join("providers.toml"))
    }
    pub fn load_with_error() -> (Self, Option<String>) {
        let Some(path) = Self::path() else {
            return (
                Self::default(),
                Some("Could not resolve configuration directory".into()),
            );
        };
        match path.try_exists() {
            Ok(false) => (Self::default(), None),
            Ok(true) => match Self::load_from_path(&path) {
                Ok(store) => (store, None),
                Err(error) => (
                    Self::default(),
                    Some(format!(
                        "Could not load provider configuration at {}: {error}",
                        path.display()
                    )),
                ),
            },
            Err(error) => (
                Self::default(),
                Some(format!(
                    "Could not inspect provider configuration at {}: {error}",
                    path.display()
                )),
            ),
        }
    }

    fn load_from_path(path: &std::path::Path) -> Result<Self, String> {
        let contents = fs::read_to_string(path).map_err(|error| error.to_string())?;
        toml::from_str(&contents).map_err(|error| error.to_string())
    }

    pub fn save(&self) -> Result<(), String> {
        let path =
            Self::path().ok_or_else(|| "Could not resolve configuration directory".to_string())?;
        self.save_to_path(&path)
    }

    fn save_to_path(&self, path: &std::path::Path) -> Result<(), String> {
        fs::create_dir_all(path.parent().ok_or("Provider path has no parent")?)
            .map_err(|e| e.to_string())?;
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
        fs::write(&temporary, text).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))
                .map_err(|e| e.to_string())?;
        }
        fs::rename(temporary, path).map_err(|e| e.to_string())
    }
}

pub fn validate(provider: &ProviderConfig) -> Result<(), String> {
    if provider.id.trim().is_empty() {
        return Err("Provider identifier cannot be empty".into());
    }
    if provider.name.trim().is_empty() {
        return Err("Provider name cannot be empty".into());
    }
    let url = reqwest::Url::parse(&provider.base_url).map_err(|_| "Invalid URL".to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("URL must use http or https".into());
    }
    if provider.model.trim().is_empty() {
        return Err("Missing model identifier".into());
    }
    if provider.timeout_seconds == 0 {
        return Err("Connection timeout must be greater than zero".into());
    }
    if !(0.0..=2.0).contains(&provider.temperature) {
        return Err("Temperature must be between 0 and 2".into());
    }
    if !(0.0..=1.0).contains(&provider.top_p) {
        return Err("Top-p must be between 0 and 1".into());
    }
    if provider.kind == ProviderKind::Remote && !provider.api_key_stored {
        return Err("Missing API key".into());
    }
    Ok(())
}

pub fn test_chat_completion(provider: &ProviderConfig) -> Result<String, String> {
    let messages = vec![super::client::ChatMessage {
        role: "user".into(),
        content: "Reply with OK.".into(),
        status: super::client::MessageStatus::Complete,
    }];
    let response = super::client::send_chat_blocking(provider, &messages)?;
    let status = response.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err("Authentication failed".into());
    }
    if status.as_u16() == 404 {
        return Err("Model not found or unsupported chat completions endpoint".into());
    }
    if !status.is_success() {
        return Err(format!("Chat completion returned HTTP {status}"));
    }
    let text = response
        .text()
        .map_err(|_| "Invalid chat completion response".to_string())?;
    if text.trim_start().starts_with("data:") || text.contains("\ndata:") {
        let deltas = super::client::parse_sse_delta(&text);
        if deltas.is_empty() {
            return Err("Streaming interrupted or unsupported SSE response".into());
        }
        return Ok(format!(
            "Chat completion successful; streamed {} characters",
            deltas.join("").len()
        ));
    }
    let body: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| "Invalid chat completion response".to_string())?;
    super::client::parse_chat_response(&body)?;
    Ok("Chat completion successful".into())
}

pub fn test_connection(provider: &ProviderConfig) -> Result<String, String> {
    validate(provider)?;
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(provider.timeout_seconds))
        .build()
        .map_err(|e| format!("Could not create HTTP client: {e}"))?;
    let mut url = provider.base_url.trim_end_matches('/').to_string();
    url.push_str("/models");
    let mut request = client.get(&url);
    if provider.kind == ProviderKind::Remote
        && let Ok(key) = super::secrets::get_api_key(&provider.id)
    {
        request = request.bearer_auth(key);
    }
    let response = request.send().map_err(|e| {
        if e.is_timeout() {
            "Request timeout".to_string()
        } else {
            format!("Connection refused or network error: {e}")
        }
    })?;
    let status = response.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err("Authentication failed".into());
    }
    if status.as_u16() == 404 {
        return Err("Unsupported endpoint: /models is unavailable; use manual model entry or a minimal chat completion test".into());
    }
    if !status.is_success() {
        return Err(format!("Server returned HTTP {status}"));
    }
    let body: serde_json::Value = response
        .json()
        .map_err(|_| "Unsupported endpoint response".to_string())?;
    let models = body
        .get("data")
        .and_then(|v| v.as_array())
        .map(|a| a.len())
        .unwrap_or(0);
    Ok(format!("Connection successful; {models} model(s) reported"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_url_and_empty_model() {
        let mut provider = ProviderConfig {
            base_url: "not a url".into(),
            ..ProviderConfig::default()
        };
        assert_eq!(validate(&provider).unwrap_err(), "Invalid URL");
        provider.base_url = "http://127.0.0.1:8080/v1".into();
        provider.model = String::new();
        assert_eq!(validate(&provider).unwrap_err(), "Missing model identifier");
    }

    #[test]
    fn rejects_empty_provider_identity() {
        let provider = ProviderConfig {
            name: "  ".into(),
            ..ProviderConfig::default()
        };
        assert_eq!(
            validate(&provider).unwrap_err(),
            "Provider name cannot be empty"
        );
    }

    #[test]
    fn provider_store_serializes_without_secrets() {
        let provider = ProviderConfig {
            api_key_stored: true,
            ..ProviderConfig::default()
        };
        let store = ProviderStore {
            providers: vec![provider],
            active_provider: Some("provider-1".into()),
        };
        let serialized = toml::to_string(&store).unwrap();
        assert!(serialized.contains("provider-1"));
        assert!(!serialized.contains("sk-"));
    }

    #[test]
    fn provider_configuration_persists_without_exposing_credentials() {
        let root = std::env::temp_dir().join(format!(
            "fanger-academy-provider-test-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let path = root.join("providers.toml");
        let store = ProviderStore {
            providers: vec![ProviderConfig {
                id: "local-test".into(),
                name: "Local test".into(),
                model: "test-model".into(),
                api_key_stored: true,
                ..ProviderConfig::default()
            }],
            active_provider: Some("local-test".into()),
        };
        store.save_to_path(&path).unwrap();
        let restored = ProviderStore::load_from_path(&path).unwrap();
        assert_eq!(restored.active_provider.as_deref(), Some("local-test"));
        assert_eq!(restored.providers[0].model, "test-model");
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.contains("api_key_stored = true"));
        assert!(!saved.contains("test-key-value"));
        fs::remove_dir_all(root).unwrap();
    }
}
