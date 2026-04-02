use async_trait::async_trait;
use monocoil_common::{ComputeRequirement, ResourceUsage};
use monocoil_tools::{ToolCall, ToolSpec};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Output {
    pub content: String,
}

#[derive(Debug, Clone)]
pub enum YieldReason {
    Checkpoint,
    WaitingForInput,
}

#[derive(Debug)]
pub enum StepResult {
    ToolCall { calls: Vec<ToolCall>, usage: ResourceUsage },
    Complete { output: Output, usage: ResourceUsage },
    Continue { partial: String, usage: ResourceUsage },
    Yield { reason: YieldReason, usage: ResourceUsage },
}

impl StepResult {
    pub fn usage(&self) -> &ResourceUsage {
        match self {
            StepResult::ToolCall { usage, .. } => usage,
            StepResult::Complete { usage, .. } => usage,
            StepResult::Continue { usage, .. } => usage,
            StepResult::Yield { usage, .. } => usage,
        }
    }
}

#[async_trait]
pub trait AgentRuntime: Send + Sync {
    async fn step(&self, messages: &[Message]) -> StepResult;
    fn compute_requirements(&self) -> Vec<ComputeRequirement>;
    fn tools(&self) -> Vec<ToolSpec>;
}
