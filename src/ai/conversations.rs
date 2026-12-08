use super::client::ChatMessage;
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub provider_name: String,
    #[serde(default)]
    pub model_name: String,
    #[serde(default)]
    pub lesson_id: Option<String>,
    pub messages: Vec<ChatMessage>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ConversationStore {
    pub conversations: Vec<Conversation>,
}

impl ConversationStore {
    pub fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|p| p.join("fanger-academy").join("conversations.json"))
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
                        "Could not load conversation history at {}: {error}",
                        path.display()
                    )),
                ),
            },
            Err(error) => (
                Self::default(),
                Some(format!(
                    "Could not inspect conversation history at {}: {error}",
                    path.display()
                )),
            ),
        }
    }

    fn load_from_path(path: &std::path::Path) -> Result<Self, String> {
        let contents = fs::read_to_string(path).map_err(|error| error.to_string())?;
        let mut store: Self = serde_json::from_str(&contents).map_err(|error| error.to_string())?;
        store.mark_abandoned_streams();
        Ok(store)
    }

    fn mark_abandoned_streams(&mut self) {
        for message in self
            .conversations
            .iter_mut()
            .flat_map(|conversation| conversation.messages.iter_mut())
        {
            if message.status == super::client::MessageStatus::Streaming {
                message.status = super::client::MessageStatus::Interrupted;
            }
        }
    }
    pub fn save(&self) -> Result<(), String> {
        let path = Self::path().ok_or("Could not resolve configuration directory")?;
        self.save_to_path(&path)
    }

    fn save_to_path(&self, path: &std::path::Path) -> Result<(), String> {
        fs::create_dir_all(path.parent().ok_or("Conversation path has no parent")?)
            .map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
        fs::write(&temporary, text).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))
                .map_err(|e| e.to_string())?;
        }
        fs::rename(temporary, path).map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conversation_store_round_trip() {
        let store = ConversationStore {
            conversations: vec![Conversation {
                id: "1".into(),
                title: "Test".into(),
                created_at: 10,
                updated_at: 11,
                provider_name: "Local".into(),
                model_name: "model".into(),
                lesson_id: Some("lesson-1".into()),
                messages: vec![ChatMessage {
                    role: "user".into(),
                    content: "Hello".into(),
                    status: super::super::client::MessageStatus::Complete,
                }],
            }],
        };
        let text = serde_json::to_string(&store).unwrap();
        let restored: ConversationStore = serde_json::from_str(&text).unwrap();
        assert_eq!(restored.conversations[0].title, "Test");
        assert_eq!(restored.conversations[0].model_name, "model");
        assert_eq!(
            restored.conversations[0].lesson_id.as_deref(),
            Some("lesson-1")
        );
    }

    #[test]
    fn file_persistence_retains_partial_message_status() {
        let root = std::env::temp_dir().join(format!(
            "fanger-academy-conversation-test-{}",
            std::process::id()
        ));
        let path = root.join("conversations.json");
        let store = ConversationStore {
            conversations: vec![Conversation {
                id: "partial".into(),
                title: "Partial response".into(),
                created_at: 1,
                updated_at: 2,
                provider_name: "test".into(),
                model_name: "model".into(),
                lesson_id: None,
                messages: vec![ChatMessage {
                    role: "assistant".into(),
                    content: "received".into(),
                    status: super::super::client::MessageStatus::Interrupted,
                }],
            }],
        };
        store.save_to_path(&path).unwrap();
        let restored: ConversationStore =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            restored.conversations[0].messages[0].status,
            super::super::client::MessageStatus::Interrupted
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn legacy_messages_default_to_complete_and_streaming_loads_as_interrupted() {
        let legacy = r#"{"conversations":[{"id":"legacy","title":"legacy","messages":[{"role":"assistant","content":"partial","status":"streaming"},{"role":"user","content":"old"}]}]}"#;
        let mut store: ConversationStore = serde_json::from_str(legacy).unwrap();
        store.mark_abandoned_streams();
        assert_eq!(
            store.conversations[0].messages[0].status,
            super::super::client::MessageStatus::Interrupted
        );
        assert_eq!(
            store.conversations[0].messages[1].status,
            super::super::client::MessageStatus::Complete
        );
    }

    #[test]
    fn file_load_converts_abandoned_streaming_message_to_interrupted() {
        let root = std::env::temp_dir().join(format!(
            "fanger-academy-conversation-load-test-{}",
            std::process::id()
        ));
        let path = root.join("conversations.json");
        fs::create_dir_all(&root).unwrap();
        fs::write(&path, r#"{"conversations":[{"id":"c","title":"c","messages":[{"role":"assistant","content":"partial","status":"streaming"}]}]}"#).unwrap();
        let restored = ConversationStore::load_from_path(&path).unwrap();
        assert_eq!(
            restored.conversations[0].messages[0].status,
            super::super::client::MessageStatus::Interrupted
        );
        fs::remove_dir_all(root).unwrap();
    }
}
