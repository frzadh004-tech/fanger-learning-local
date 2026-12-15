pub mod assessment;
pub mod client;
pub mod conversations;
pub mod hub;
pub mod learning_plan;
pub mod lesson_content;
pub mod providers;
pub mod secrets;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiStatus {
    Offline,
    Ready,
    Starting,
    Error,
}
