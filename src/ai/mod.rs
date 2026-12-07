pub mod client;
pub mod conversations;
pub mod providers;
pub mod secrets;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiStatus {
    Offline,
    Ready,
    Starting,
    Error,
}

impl AiStatus {
    pub fn label(self) -> &'static str {
        match self {
            AiStatus::Offline => "OFFLINE",
            AiStatus::Ready => "READY",
            AiStatus::Starting => "STARTING",
            AiStatus::Error => "ERROR",
        }
    }
}
