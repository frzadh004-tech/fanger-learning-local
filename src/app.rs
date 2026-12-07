use crate::{
    academies::CatalogState,
    ai::{
        AiStatus,
        client::{
            ChatMessage, MessageStatus, SseParser, classify_reqwest_error, parse_chat_response,
            send_chat_async,
        },
        conversations::{Conversation, ConversationStore},
        providers::{ProviderConfig, ProviderStore, test_chat_completion, test_connection},
    },
    database::Database,
    interaction,
    navigation::Screen,
    theme,
    ui::screens,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyModifiers, MouseEventKind,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap},
};
use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

pub(crate) enum ChatEvent {
    Delta {
        conversation_id: String,
        text: String,
    },
    Complete {
        conversation_id: String,
        text: String,
    },
    Stopped {
        conversation_id: String,
    },
    Interrupted {
        conversation_id: String,
        reason: String,
    },
}

pub struct App {
    database: Database,
    pub screen: Screen,
    pub ai_status: AiStatus,
    pub palette_open: bool,
    pub help_open: bool,
    pub search_open: bool,
    pub catalog_state: CatalogState,
    pub catalog_list_rect: Rect,
    pub catalog_list_offset: usize,
    pub catalog_form_rect: Rect,
    pub search: String,
    pub palette_input: String,
    pub message: String,
    pub provider_store: ProviderStore,
    pub provider_selected: usize,
    pub provider_status: String,
    pub help_search: String,
    pub help_selected: usize,
    pub help_scroll: u16,
    pub sidebar_rect: Rect,
    pub palette_rect: Rect,
    pub provider_action_pending: Option<ProviderConfig>,
    pub provider_form_open: bool,
    pub provider_form: Option<ProviderConfig>,
    pub provider_api_key: String,
    pub provider_field: usize,
    pub conversation_store: ConversationStore,
    pub conversation_selected: usize,
    pub chat_input: String,
    pub chat_status: String,
    pub chat_generating: bool,
    pub chat_rx: Option<Receiver<ChatEvent>>,
    pub chat_stop: Option<Arc<AtomicBool>>,
    pub active_chat_conversation_id: Option<String>,
    pub provider_form_rect: Rect,
    pub provider_header_input: String,
    pub settings: crate::settings::Settings,
    pub settings_selected: usize,
    pub settings_name_editing: bool,
    pub settings_name_backup: String,
    pub conversation_search: String,
    pub conversation_history: Vec<String>,
    pub chat_scroll: u16,
    pub rename_dialog: bool,
    pub rename_input: String,
    pub delete_dialog: bool,
    pub chat_input_history_index: Option<usize>,
    pub conversation_search_active: bool,
    pub tutor_conversation_rect: Rect,
}

impl App {
    pub fn new(database: Database) -> Result<Self, crate::database::DatabaseError> {
        let store = ProviderStore::load();
        let app = Self {
            database,
            screen: Screen::Dashboard,
            ai_status: AiStatus::Offline,
            palette_open: false,
            help_open: false,
            search_open: false,
            catalog_state: CatalogState::default(),
            catalog_list_rect: Rect::new(0, 0, 0, 0),
            catalog_list_offset: 0,
            catalog_form_rect: Rect::new(0, 0, 0, 0),
            search: String::new(),
            palette_input: String::new(),
            message: "Ready".into(),
            provider_store: store,
            provider_selected: 0,
            provider_status: "Provider configuration loaded".into(),
            help_search: String::new(),
            help_selected: 0,
            help_scroll: 0,
            sidebar_rect: Rect::new(0, 0, 0, 0),
            palette_rect: Rect::new(0, 0, 0, 0),
            provider_action_pending: None,
            provider_form_open: false,
            provider_form: None,
            provider_api_key: String::new(),
            provider_field: 0,
            conversation_store: ConversationStore::load(),
            conversation_selected: 0,
            chat_input: String::new(),
            chat_status: "No provider tested".into(),
            chat_generating: false,
            chat_rx: None,
            chat_stop: None,
            active_chat_conversation_id: None,
            provider_form_rect: Rect::new(0, 0, 0, 0),
            provider_header_input: String::new(),
            settings: crate::settings::Settings::load(),
            settings_selected: 0,
            settings_name_editing: false,
            settings_name_backup: String::new(),
            conversation_search: String::new(),
            conversation_history: Vec::new(),
            chat_scroll: 0,
            rename_dialog: false,
            rename_input: String::new(),
            delete_dialog: false,
            chat_input_history_index: None,
            conversation_search_active: false,
            tutor_conversation_rect: Rect::new(0, 0, 0, 0),
        };
        app.database().schema_version()?;
        Ok(app)
    }

    pub fn database(&self) -> &Database {
        &self.database
    }
}

pub fn run(database: Database) -> io::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        EnableMouseCapture,
        crossterm::event::EnableBracketedPaste
    )?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let mut app = App::new(database).map_err(io::Error::other)?;
    let tick = Duration::from_millis(250);
    let mut last_tick = Instant::now();
    loop {
        terminal.draw(|f| render(f, &mut app))?;
        if event::poll(tick)? {
            match event::read()? {
                Event::Key(key) => {
                    if handle_key(&mut app, key.code, key.modifiers)? {
                        break;
                    }
                }
                Event::Mouse(mouse) => {
                    if app.settings.mouse_enabled {
                        handle_mouse(&mut app, mouse.column, mouse.row, mouse.kind);
                    }
                }
                Event::Paste(text) => {
                    if app.screen == Screen::Tutor && app.settings.bracketed_paste {
                        app.chat_input.push_str(&text);
                    }
                }
                Event::Resize(_, _) => {}
                _ => {}
            }
        }
        poll_chat_events(&mut app);
        if last_tick.elapsed() >= tick {
            last_tick = Instant::now();
        }
    }
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture,
        crossterm::event::DisableBracketedPaste
    )?;
    terminal.show_cursor()?;
    Ok(())
}

fn poll_chat_events(app: &mut App) {
    let mut received_done = false;
    let mut latest_status = None;
    if let Some(rx) = &app.chat_rx {
        loop {
            match rx.try_recv() {
                Ok(event) => {
                    if apply_chat_event(&mut app.conversation_store, &event) {
                        received_done = true;
                    }
                    match event {
                        ChatEvent::Interrupted { reason, .. } => {
                            latest_status = Some(format!("Interrupted: {reason}"));
                            app.ai_status = AiStatus::Error;
                        }
                        ChatEvent::Stopped { .. } => {
                            latest_status =
                                Some("Generation stopped; partial response retained".into());
                            app.ai_status = AiStatus::Offline;
                        }
                        ChatEvent::Complete { .. } => {
                            latest_status = Some("Response complete".into());
                            app.ai_status = AiStatus::Ready;
                        }
                        ChatEvent::Delta { .. } => {}
                    }
                    if received_done {
                        break;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if let Some(conversation_id) = app.active_chat_conversation_id.as_ref() {
                        let event = ChatEvent::Interrupted {
                            conversation_id: conversation_id.clone(),
                            reason: "Generation worker ended unexpectedly".into(),
                        };
                        apply_chat_event(&mut app.conversation_store, &event);
                    }
                    latest_status =
                        Some("Interrupted: generation worker ended unexpectedly".into());
                    received_done = true;
                    break;
                }
            }
        }
    }
    if received_done {
        app.chat_generating = false;
        app.chat_rx = None;
        app.chat_stop = None;
        app.active_chat_conversation_id = None;
        app.chat_status = latest_status.unwrap_or_else(|| "Response ended".into());
        if let Err(error) = app.conversation_store.save() {
            app.chat_status = format!("{}; history save failed: {error}", app.chat_status);
        }
    }
}

fn apply_chat_event(store: &mut ConversationStore, event: &ChatEvent) -> bool {
    let (conversation_id, terminal) = match event {
        ChatEvent::Delta {
            conversation_id, ..
        } => (conversation_id, false),
        ChatEvent::Complete {
            conversation_id, ..
        }
        | ChatEvent::Stopped { conversation_id }
        | ChatEvent::Interrupted {
            conversation_id, ..
        } => (conversation_id, true),
    };
    let Some(conversation) = store
        .conversations
        .iter_mut()
        .find(|c| c.id == *conversation_id)
    else {
        return terminal;
    };
    let assistant = conversation
        .messages
        .iter_mut()
        .rev()
        .find(|m| m.role == "assistant" && m.status == MessageStatus::Streaming);
    match event {
        ChatEvent::Delta { text, .. } => {
            if let Some(message) = assistant {
                message.content.push_str(text);
            } else {
                conversation.messages.push(ChatMessage {
                    role: "assistant".into(),
                    content: text.clone(),
                    status: MessageStatus::Streaming,
                });
            }
        }
        ChatEvent::Complete { text, .. } => {
            if let Some(message) = assistant {
                if message.content.is_empty() {
                    message.content = text.clone();
                }
                message.status = MessageStatus::Complete;
            } else {
                conversation.messages.push(ChatMessage {
                    role: "assistant".into(),
                    content: text.clone(),
                    status: MessageStatus::Complete,
                });
            }
        }
        ChatEvent::Stopped { .. } => {
            if let Some(message) = assistant {
                message.status = MessageStatus::Stopped;
            }
        }
        ChatEvent::Interrupted { .. } => {
            if let Some(message) = assistant {
                message.status = MessageStatus::Interrupted;
            }
        }
    }
    terminal
}

fn copy_last_response(app: &mut App) {
    let Some(content) = app
        .conversation_store
        .conversations
        .get(app.conversation_selected)
        .and_then(|c| c.messages.iter().rev().find(|m| m.role == "assistant"))
        .map(|m| m.content.clone())
    else {
        app.chat_status = "No assistant response to copy".into();
        return;
    };
    use std::io::Write;
    let encoded = STANDARD.encode(content.as_bytes());
    let mut stdout = io::stdout().lock();
    if write!(stdout, "\x1b]52;c;{}\x07", encoded).is_ok() {
        let _ = stdout.flush();
        app.chat_status = "Response copied via terminal clipboard".into();
    } else {
        app.chat_status = "Clipboard unavailable; response remains in the chat".into();
    }
}

fn queue_prompt(app: &mut App, prompt: &str) {
    app.chat_input = prompt.to_string();
    send_chat(app);
}

fn retry_last(app: &mut App) {
    if app.chat_generating {
        app.chat_status = "Wait for the current response before retrying".into();
        return;
    }
    let Some(conv) = app
        .conversation_store
        .conversations
        .get_mut(app.conversation_selected)
    else {
        app.chat_status = "Select a conversation to retry".into();
        return;
    };
    let original = conv.clone();
    let Some(prompt) = prepare_retry(conv) else {
        app.chat_status = "No user message to retry".into();
        return;
    };
    app.chat_input = prompt;
    send_chat(app);
    if !app.chat_generating
        && let Some(conv) = app
            .conversation_store
            .conversations
            .get_mut(app.conversation_selected)
    {
        *conv = original;
    }
}

fn prepare_retry(conversation: &mut Conversation) -> Option<String> {
    if let Some(index) = conversation
        .messages
        .iter()
        .rposition(|message| message.role == "assistant")
    {
        conversation.messages.remove(index);
    }
    let index = conversation
        .messages
        .iter()
        .rposition(|message| message.role == "user")?;
    Some(conversation.messages.remove(index).content)
}

fn delete_last_message(app: &mut App) {
    if app.chat_generating {
        app.chat_status = "Wait for the current response before deleting messages".into();
        return;
    }
    if let Some(conv) = app
        .conversation_store
        .conversations
        .get_mut(app.conversation_selected)
    {
        conv.messages.pop();
        let _ = app.conversation_store.save();
        app.chat_status = "Last message deleted".into();
    }
}

fn toggle_setting(settings: &mut crate::settings::Settings, selected: usize) -> bool {
    match selected {
        0 => settings.notifications = !settings.notifications,
        1 => {
            settings.theme = if settings.theme == "Fanger Dark" {
                "Fanger Light".into()
            } else {
                "Fanger Dark".into()
            }
        }
        2 => settings.compact_layout = !settings.compact_layout,
        3 => settings.mouse_enabled = !settings.mouse_enabled,
        7 => {
            settings.max_history = if settings.max_history >= 200 {
                100
            } else {
                settings.max_history + 100
            }
        }
        8 => settings.ai_startup_status = !settings.ai_startup_status,
        _ => return false,
    }
    true
}

fn send_chat(app: &mut App) {
    if app.chat_generating {
        app.chat_status = "Generation already in progress".into();
        return;
    }
    let text = app.chat_input.trim().to_string();
    if text.is_empty() {
        app.chat_status = "Enter a message first".into();
        return;
    }
    let selected_id = app.provider_store.active_provider.clone().or_else(|| {
        app.provider_store
            .providers
            .iter()
            .find(|p| p.is_default)
            .map(|p| p.id.clone())
    });
    let Some(provider) = selected_id
        .and_then(|id| {
            app.provider_store
                .providers
                .iter()
                .find(|p| p.id == id)
                .cloned()
        })
        .or_else(|| app.provider_store.providers.first().cloned())
    else {
        app.chat_status = "No AI provider configured".into();
        return;
    };
    if !provider.enabled {
        app.chat_status = "Selected provider is disabled".into();
        return;
    }
    if app.conversation_store.conversations.is_empty() {
        let now = chrono::Utc::now().timestamp();
        app.conversation_store.conversations.push(Conversation {
            id: "conversation-1".into(),
            title: "New conversation".into(),
            created_at: now,
            updated_at: now,
            provider_name: provider.name.clone(),
            model_name: provider.model.clone(),
            messages: Vec::new(),
        });
        app.conversation_selected = app.conversation_store.conversations.len() - 1;
    }
    let Some(conversation_id) = app
        .conversation_store
        .conversations
        .get(app.conversation_selected)
        .map(|conversation| conversation.id.clone())
    else {
        app.chat_status = "Select or create a conversation first".into();
        return;
    };
    if let Some(conv) = app
        .conversation_store
        .conversations
        .get_mut(app.conversation_selected)
    {
        conv.updated_at = chrono::Utc::now().timestamp();
        conv.provider_name = provider.name.clone();
        conv.model_name = provider.model.clone();
        conv.messages.push(ChatMessage {
            role: "user".into(),
            content: text.clone(),
            status: MessageStatus::Complete,
        });
        conv.messages.push(ChatMessage {
            role: "assistant".into(),
            content: String::new(),
            status: MessageStatus::Streaming,
        });
    }
    if let Err(error) = app.conversation_store.save() {
        app.chat_status = format!("Could not save conversation before request: {error}");
        return;
    }
    app.conversation_history.push(text.clone());
    app.chat_input_history_index = None;
    app.chat_input.clear();
    app.chat_generating = true;
    app.ai_status = AiStatus::Starting;
    app.active_chat_conversation_id = Some(conversation_id.clone());
    app.chat_status = format!("Sending to {} ({})", provider.name, provider.model);
    let messages = app
        .conversation_store
        .conversations
        .get(app.conversation_selected)
        .map(|c| c.messages.clone())
        .unwrap_or_default();
    let (tx, rx) = mpsc::channel();
    app.chat_rx = Some(rx);
    let stop = Arc::new(AtomicBool::new(false));
    app.chat_stop = Some(stop.clone());
    thread::spawn(move || {
        let runtime = match tokio::runtime::Runtime::new() {
            Ok(v) => v,
            Err(e) => {
                let _ = tx.send(ChatEvent::Interrupted {
                    conversation_id,
                    reason: format!("Could not start streaming runtime: {e}"),
                });
                return;
            }
        };
        runtime.block_on(async move {
            use futures_util::StreamExt;
            let response = tokio::select! {
                response = send_chat_async(&provider, &messages) => response,
                _ = wait_for_stop(&stop) => {
                    let _ = tx.send(ChatEvent::Stopped { conversation_id });
                    return;
                }
            };
            match response {
                Ok(response) => {
                    let status = response.status();
                    if !status.is_success() {
                        let category = match status.as_u16() {
                            401 | 403 => "Authentication failed",
                            404 => "Unsupported endpoint or model not found",
                            408 | 504 => "Request timeout",
                            429 => "Rate limit exceeded",
                            500..=599 => "Server error",
                            _ => "Invalid response",
                        };
                        let _ = tx.send(ChatEvent::Interrupted {
                            conversation_id,
                            reason: format!("{} (HTTP {})", category, status.as_u16()),
                        });
                        return;
                    }
                    let mut combined = String::new();
                    let mut parser = SseParser::default();
                    let mut raw = Vec::new();
                    let mut stream_done = false;
                    let mut cancelled = false;
                    let mut stream = response.bytes_stream();
                    loop {
                        let next = tokio::select! {
                            next = stream.next() => next,
                            _ = wait_for_stop(&stop) => {
                                cancelled = true;
                                break;
                            }
                        };
                        match next {
                            None => break,
                            Some(Ok(bytes)) => {
                                raw.extend_from_slice(&bytes);
                                let (deltas, done) = parser.push(&bytes);
                                for text in deltas {
                                    combined.push_str(&text);
                                    let _ = tx.send(ChatEvent::Delta {
                                        conversation_id: conversation_id.clone(),
                                        text,
                                    });
                                }
                                if done {
                                    stream_done = true;
                                    break;
                                }
                            }
                            Some(Err(error)) => {
                                let (tail, _) = parser.finish();
                                for text in tail {
                                    combined.push_str(&text);
                                    let _ = tx.send(ChatEvent::Delta {
                                        conversation_id: conversation_id.clone(),
                                        text,
                                    });
                                }
                                let _ = tx.send(ChatEvent::Interrupted {
                                    conversation_id,
                                    reason: classify_reqwest_error(error),
                                });
                                return;
                            }
                        }
                    }
                    let (tail_deltas, tail_done) = parser.finish();
                    for text in tail_deltas {
                        combined.push_str(&text);
                        let _ = tx.send(ChatEvent::Delta {
                            conversation_id: conversation_id.clone(),
                            text,
                        });
                    }
                    stream_done |= tail_done;
                    if cancelled {
                        let _ = tx.send(ChatEvent::Stopped { conversation_id });
                        return;
                    }
                    if combined.is_empty()
                        && let Ok(text) = String::from_utf8(raw)
                    {
                        if let Ok(body) = serde_json::from_str::<serde_json::Value>(&text) {
                            match parse_chat_response(&body) {
                                Ok(answer) => {
                                    combined = answer.clone();
                                    let _ = tx.send(ChatEvent::Delta {
                                        conversation_id: conversation_id.clone(),
                                        text: answer,
                                    });
                                    stream_done = true;
                                }
                                Err(error) => {
                                    let _ = tx.send(ChatEvent::Interrupted {
                                        conversation_id,
                                        reason: error,
                                    });
                                    return;
                                }
                            }
                        } else if !text.trim_start().starts_with("data:") {
                            let _ = tx.send(ChatEvent::Interrupted {
                                conversation_id,
                                reason: "Invalid response".into(),
                            });
                            return;
                        }
                    }
                    if stream_done {
                        let _ = tx.send(ChatEvent::Complete {
                            conversation_id,
                            text: combined,
                        });
                    } else {
                        let _ = tx.send(ChatEvent::Interrupted {
                            conversation_id,
                            reason: "Connection ended before the stream completed".into(),
                        });
                    }
                }
                Err(error) => {
                    let _ = tx.send(ChatEvent::Interrupted {
                        conversation_id,
                        reason: error,
                    });
                }
            }
        });
    });
}

async fn wait_for_stop(stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;

    #[test]
    fn cancellation_signal_releases_waiter() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&stop);
        runtime.block_on(async move {
            let waiter = tokio::spawn(async move { wait_for_stop(&signal).await });
            stop.store(true, Ordering::Relaxed);
            tokio::time::timeout(Duration::from_millis(100), waiter)
                .await
                .expect("stop waiter should resolve")
                .unwrap();
        });
    }
}

fn handle_mouse(app: &mut App, column: u16, row: u16, kind: MouseEventKind) {
    match kind {
        MouseEventKind::ScrollDown => {
            if app.help_open || app.screen == Screen::Help {
                app.help_scroll = app.help_scroll.saturating_add(1);
            } else if app.screen == Screen::Academies {
                move_catalog_selection(app, 1);
            } else if app.screen == Screen::Tutor {
                if interaction::contains(app.tutor_conversation_rect, column, row) {
                    app.conversation_selected = app
                        .conversation_selected
                        .saturating_add(1)
                        .min(app.conversation_store.conversations.len().saturating_sub(1));
                } else {
                    app.chat_scroll = app.chat_scroll.saturating_add(1);
                }
            } else if app.screen == Screen::Providers {
                app.provider_selected = app
                    .provider_selected
                    .saturating_add(1)
                    .min(app.provider_store.providers.len().saturating_sub(1));
            }
        }
        MouseEventKind::ScrollUp => {
            if app.help_open || app.screen == Screen::Help {
                app.help_scroll = app.help_scroll.saturating_sub(1);
            } else if app.screen == Screen::Academies {
                move_catalog_selection(app, -1);
            } else if app.screen == Screen::Tutor {
                if interaction::contains(app.tutor_conversation_rect, column, row) {
                    app.conversation_selected = app.conversation_selected.saturating_sub(1);
                } else {
                    app.chat_scroll = app.chat_scroll.saturating_sub(1);
                }
            } else if app.screen == Screen::Providers {
                app.provider_selected = app.provider_selected.saturating_sub(1);
            }
        }
        MouseEventKind::Down(_) => {
            if app.catalog_state.form.is_some()
                && interaction::contains(app.catalog_form_rect, column, row)
            {
                if row > app.catalog_form_rect.y {
                    let field = row.saturating_sub(app.catalog_form_rect.y + 1) as usize;
                    if let Some(form) = app.catalog_state.form.as_mut()
                        && field < form.fields.len()
                    {
                        form.active_field = field;
                    }
                }
                return;
            }
            if app.catalog_state.pending_delete.is_some() {
                return;
            }
            if app.screen == Screen::Academies
                && interaction::contains(app.catalog_list_rect, column, row)
            {
                let index = app.catalog_list_offset
                    + row.saturating_sub(app.catalog_list_rect.y) as usize / 2;
                match app.catalog_state.view(&app.database, &app.search) {
                    Ok(view) if index < view.items.len() => app.catalog_state.selected = index,
                    Ok(_) => {}
                    Err(error) => app.message = format!("Catalog load failed: {error}"),
                }
                return;
            }
            if app.screen == Screen::Tutor
                && interaction::contains(app.tutor_conversation_rect, column, row)
            {
                let index = row.saturating_sub(app.tutor_conversation_rect.y) as usize;
                let visible = app
                    .conversation_store
                    .conversations
                    .iter()
                    .enumerate()
                    .filter(|(_, conversation)| {
                        app.conversation_search.is_empty()
                            || conversation
                                .title
                                .to_lowercase()
                                .contains(&app.conversation_search.to_lowercase())
                    })
                    .nth(index)
                    .map(|(index, _)| index);
                if let Some(index) = visible {
                    app.conversation_selected = index;
                    app.chat_scroll = 0;
                }
                return;
            }
            if app.provider_form_open && interaction::contains(app.provider_form_rect, column, row)
            {
                let field = (row.saturating_sub(app.provider_form_rect.y + 1)) as usize;
                if field < 12 {
                    app.provider_field = field;
                }
                return;
            }
            if app.palette_open {
                if interaction::contains(app.palette_rect, column, row) {
                    execute_palette(app);
                }
                return;
            }
            if app.help_open && !interaction::contains(app.palette_rect, column, row) {
                app.help_open = false;
                return;
            }
            if app.sidebar_rect.width > 0 && interaction::contains(app.sidebar_rect, column, row) {
                let y = row.saturating_sub(app.sidebar_rect.y + 3);
                let screen = match y {
                    0..=2 if y == 0 => Some(Screen::Dashboard),
                    1..=2 if y == 1 => Some(Screen::ContinueLearning),
                    2..=2 if y == 2 => Some(Screen::Academies),
                    _ => None,
                };
                if let Some(screen) = screen {
                    app.screen = screen;
                    return;
                }
                let y = y.saturating_sub(5);
                let screen = match y {
                    0 => Some(Screen::Labs),
                    1 => Some(Screen::Examinations),
                    2 => Some(Screen::Tutor),
                    3 => Some(Screen::Statistics),
                    4 => Some(Screen::Settings),
                    5 => Some(Screen::Providers),
                    6 => Some(Screen::Help),
                    _ => None,
                };
                if let Some(screen) = screen {
                    app.screen = screen;
                }
            }
            if app.screen == Screen::Providers {
                provider_click(app, column, row);
            }
        }
        _ => {}
    }
}

fn move_catalog_selection(app: &mut App, delta: isize) {
    if let Err(error) = app
        .catalog_state
        .move_selection(&app.database, &app.search, delta)
    {
        app.message = format!("Catalog load failed: {error}");
    }
}

fn provider_click(app: &mut App, _column: u16, row: u16) {
    if app.provider_store.providers.is_empty() {
        return;
    }
    let index = row.saturating_sub(5) as usize;
    if index < app.provider_store.providers.len() {
        app.provider_selected = index;
        app.provider_status = "Provider selected".into();
    }
}

fn handle_key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) -> io::Result<bool> {
    if app.catalog_state.pending_delete.is_some() {
        match code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                match app.catalog_state.confirm_academy_delete(&app.database) {
                    Ok(true) => app.message = "Academy and catalog structure deleted".into(),
                    Ok(false) => app.message = "Academy was not found".into(),
                    Err(error) => app.message = format!("Academy was not deleted: {error}"),
                }
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                app.catalog_state.pending_delete = None;
                app.message = "Academy deletion cancelled".into();
            }
            _ => {}
        }
        return Ok(false);
    }
    if let Some(mut form) = app.catalog_state.form.take() {
        match code {
            KeyCode::Esc => {
                app.message = "Catalog editing cancelled".into();
            }
            KeyCode::Tab => {
                form.active_field = (form.active_field + 1) % form.fields.len();
                app.catalog_state.form = Some(form);
            }
            KeyCode::BackTab => {
                form.active_field = form
                    .active_field
                    .checked_sub(1)
                    .unwrap_or(form.fields.len().saturating_sub(1));
                app.catalog_state.form = Some(form);
            }
            KeyCode::Backspace => {
                form.fields[form.active_field].pop();
                app.catalog_state.form = Some(form);
            }
            KeyCode::Enter => match form.save(&mut app.database) {
                Ok(id) => {
                    app.catalog_state
                        .select_id(&app.database, &app.search, &id)
                        .map_err(io::Error::other)?;
                    app.message = format!("{} saved", form.title().trim_start_matches("Create "));
                }
                Err(error) => {
                    app.message = format!("Catalog save failed: {error}");
                    app.catalog_state.form = Some(form);
                }
            },
            KeyCode::Char(character)
                if !modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                form.fields[form.active_field].push(character);
                app.catalog_state.form = Some(form);
            }
            _ => app.catalog_state.form = Some(form),
        }
        return Ok(false);
    }
    if modifiers.contains(KeyModifiers::CONTROL) {
        if app.screen == Screen::Tutor && matches!(code, KeyCode::Up | KeyCode::Down) {
            if code == KeyCode::Up {
                app.conversation_selected = app.conversation_selected.saturating_sub(1);
            } else {
                app.conversation_selected = app
                    .conversation_selected
                    .saturating_add(1)
                    .min(app.conversation_store.conversations.len().saturating_sub(1));
            }
            app.chat_scroll = 0;
            return Ok(false);
        }
        match code {
            KeyCode::Char('c') | KeyCode::Char('q') => return Ok(true),
            KeyCode::Char('k') => {
                app.palette_open = true;
                app.palette_input.clear();
            }
            KeyCode::Char('p') => {
                app.palette_open = true;
                app.palette_input.clear();
            }
            KeyCode::Char('f') => {
                if app.screen == Screen::Tutor {
                    app.conversation_search_active = true;
                    app.conversation_search.clear();
                } else {
                    app.screen = Screen::Academies;
                    app.search_open = true;
                    app.search.clear();
                    app.catalog_state.selected = 0;
                }
            }
            KeyCode::Char('l') => app.screen = Screen::ContinueLearning,
            KeyCode::Char('t') => app.screen = Screen::Tutor,
            _ => {}
        }
        return Ok(false);
    }
    if app.provider_form_open {
        match code {
            KeyCode::Esc => {
                app.provider_form_open = false;
                app.provider_form = None;
                app.provider_api_key.clear();
                app.provider_status = "Provider editing cancelled".into();
            }
            KeyCode::Tab => app.provider_field = (app.provider_field + 1) % 12,
            KeyCode::BackTab => {
                app.provider_field = app.provider_field.checked_sub(1).unwrap_or(11)
            }
            KeyCode::Backspace => {
                if let Some(p) = app.provider_form.as_mut() {
                    match app.provider_field {
                        0 => {
                            p.name.pop();
                        }
                        2 => {
                            p.base_url.pop();
                        }
                        3 => {
                            app.provider_api_key.pop();
                        }
                        4 => {
                            p.model.pop();
                        }
                        5 => p.context_length /= 10,
                        6 => p.max_tokens /= 10,
                        7 => p.temperature = (p.temperature * 10.0).trunc() / 10.0 / 10.0,
                        8 => p.top_p = (p.top_p * 10.0).trunc() / 10.0 / 10.0,
                        9 => p.timeout_seconds /= 10,
                        11 => {
                            app.provider_header_input.pop();
                        }
                        _ => {}
                    }
                }
            }
            KeyCode::Char(c) => {
                if let Some(p) = app.provider_form.as_mut() {
                    match app.provider_field {
                        0 => p.name.push(c),
                        1 => {
                            p.kind = if p.kind == crate::ai::providers::ProviderKind::Local {
                                crate::ai::providers::ProviderKind::Remote
                            } else {
                                crate::ai::providers::ProviderKind::Local
                            }
                        }
                        2 => p.base_url.push(c),
                        3 => app.provider_api_key.push(c),
                        4 => p.model.push(c),
                        5 if c.is_ascii_digit() => {
                            p.context_length = p
                                .context_length
                                .saturating_mul(10)
                                .saturating_add(c.to_digit(10).unwrap())
                        }
                        6 if c.is_ascii_digit() => {
                            p.max_tokens = p
                                .max_tokens
                                .saturating_mul(10)
                                .saturating_add(c.to_digit(10).unwrap())
                        }
                        7 if c.is_ascii_digit() || c == '.' => {
                            let mut s = p.temperature.to_string();
                            s.push(c);
                            if let Ok(v) = s.parse() {
                                p.temperature = v
                            }
                        }
                        8 if c.is_ascii_digit() || c == '.' => {
                            let mut s = p.top_p.to_string();
                            s.push(c);
                            if let Ok(v) = s.parse() {
                                p.top_p = v
                            }
                        }
                        9 if c.is_ascii_digit() => {
                            p.timeout_seconds = p
                                .timeout_seconds
                                .saturating_mul(10)
                                .saturating_add(c.to_digit(10).unwrap().into())
                        }
                        10 => p.enabled = !p.enabled,
                        11 => app.provider_header_input.push(c),
                        _ => {}
                    }
                }
            }
            KeyCode::Enter => {
                if let Some(mut p) = app.provider_form.clone() {
                    p.custom_headers = app
                        .provider_header_input
                        .split(';')
                        .filter_map(|part| {
                            let mut it = part.splitn(2, ':');
                            Some((it.next()?.trim().to_string(), it.next()?.trim().to_string()))
                        })
                        .filter(|(n, _)| !n.is_empty())
                        .collect();
                    match crate::ai::providers::validate(&p) {
                        Ok(()) => {
                            if !app.provider_api_key.is_empty()
                                && let Err(e) =
                                    crate::ai::secrets::set_api_key(&p.id, &app.provider_api_key)
                            {
                                app.provider_status = format!("API key storage failed: {e}");
                                return Ok(false);
                            }
                            let replacing = app
                                .provider_store
                                .providers
                                .iter()
                                .position(|q| q.id == p.id);
                            if let Some(i) = replacing {
                                app.provider_store.providers[i] = p.clone();
                            } else {
                                app.provider_store.providers.push(p.clone());
                            }
                            app.provider_status = match app.provider_store.save() {
                                Ok(()) => "Provider saved".into(),
                                Err(e) => format!("Save failed: {e}"),
                            };
                            app.provider_form_open = false;
                            app.provider_form = None;
                            app.provider_api_key.clear();
                        }
                        Err(e) => app.provider_status = format!("Validation: {e}"),
                    }
                }
            }
            _ => {}
        }
        return Ok(false);
    }
    if app.help_open {
        if matches!(code, KeyCode::Esc | KeyCode::Char('?')) {
            app.help_open = false;
        }
        if let KeyCode::Char(c) = code {
            app.help_search.push(c);
            app.help_selected = 0;
            app.help_scroll = 0;
        }
        if code == KeyCode::Backspace {
            app.help_search.pop();
        }
        if code == KeyCode::Down {
            app.help_selected = app.help_selected.saturating_add(1);
        }
        if code == KeyCode::Up {
            app.help_selected = app.help_selected.saturating_sub(1);
        }
        if code == KeyCode::PageDown {
            app.help_scroll = app.help_scroll.saturating_add(5);
        }
        if code == KeyCode::PageUp {
            app.help_scroll = app.help_scroll.saturating_sub(5);
        }
        return Ok(false);
    }
    if app.palette_open {
        match code {
            KeyCode::Esc => app.palette_open = false,
            KeyCode::Enter => execute_palette(app),
            KeyCode::Backspace => {
                app.palette_input.pop();
            }
            KeyCode::Char(c) => app.palette_input.push(c),
            _ => {}
        }
        return Ok(false);
    }
    if app.screen == Screen::Help {
        match code {
            KeyCode::Backspace => {
                app.help_search.pop();
                app.help_selected = 0;
                app.help_scroll = 0;
            }
            KeyCode::Char(c) => {
                app.help_search.push(c);
                app.help_selected = 0;
                app.help_scroll = 0;
            }
            _ => {}
        }
        if matches!(code, KeyCode::Backspace | KeyCode::Char(_)) {
            return Ok(false);
        }
    }
    if app.screen == Screen::Providers {
        match code {
            KeyCode::Char('a') => {
                let p = ProviderConfig {
                    id: format!("provider-{}", app.provider_store.providers.len() + 1),
                    model: "local-model".into(),
                    ..ProviderConfig::default()
                };
                app.provider_form = Some(p);
                app.provider_form_open = true;
                app.provider_field = 0;
                app.provider_api_key.clear();
                app.provider_header_input.clear();
                app.provider_status = "Editing new provider".into();
            }
            KeyCode::Char('e') => {
                if let Some(p) = app
                    .provider_store
                    .providers
                    .get(app.provider_selected)
                    .cloned()
                {
                    app.provider_header_input = p
                        .custom_headers
                        .iter()
                        .map(|(n, v)| format!("{n}:{v}"))
                        .collect::<Vec<_>>()
                        .join(";");
                    app.provider_form = Some(p);
                    app.provider_form_open = true;
                    app.provider_field = 0;
                    app.provider_api_key.clear();
                    app.provider_status = "Editing provider".into();
                }
            }
            KeyCode::Char('b') => {
                if let Some(p) = app
                    .provider_store
                    .providers
                    .get(app.provider_selected)
                    .cloned()
                {
                    let mut duplicate = p;
                    duplicate.id = format!("provider-{}", app.provider_store.providers.len() + 1);
                    duplicate.name.push_str(" (copy)");
                    duplicate.is_default = false;
                    app.provider_store.providers.push(duplicate);
                    let _ = app.provider_store.save();
                    app.provider_status = "Provider duplicated".into();
                }
            }
            KeyCode::Char('t') => {
                if let Some(p) = app
                    .provider_store
                    .providers
                    .get(app.provider_selected)
                    .cloned()
                {
                    let started = Instant::now();
                    app.provider_status = match test_connection(&p) {
                        Ok(v) => match test_chat_completion(&p) {
                            Ok(chat) => format!("{v}; {chat}"),
                            Err(e) => format!("Models OK but chat test failed: {e}"),
                        },
                        Err(e) => {
                            let chat = test_chat_completion(&p);
                            match chat {
                                Ok(v) => format!(
                                    "Model discovery unavailable; chat test successful: {v}"
                                ),
                                Err(chat_error) => {
                                    format!("Test failed: {e}; chat test: {chat_error}")
                                }
                            }
                        }
                    };
                    if let Some(p) = app.provider_store.providers.get_mut(app.provider_selected) {
                        p.latency_ms = Some(started.elapsed().as_millis());
                        p.last_test = Some(app.provider_status.clone());
                        p.test_history.insert(
                            0,
                            format!(
                                "{} — {}",
                                chrono::Utc::now().to_rfc3339(),
                                app.provider_status
                            ),
                        );
                        p.test_history.truncate(20);
                        let _ = app.provider_store.save();
                    }
                }
            }
            KeyCode::Char('d') => {
                let selected_id = app
                    .provider_store
                    .providers
                    .get(app.provider_selected)
                    .map(|p| p.id.clone());
                if let Some(id) = selected_id {
                    for q in &mut app.provider_store.providers {
                        q.is_default = q.id == id;
                    }
                    app.provider_store.active_provider = Some(id);
                    app.provider_status = "Provider set as default".into();
                    let _ = app.provider_store.save();
                }
            }
            KeyCode::Char('i') => {
                if let Some(p) = app.provider_store.providers.get_mut(app.provider_selected) {
                    p.enabled = !p.enabled;
                    app.provider_status = if p.enabled {
                        "Provider enabled".into()
                    } else {
                        "Provider disabled".into()
                    };
                    let _ = app.provider_store.save();
                }
            }
            KeyCode::Char('r') => {
                if let Some(p) = app
                    .provider_store
                    .providers
                    .get(app.provider_selected)
                    .cloned()
                {
                    app.provider_action_pending = Some(p);
                    app.provider_status = "Confirm delete with Y / cancel with N".into();
                }
            }
            KeyCode::Char('y') => {
                if let Some(p) = app.provider_action_pending.clone()
                    && let Some(i) = app
                        .provider_store
                        .providers
                        .iter()
                        .position(|q| q.id == p.id)
                {
                    let _ = crate::ai::secrets::delete_api_key(&p.id);
                    app.provider_store.providers.remove(i);
                    app.provider_selected = app.provider_selected.saturating_sub(1);
                    let _ = app.provider_store.save();
                    app.provider_action_pending = None;
                    app.provider_status = "Provider removed".into();
                }
            }
            KeyCode::Char('n') => {
                app.provider_action_pending = None;
                app.provider_status = "Delete cancelled".into();
            }
            KeyCode::Char('s') => {
                app.provider_status = match app.provider_store.save() {
                    Ok(()) => "Provider configuration saved".into(),
                    Err(e) => format!("Save failed: {e}"),
                };
            }
            _ => {}
        }
        return Ok(false);
    }
    if app.screen == Screen::Settings {
        if app.settings_name_editing {
            match code {
                KeyCode::Esc => {
                    app.settings.user_name = std::mem::take(&mut app.settings_name_backup);
                    app.settings_name_editing = false;
                }
                KeyCode::Enter => {
                    app.message = match app.settings.save() {
                        Ok(()) => {
                            app.settings_name_editing = false;
                            "Display name saved".into()
                        }
                        Err(error) => format!("Settings validation/save failed: {error}"),
                    };
                }
                KeyCode::Backspace => {
                    app.settings.user_name.pop();
                }
                KeyCode::Char(character)
                    if !modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    app.settings.user_name.push(character);
                }
                _ => {}
            }
            return Ok(false);
        }
        match code {
            KeyCode::Down => {
                app.settings_selected = app.settings_selected.saturating_add(1).min(10)
            }
            KeyCode::Up => app.settings_selected = app.settings_selected.saturating_sub(1),
            KeyCode::Char('t') => {
                if !toggle_setting(&mut app.settings, app.settings_selected) {
                    app.message = "This setting is informational or configured elsewhere".into();
                }
            }
            KeyCode::Char('b') if app.settings_selected == 3 => {
                app.settings.bracketed_paste = !app.settings.bracketed_paste;
            }
            KeyCode::Char('n') if app.settings_selected == 0 => {
                app.settings_name_backup = app.settings.user_name.clone();
                app.settings_name_editing = true;
            }
            KeyCode::Char('s') => {
                app.message = match app.settings.save() {
                    Ok(()) => "Settings saved".into(),
                    Err(e) => format!("Settings save failed: {e}"),
                }
            }
            _ => {}
        }
        return Ok(false);
    }
    if app.screen == Screen::Tutor {
        if app.conversation_search_active {
            match code {
                KeyCode::Esc => {
                    app.conversation_search_active = false;
                    app.conversation_search.clear();
                }
                KeyCode::Backspace => {
                    app.conversation_search.pop();
                }
                KeyCode::Char(c) => app.conversation_search.push(c),
                KeyCode::Enter => app.conversation_search_active = false,
                _ => {}
            }
            return Ok(false);
        }
        if app.rename_dialog {
            match code {
                KeyCode::Esc => {
                    app.rename_dialog = false;
                    app.rename_input.clear();
                }
                KeyCode::Enter => {
                    if let Some(c) = app
                        .conversation_store
                        .conversations
                        .get_mut(app.conversation_selected)
                        && !app.rename_input.trim().is_empty()
                    {
                        c.title = app.rename_input.trim().to_string();
                        c.updated_at = chrono::Utc::now().timestamp();
                        let _ = app.conversation_store.save();
                    }
                    app.rename_dialog = false;
                    app.rename_input.clear();
                    app.chat_status = "Conversation renamed".into();
                }
                KeyCode::Backspace => {
                    app.rename_input.pop();
                }
                KeyCode::Char(v) => app.rename_input.push(v),
                _ => {}
            }
            return Ok(false);
        }
        if app.delete_dialog {
            match code {
                KeyCode::Char('y') => {
                    if app.active_chat_conversation_id.as_deref()
                        == app
                            .conversation_store
                            .conversations
                            .get(app.conversation_selected)
                            .map(|conversation| conversation.id.as_str())
                    {
                        app.delete_dialog = false;
                        app.chat_status =
                            "Stop generation before deleting this conversation".into();
                        return Ok(false);
                    }
                    if app.conversation_selected < app.conversation_store.conversations.len() {
                        app.conversation_store
                            .conversations
                            .remove(app.conversation_selected);
                        app.conversation_selected = app.conversation_selected.saturating_sub(1);
                        let _ = app.conversation_store.save();
                    }
                    app.delete_dialog = false;
                    app.chat_status = "Conversation deleted".into();
                }
                KeyCode::Char('n') | KeyCode::Esc => {
                    app.delete_dialog = false;
                    app.chat_status = "Delete cancelled".into();
                }
                _ => {}
            }
            return Ok(false);
        }
        match code {
            KeyCode::Enter if modifiers.contains(KeyModifiers::SHIFT) => app.chat_input.push('\n'),
            KeyCode::Enter => send_chat(app),
            KeyCode::Backspace => {
                app.chat_input.pop();
            }
            KeyCode::Up
                if app.chat_input_history_index.is_some()
                    || !app.conversation_history.is_empty() =>
            {
                let len = app.conversation_history.len();
                if len > 0 {
                    let i = app
                        .chat_input_history_index
                        .map(|v| v.saturating_sub(1))
                        .unwrap_or(len - 1);
                    app.chat_input_history_index = Some(i);
                    app.chat_input = app.conversation_history[i].clone();
                }
            }
            KeyCode::Down if app.chat_input_history_index.is_some() => {
                let len = app.conversation_history.len();
                if let Some(i) = app.chat_input_history_index {
                    if i + 1 < len {
                        app.chat_input_history_index = Some(i + 1);
                        app.chat_input = app.conversation_history[i + 1].clone();
                    } else {
                        app.chat_input_history_index = None;
                        app.chat_input.clear();
                    }
                }
            }
            KeyCode::Char(c) => {
                if !modifiers.intersects(KeyModifiers::ALT | KeyModifiers::CONTROL) {
                    app.chat_input.push(c);
                }
            }
            KeyCode::Esc => {
                if let Some(stop) = &app.chat_stop {
                    stop.store(true, Ordering::Relaxed);
                }
                app.chat_status = "Stop requested".into();
            }
            _ => {}
        }
        match code {
            KeyCode::Char('y') if modifiers.contains(KeyModifiers::ALT) => {
                copy_last_response(app);
                return Ok(false);
            }
            KeyCode::Char('u') if modifiers.contains(KeyModifiers::ALT) => {
                retry_last(app);
                return Ok(false);
            }
            KeyCode::Char('d') if modifiers.contains(KeyModifiers::ALT) => {
                delete_last_message(app);
                return Ok(false);
            }
            KeyCode::Char('e') if modifiers.contains(KeyModifiers::ALT) => {
                queue_prompt(
                    app,
                    "Explain this more deeply, starting from the underlying mechanism.",
                );
                return Ok(false);
            }
            KeyCode::Char('g') if modifiers.contains(KeyModifiers::ALT) => {
                queue_prompt(app, "Give me a concrete example of this concept.");
                return Ok(false);
            }
            KeyCode::Char('s') if modifiers.contains(KeyModifiers::ALT) => {
                queue_prompt(app, "Summarize the key points so far.");
                return Ok(false);
            }
            KeyCode::Char('n') if modifiers.contains(KeyModifiers::ALT) => {
                app.chat_input.clear();
                let now = chrono::Utc::now().timestamp();
                app.conversation_store.conversations.push(Conversation {
                    id: format!(
                        "conversation-{}",
                        app.conversation_store.conversations.len() + 1
                    ),
                    title: "New conversation".into(),
                    created_at: now,
                    updated_at: now,
                    provider_name: String::new(),
                    model_name: String::new(),
                    messages: Vec::new(),
                });
                app.conversation_selected = app.conversation_store.conversations.len() - 1;
                let _ = app.conversation_store.save();
                app.chat_status = "New conversation".into();
                return Ok(false);
            }
            KeyCode::Char('x') if modifiers.contains(KeyModifiers::ALT) => {
                if app.chat_generating {
                    app.chat_status = "Stop generation before deleting this conversation".into();
                    return Ok(false);
                }
                app.delete_dialog = true;
                return Ok(false);
            }
            KeyCode::Char('c') if modifiers.contains(KeyModifiers::ALT) => {
                if app.chat_generating {
                    app.chat_status = "Stop generation before clearing this conversation".into();
                    return Ok(false);
                }
                if let Some(conv) = app
                    .conversation_store
                    .conversations
                    .get_mut(app.conversation_selected)
                {
                    conv.messages.clear();
                    let _ = app.conversation_store.save();
                    app.chat_status = "Conversation cleared".into();
                }
                return Ok(false);
            }
            KeyCode::Char('r') if modifiers.contains(KeyModifiers::ALT) => {
                if let Some(conv) = app
                    .conversation_store
                    .conversations
                    .get(app.conversation_selected)
                {
                    app.rename_input = conv.title.clone();
                    app.rename_dialog = true;
                }
                return Ok(false);
            }
            _ => {}
        }
        return Ok(false);
    }
    if app.search_open {
        match code {
            KeyCode::Esc => {
                app.search_open = false;
                app.search.clear();
            }
            KeyCode::Backspace => {
                app.search.pop();
                app.catalog_state.selected = 0;
            }
            KeyCode::Char(c) => {
                app.search.push(c);
                app.catalog_state.selected = 0;
            }
            KeyCode::Enter => {
                app.search_open = false;
            }
            KeyCode::Down => move_catalog_selection(app, 1),
            KeyCode::Up => move_catalog_selection(app, -1),
            _ => {}
        }
        return Ok(false);
    }
    if app.screen == Screen::Academies {
        match code {
            KeyCode::Down => move_catalog_selection(app, 1),
            KeyCode::Up => move_catalog_selection(app, -1),
            KeyCode::Enter => match app.catalog_state.open_selected(&app.database, &app.search) {
                Ok(true) => app.message = "Catalog level opened".into(),
                Ok(false) => {}
                Err(error) => app.message = format!("Catalog load failed: {error}"),
            },
            KeyCode::Char('n') => {
                app.catalog_state.create_form();
            }
            KeyCode::Char('u') => match app.catalog_state.edit_selected(&app.database, &app.search)
            {
                Ok(true) => {}
                Ok(false) => app.message = "Select a catalog item to edit".into(),
                Err(error) => app.message = format!("Catalog load failed: {error}"),
            },
            KeyCode::Char('x') => match app
                .catalog_state
                .request_academy_delete(&app.database, &app.search)
            {
                Ok(true) => {}
                Ok(false) => app.message = "Select an academy to delete".into(),
                Err(error) => app.message = format!("Catalog load failed: {error}"),
            },
            KeyCode::Esc if !app.catalog_state.back() => app.screen = Screen::Dashboard,
            KeyCode::Esc => {}
            _ => {}
        }
        if matches!(
            code,
            KeyCode::Down
                | KeyCode::Up
                | KeyCode::Enter
                | KeyCode::Char('n')
                | KeyCode::Char('u')
                | KeyCode::Char('x')
                | KeyCode::Esc
        ) {
            return Ok(false);
        }
    }
    match code {
        KeyCode::Char('q') => return Ok(true),
        KeyCode::Char('?') => app.screen = Screen::Help,
        KeyCode::Char('h') => app.screen = Screen::Help,
        KeyCode::Char('d') => app.screen = Screen::Dashboard,
        KeyCode::Char('c') => app.screen = Screen::ContinueLearning,
        KeyCode::Char('a') => app.screen = Screen::Academies,
        KeyCode::Char('t') => app.screen = Screen::Tutor,
        KeyCode::Char('l') => app.screen = Screen::Labs,
        KeyCode::Char('e') => app.screen = Screen::Examinations,
        KeyCode::Char('s') => app.screen = Screen::Statistics,
        KeyCode::Char('g') => app.screen = Screen::Settings,
        KeyCode::Char('p') => app.screen = Screen::Providers,
        KeyCode::Esc => app.screen = Screen::Dashboard,
        KeyCode::Down => {
            if app.screen == Screen::Providers {
                app.provider_selected = app
                    .provider_selected
                    .saturating_add(1)
                    .min(app.provider_store.providers.len().saturating_sub(1));
            } else if app.screen == Screen::Help {
                app.help_selected = app.help_selected.saturating_add(1);
            }
        }
        KeyCode::Up => {
            if app.screen == Screen::Providers {
                app.provider_selected = app.provider_selected.saturating_sub(1);
            } else if app.screen == Screen::Help {
                app.help_selected = app.help_selected.saturating_sub(1);
            }
        }
        KeyCode::PageDown => {
            if app.screen == Screen::Help {
                app.help_scroll = app.help_scroll.saturating_add(5);
            }
        }
        KeyCode::PageUp if app.screen == Screen::Help => {
            app.help_scroll = app.help_scroll.saturating_sub(5);
        }
        _ => {}
    }
    Ok(false)
}

fn execute_palette(app: &mut App) {
    let q = app.palette_input.to_lowercase();
    app.palette_open = false;
    if q.contains("dashboard") {
        app.screen = Screen::Dashboard;
    } else if q.contains("continue") || q.contains("lesson") {
        app.screen = Screen::ContinueLearning;
    } else if q.contains("academy") || q.contains("course") {
        app.screen = Screen::Academies;
    } else if q.contains("provider") || q.contains("model") {
        app.screen = Screen::Providers;
    } else if q.contains("help") || q.contains("shortcut") {
        app.screen = Screen::Help;
    } else if q.contains("tutor") || q.contains("ai") {
        app.screen = Screen::Tutor;
    } else if q.contains("lab") {
        app.screen = Screen::Labs;
    } else if q.contains("exam") {
        app.screen = Screen::Examinations;
    } else if q.contains("stat") {
        app.screen = Screen::Statistics;
    } else if q.contains("setting") {
        app.screen = Screen::Settings;
    } else {
        app.message = format!("No command matches: {}", app.palette_input);
    }
}

fn render(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    let outer = Block::default().style(Style::default().bg(theme::BG));
    frame.render_widget(outer, area);
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(1),
        ])
        .split(area);
    render_header(frame, root[0], app);
    render_shell(frame, root[1], app);
    render_status(frame, root[2], app);
    if app.palette_open {
        render_palette(frame, app);
    } else if app.help_open {
        render_help(frame);
    } else if app.provider_form_open {
        render_provider_form(frame, app);
    } else if let Some(form) = &app.catalog_state.form {
        app.catalog_form_rect = render_catalog_form(frame, form);
    } else if let Some(pending) = &app.catalog_state.pending_delete {
        render_confirm_dialog(
            frame,
            "Delete Academy",
            &format!(
                "Delete {} and its catalog structure? Progress, notes, assessment, or review records block deletion.",
                pending.title
            ),
            "Y Delete · N Cancel",
        );
    } else if app.rename_dialog {
        render_text_dialog(
            frame,
            "Rename Conversation",
            &app.rename_input,
            "Enter save · Esc cancel",
        );
    } else if app.delete_dialog {
        render_confirm_dialog(
            frame,
            "Delete Conversation",
            "Delete this conversation permanently?",
            "Y Delete · N Cancel",
        );
    }
}

fn render_catalog_form(frame: &mut Frame, form: &crate::academies::CatalogForm) -> Rect {
    let area = frame.area();
    let height = (form.fields.len() as u16 + 4).min(area.height);
    let width = 72.min(area.width);
    let rect = Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, rect);
    let block = Block::default()
        .title(format!(" {} ", form.title()))
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::VIOLET));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let mut lines = form
        .labels()
        .iter()
        .zip(&form.fields)
        .enumerate()
        .map(|(index, (label, value))| {
            let style = if index == form.active_field {
                theme::accent()
            } else {
                theme::muted()
            };
            Line::from(vec![
                Span::styled(format!("{label}: "), style),
                Span::raw(value.as_str()),
            ])
        })
        .collect::<Vec<_>>();
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Tab / Shift+Tab  Next field   Enter  Save   Esc  Cancel",
        theme::muted(),
    )));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
    rect
}

fn render_text_dialog(frame: &mut Frame, title: &str, value: &str, hint: &str) {
    let area = frame.area();
    let rect = Rect::new(
        area.x + area.width.saturating_sub(60) / 2,
        area.y + area.height.saturating_sub(7) / 2,
        60.min(area.width),
        7.min(area.height),
    );
    frame.render_widget(Clear, rect);
    let block = Block::default()
        .title(format!(" {title} "))
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::VIOLET));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(format!("> {value}")),
            Line::from(""),
            Line::from(Span::styled(hint, theme::muted())),
        ]),
        inner,
    );
}
fn render_confirm_dialog(frame: &mut Frame, title: &str, text: &str, hint: &str) {
    let area = frame.area();
    let rect = Rect::new(
        area.x + area.width.saturating_sub(56) / 2,
        area.y + area.height.saturating_sub(7) / 2,
        56.min(area.width),
        7.min(area.height),
    );
    frame.render_widget(Clear, rect);
    let block = Block::default()
        .title(format!(" {title} "))
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::VIOLET));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(text),
            Line::from(""),
            Line::from(Span::styled(hint, theme::accent())),
        ]),
        inner,
    );
}

fn render_header(frame: &mut Frame, area: Rect, app: &App) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(30),
            Constraint::Percentage(43),
            Constraint::Percentage(27),
        ])
        .split(area);
    frame.render_widget(
        Block::default()
            .borders(Borders::BOTTOM)
            .border_style(Style::default().fg(theme::BORDER)),
        area,
    );
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                "FANGER",
                Style::default()
                    .fg(theme::CYAN)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                " ACADEMY",
                Style::default()
                    .fg(theme::TEXT)
                    .add_modifier(Modifier::BOLD),
            ),
        ])),
        cols[0],
    );
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("MON 07 DEC", theme::muted()),
            Span::raw("  "),
            Span::styled("SESSION 00:18", theme::accent()),
        ])),
        cols[1],
    );
    let ai = match app.ai_status {
        AiStatus::Offline => ("AI OFFLINE", theme::MUTED),
        AiStatus::Ready => ("AI READY", theme::GREEN),
        AiStatus::Starting => ("AI STARTING", theme::AMBER),
        AiStatus::Error => ("AI ERROR", theme::AMBER),
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                format!("● {} ({})", ai.0, app.ai_status.label()),
                Style::default().fg(ai.1),
            ),
            Span::raw("  14:32 "),
        ])),
        cols[2],
    );
}

fn render_shell(frame: &mut Frame, area: Rect, app: &mut App) {
    let width = area.width;
    if width < 70 {
        app.sidebar_rect = Rect::new(0, 0, 0, 0);
        render_main(frame, area, app);
        return;
    }
    let has_context = width >= 110;
    if has_context {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(24),
                Constraint::Min(50),
                Constraint::Length(28),
            ])
            .split(area);
        app.sidebar_rect = cols[0];
        render_sidebar(frame, cols[0], app);
        render_main(frame, cols[1], app);
        render_context(frame, cols[2], app);
    } else {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(24), Constraint::Min(46)])
            .split(area);
        app.sidebar_rect = cols[0];
        render_sidebar(frame, cols[0], app);
        render_main(frame, cols[1], app);
    }
}

fn render_sidebar(frame: &mut Frame, area: Rect, app: &App) {
    let block = Block::default()
        .borders(Borders::RIGHT)
        .border_style(Style::default().fg(theme::BORDER))
        .style(Style::default().bg(theme::PANEL));
    frame.render_widget(block, area);
    let inner = Rect::new(
        area.x + 1,
        area.y + 1,
        area.width.saturating_sub(2),
        area.height.saturating_sub(2),
    );
    let sections = [
        (
            "LEARNING",
            &[
                Screen::Dashboard,
                Screen::ContinueLearning,
                Screen::Academies,
            ][..],
        ),
        ("PRACTICE", &[Screen::Labs, Screen::Examinations][..]),
        ("AI & ANALYTICS", &[Screen::Tutor, Screen::Statistics][..]),
        (
            "SYSTEM",
            &[Screen::Settings, Screen::Providers, Screen::Help][..],
        ),
    ];
    let mut lines = vec![Line::from(Span::styled(" NAVIGATION", theme::muted()))];
    for (name, screens) in sections {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(format!(" {name}"), theme::muted())));
        for screen in screens {
            let active = *screen == app.screen;
            let prefix = if active { "› " } else { "  " };
            let style = if active {
                Style::default()
                    .fg(theme::CYAN)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme::TEXT)
            };
            lines.push(Line::from(vec![
                Span::styled(prefix, style),
                Span::styled(format!("{:<17}", screen.title()), style),
                Span::styled(screen.shortcut().to_string(), theme::muted()),
            ]));
        }
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_main(frame: &mut Frame, area: Rect, app: &mut App) {
    let block = Block::default()
        .borders(Borders::NONE)
        .style(Style::default().bg(theme::BG));
    frame.render_widget(block, area);
    match app.screen {
        Screen::Dashboard => screens::dashboard::render(frame, area),
        Screen::Academies => {
            match screens::academies::render(
                frame,
                area,
                &app.database,
                &mut app.catalog_state,
                &app.search,
            ) {
                Ok((list_rect, list_offset)) => {
                    app.catalog_list_rect = list_rect;
                    app.catalog_list_offset = list_offset;
                }
                Err(error) => {
                    app.catalog_list_rect = Rect::new(0, 0, 0, 0);
                    app.catalog_list_offset = 0;
                    render_catalog_error(frame, area, &error.to_string());
                }
            }
        }
        Screen::Providers => screens::provider_manager::render(
            frame,
            area,
            &app.provider_store,
            app.provider_selected,
            &app.provider_status,
        ),
        Screen::Tutor => {
            let tutor_columns = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(24), Constraint::Percentage(76)])
                .split(area);
            app.tutor_conversation_rect = Rect::new(
                tutor_columns[0].x.saturating_add(1),
                tutor_columns[0].y.saturating_add(1),
                tutor_columns[0].width.saturating_sub(2),
                tutor_columns[0].height.saturating_sub(2),
            );
            let messages = app
                .conversation_store
                .conversations
                .get(app.conversation_selected)
                .map(|c| c.messages.as_slice())
                .unwrap_or(&[]);
            screens::tutor::render(
                frame,
                area,
                &app.conversation_store,
                app.conversation_selected,
                &app.chat_input,
                &app.chat_status,
                app.chat_generating,
                messages,
                &app.conversation_search,
                app.chat_scroll,
            );
        }
        Screen::Settings => {
            screens::settings::render(frame, area, &app.settings, app.settings_selected)
        }
        Screen::Help => screens::help_center::render(
            frame,
            area,
            &app.help_search,
            app.help_selected,
            app.help_scroll,
        ),
        _ => render_generic(frame, area, app.screen, app.message.as_str()),
    }
}

fn render_catalog_error(frame: &mut Frame, area: Rect, error: &str) {
    let block = Block::default()
        .title(" Academic catalog unavailable ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::AMBER));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    frame.render_widget(
        Paragraph::new(format!(
            "The catalog could not be loaded from SQLite.\n\n{error}"
        ))
        .wrap(Wrap { trim: true }),
        inner,
    );
}

fn render_context(frame: &mut Frame, area: Rect, app: &App) {
    let block = Block::default()
        .title(" Context ")
        .borders(Borders::LEFT)
        .border_style(Style::default().fg(theme::BORDER))
        .style(Style::default().bg(theme::PANEL));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let body = match app.screen {
        Screen::Dashboard => vec![
            Line::from(Span::styled("ACADEMIC CATALOG", theme::muted())),
            Line::from(""),
            Line::from("Open Academies to view SQLite-backed content."),
        ],
        Screen::Tutor => vec![
            Line::from("Local AI context"),
            Line::from("No model loaded"),
        ],
        _ => vec![
            Line::from(app.screen.title()),
            Line::from(""),
            Line::from(app.message.as_str()),
        ],
    };
    frame.render_widget(Paragraph::new(body), inner);
}

fn render_generic(frame: &mut Frame, area: Rect, screen: Screen, message: &str) {
    let block = ratatui::widgets::Block::default()
        .title(format!(" {screen_title} ", screen_title = screen.title()))
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let body = match screen {
        Screen::ContinueLearning => vec![
            Line::from(Span::styled(
                "Learning progress is not displayed on this screen yet.",
                theme::title(),
            )),
            Line::from(""),
            Line::from("Open Academies to browse stored catalog lessons."),
        ],
        Screen::Tutor => vec![
            Line::from(Span::styled("AI TUTOR", theme::title())),
            Line::from(""),
            Line::from("● Local runtime offline"),
            Line::from("Configure llama.cpp-compatible endpoint in Settings."),
        ],
        Screen::Labs => vec![
            Line::from(Span::styled("INTERACTIVE LABS", theme::title())),
            Line::from(""),
            Line::from("Rust ownership sandbox  •  isolated workspace"),
            Line::from("Linux command experiments  •  confirmation required"),
        ],
        Screen::Examinations => vec![
            Line::from(Span::styled("EXAMINATION CENTER", theme::title())),
            Line::from(""),
            Line::from("Examination browsing is not implemented yet."),
        ],
        Screen::Statistics => vec![
            Line::from(Span::styled("LEARNING STATISTICS", theme::title())),
            Line::from(""),
            Line::from("Learning statistics are not displayed here yet."),
        ],
        Screen::Settings => vec![
            Line::from(Span::styled("SYSTEM SETTINGS", theme::title())),
            Line::from(""),
            Line::from("AI endpoint: http://127.0.0.1:8080"),
            Line::from("Theme: Fanger Dark"),
        ],
        _ => vec![Line::from(message)],
    };
    frame.render_widget(Paragraph::new(body), inner);
}

fn render_status(frame: &mut Frame, area: Rect, app: &App) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(25),
            Constraint::Percentage(55),
            Constraint::Percentage(20),
        ])
        .split(area);
    frame.render_widget(
        Paragraph::new(format!(" {title} ", title = app.screen.title())).style(theme::accent()),
        cols[0],
    );
    frame.render_widget(
        Paragraph::new(app.message.to_string()).style(theme::muted()),
        cols[1],
    );
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Ctrl+K", theme::accent()),
            Span::raw(" Commands  "),
            Span::styled("?", theme::accent()),
            Span::raw(" Help"),
        ]))
        .style(theme::muted()),
        cols[2],
    );
}

#[cfg(test)]
mod audit_tests {
    use super::*;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT_TEST_DATABASE: AtomicU64 = AtomicU64::new(0);

    struct TemporaryDatabase {
        path: PathBuf,
    }

    impl TemporaryDatabase {
        fn open() -> (Self, Database) {
            let id = NEXT_TEST_DATABASE.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "fanger-academy-app-test-{}-{id}.db",
                std::process::id()
            ));
            let database = Database::open(&path).unwrap();
            (Self { path }, database)
        }
    }

    impl Drop for TemporaryDatabase {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
            let _ = std::fs::remove_file(self.path.with_extension("db-wal"));
            let _ = std::fs::remove_file(self.path.with_extension("db-shm"));
        }
    }

    fn conversation(id: &str) -> Conversation {
        Conversation {
            id: id.into(),
            title: id.into(),
            created_at: 1,
            updated_at: 1,
            provider_name: "test".into(),
            model_name: "test-model".into(),
            messages: vec![ChatMessage {
                role: "assistant".into(),
                content: "partial".into(),
                status: MessageStatus::Streaming,
            }],
        }
    }

    #[test]
    fn stopped_response_keeps_partial_text_and_status() {
        let mut store = ConversationStore {
            conversations: vec![conversation("one")],
        };
        assert!(apply_chat_event(
            &mut store,
            &ChatEvent::Stopped {
                conversation_id: "one".into(),
            }
        ));
        let message = &store.conversations[0].messages[0];
        assert_eq!(message.content, "partial");
        assert_eq!(message.status, MessageStatus::Stopped);
    }

    #[test]
    fn stream_events_are_isolated_by_conversation_id() {
        let mut store = ConversationStore {
            conversations: vec![conversation("one"), conversation("two")],
        };
        apply_chat_event(
            &mut store,
            &ChatEvent::Delta {
                conversation_id: "one".into(),
                text: " update".into(),
            },
        );
        assert_eq!(store.conversations[0].messages[0].content, "partial update");
        assert_eq!(store.conversations[1].messages[0].content, "partial");
    }

    #[test]
    fn retry_reuses_the_user_message_without_duplicating_it() {
        let mut conversation = conversation("one");
        conversation.messages = vec![
            ChatMessage {
                role: "user".into(),
                content: "question".into(),
                status: MessageStatus::Complete,
            },
            ChatMessage {
                role: "assistant".into(),
                content: "answer".into(),
                status: MessageStatus::Complete,
            },
        ];
        assert_eq!(
            prepare_retry(&mut conversation).as_deref(),
            Some("question")
        );
        assert!(conversation.messages.is_empty());
    }

    #[test]
    fn settings_toggle_updates_supported_values() {
        let mut settings = crate::settings::Settings::default();
        assert!(toggle_setting(&mut settings, 0));
        assert!(!settings.notifications);
        assert!(toggle_setting(&mut settings, 3));
        assert!(!settings.mouse_enabled);
        assert!(toggle_setting(&mut settings, 8));
        assert!(settings.ai_startup_status);
        assert!(!toggle_setting(&mut settings, 4));
    }

    #[test]
    fn terminal_chat_event_is_not_overwritten_by_channel_disconnect() {
        let (_temporary, database) = TemporaryDatabase::open();
        let mut app = App::new(database).unwrap();
        let mut conversation = conversation("one");
        conversation.messages[0].content = "answer".into();
        app.conversation_store.conversations = vec![conversation];
        app.conversation_selected = 0;
        app.active_chat_conversation_id = Some("one".into());
        app.chat_generating = true;
        let (sender, receiver) = mpsc::channel();
        sender
            .send(ChatEvent::Complete {
                conversation_id: "one".into(),
                text: "answer".into(),
            })
            .unwrap();
        drop(sender);
        app.chat_rx = Some(receiver);

        poll_chat_events(&mut app);

        assert_eq!(
            app.conversation_store.conversations[0].messages[0].status,
            MessageStatus::Complete
        );
        assert_eq!(app.chat_status, "Response complete");
    }

    #[test]
    fn application_state_retains_database_and_exposes_repository_access() {
        let (_temporary, database) = TemporaryDatabase::open();
        database
            .academies()
            .create(&crate::database::repositories::Academy::new(
                "app-academy",
                "APP",
                "Application Academy",
                "",
            ))
            .unwrap();
        let app = App::new(database).unwrap();

        assert_eq!(
            app.database()
                .repositories()
                .academies()
                .get("app-academy")
                .unwrap()
                .unwrap()
                .title,
            "Application Academy"
        );
    }

    #[test]
    fn academy_delete_requires_confirmation_and_supports_cancellation() {
        let (_temporary, database) = TemporaryDatabase::open();
        database
            .academies()
            .create(&crate::database::repositories::Academy::new(
                "delete-test",
                "DEL",
                "Delete Test",
                "",
            ))
            .unwrap();
        let mut app = App::new(database).unwrap();
        app.screen = Screen::Academies;

        assert!(!handle_key(&mut app, KeyCode::Char('x'), KeyModifiers::NONE).unwrap());
        assert!(app.catalog_state.pending_delete.is_some());
        assert!(
            app.database()
                .academies()
                .get("delete-test")
                .unwrap()
                .is_some()
        );

        assert!(!handle_key(&mut app, KeyCode::Char('n'), KeyModifiers::NONE).unwrap());
        assert!(app.catalog_state.pending_delete.is_none());
        assert!(
            app.database()
                .academies()
                .get("delete-test")
                .unwrap()
                .is_some()
        );

        assert!(!handle_key(&mut app, KeyCode::Char('x'), KeyModifiers::NONE).unwrap());
        assert!(!handle_key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE).unwrap());
        assert!(
            app.database()
                .academies()
                .get("delete-test")
                .unwrap()
                .is_none()
        );
    }
}

fn render_provider_form(frame: &mut Frame, app: &mut App) {
    let Some(p) = app.provider_form.as_ref() else {
        return;
    };
    let area = frame.area();
    let rect = Rect::new(
        area.x + area.width.saturating_sub(76).saturating_div(2),
        area.y + 2,
        76.min(area.width.saturating_sub(2)),
        area.height.saturating_sub(4),
    );
    app.provider_form_rect = rect;
    frame.render_widget(Clear, rect);
    let block = Block::default()
        .title(" Provider Configuration ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::VIOLET));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let kind = if p.kind == crate::ai::providers::ProviderKind::Local {
        "Local"
    } else {
        "Remote"
    };
    let secret = if app.provider_api_key.is_empty() {
        if p.api_key_stored {
            "•••••••• (stored)".into()
        } else {
            "(enter API key)".into()
        }
    } else {
        "•".repeat(app.provider_api_key.len())
    };
    let labels = [
        format!("Name: {}", p.name),
        format!("Type: {}", kind),
        format!("Base URL: {}", p.base_url),
        format!("API key: {}", secret),
        format!("Model ID: {}", p.model),
        format!("Context length: {}", p.context_length),
        format!("Max tokens: {}", p.max_tokens),
        format!("Temperature: {}", p.temperature),
        format!("Top-p: {}", p.top_p),
        format!("Timeout: {} seconds", p.timeout_seconds),
        format!("Enabled: {}", p.enabled),
        format!("Custom headers: {}", app.provider_header_input),
    ];
    let mut lines = Vec::new();
    for (i, label) in labels.iter().enumerate() {
        let style = if i == app.provider_field {
            Style::default()
                .fg(theme::CYAN)
                .bg(theme::PANEL_ALT)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme::TEXT)
        };
        lines.push(Line::from(Span::styled(
            format!(
                "{} {}",
                if i == app.provider_field { "›" } else { " " },
                label
            ),
            style,
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("Tab", theme::accent()),
        Span::raw(" fields  "),
        Span::styled("Enter", theme::accent()),
        Span::raw(" save  "),
        Span::styled("Esc", theme::accent()),
        Span::raw(" cancel"),
    ]));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
}

fn render_palette(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    let width = 64.min(area.width.saturating_sub(4));
    let height = 12.min(area.height.saturating_sub(4));
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + (area.height.saturating_sub(height)) / 2;
    let rect = Rect::new(x, y, width, height);
    app.palette_rect = rect;
    frame.render_widget(Clear, rect);
    let block = Block::default()
        .title(" Command Palette ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::VIOLET));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let commands = [
        "Continue last lesson",
        "Open Rust course",
        "Ask AI tutor",
        "Open knowledge library",
        "Start an exam",
        "Explore academies",
        "Open learning history",
        "Open settings",
    ];
    let mut items: Vec<ListItem> = commands
        .iter()
        .filter(|c| c.to_lowercase().contains(&app.palette_input.to_lowercase()))
        .map(|c| ListItem::new(*c))
        .collect();
    if items.is_empty() {
        items.push(ListItem::new("No matching command"));
    }
    frame.render_widget(
        List::new(items)
            .highlight_style(
                Style::default()
                    .fg(theme::CYAN)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("› "),
        Rect::new(
            inner.x,
            inner.y + 1,
            inner.width,
            inner.height.saturating_sub(1),
        ),
    );
    frame.render_widget(
        Paragraph::new(format!("> {}", app.palette_input)).style(Style::default().fg(theme::TEXT)),
        Rect::new(inner.x, inner.y, inner.width, 1),
    );
}

fn render_help(frame: &mut Frame) {
    let area = frame.area();
    let rect = Rect::new(
        area.x + area.width / 4,
        area.y + area.height / 4,
        area.width / 2,
        area.height / 2,
    );
    frame.render_widget(Clear, rect);
    let block = Block::default()
        .title(" Keyboard Shortcuts ")
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::VIOLET));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    frame.render_widget(
        Paragraph::new(vec![
            Line::from("Ctrl+K  Command palette"),
            Line::from("Ctrl+P  Quick navigation"),
            Line::from("Ctrl+F  Search academies"),
            Line::from("Ctrl+L  Continue learning"),
            Line::from("Ctrl+T  AI tutor"),
            Line::from("D C A L E S G  Switch sections"),
            Line::from("Esc  Back  /  Close"),
            Line::from("Q  Quit"),
        ]),
        inner,
    );
}
