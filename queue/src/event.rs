use monocoil_common::{AgentId, TaskId, ComputeRequirement};

#[derive(Debug)]
pub enum KernelEvent {
    UserTask(TaskSpec),
    Heartbeat(HeartbeatPayload),
    ExternalMessage(ExternalMsg),
    AgentMessage(AgentMsg),
    ResourceEvent(ResourceChange),
    /// Hot-reload all configuration from filesystem
    Reload,
}

#[derive(Debug, Clone)]
pub struct TaskSpec {
    pub id: TaskId,
    pub agent_id: AgentId,
    pub input: String,
    pub compute: ComputeRequirement,
    pub urgency_override: Option<u8>,
}

#[derive(Debug, Clone)]
pub struct HeartbeatPayload {
    pub source: String,
}

#[derive(Debug, Clone)]
pub struct ExternalMsg {
    pub source: String,
    pub payload: String,
}

#[derive(Debug, Clone)]
pub struct AgentMsg {
    pub from: AgentId,
    pub to: AgentId,
    pub payload: String,
}

#[derive(Debug, Clone)]
pub enum ResourceChange {
    ProviderOnline(String),
    ProviderOffline(String),
    QuotaRefresh(String),
}

#[derive(Debug, Clone)]
pub enum EventSource {
    User,
    System,
    External(String),
    Agent(AgentId),
}
