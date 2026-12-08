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
