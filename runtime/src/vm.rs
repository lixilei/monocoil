use crate::agent::{Message, Output, Role};
use monocoil_common::{AgentId, ResourceUsage, TaskId};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Budget {
    pub max_tokens: u64,
    pub max_cost_microdollars: u64,
    pub max_steps: u32,
    pub max_wall_time_s: u64,
    pub max_concurrent_tools: u8,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            max_tokens: 1_000_000,
            max_cost_microdollars: 1_000_000,
            max_steps: 100,
            max_wall_time_s: 600,
            max_concurrent_tools: 5,
        }
    }
}

#[derive(Debug)]
pub enum VMState {
    Ready,
    Running { step: u32, since: Instant },
    Suspended { reason: SuspendReason },
    WaitingIO { pending_calls: Vec<String> },
    Completed { output: Output },
    Failed { error: String },
    BudgetExhausted { consumed: ResourceMeter },
}

#[derive(Debug, Clone)]
pub enum SuspendReason {
    Preempted,
    ContextExhausted,
    UserRequested,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ResourceMeter {
    pub total_tokens: u64,
    pub total_cost_microdollars: u64,
    pub total_steps: u32,
    pub total_wall_time_ms: u64,
    pub total_tool_calls: u32,
}

impl ResourceMeter {
    pub fn record(&mut self, usage: &ResourceUsage) {
        self.total_tokens += usage.total_tokens();
        self.total_cost_microdollars += usage.cost_microdollars;
        self.total_steps += 1;
    }
    pub fn record_tool_calls(&mut self, count: u32) {
        self.total_tool_calls += count;
    }
}

pub struct AgentVM {
    pub task_id: TaskId,
    pub agent_id: AgentId,
    pub messages: Vec<Message>,
    pub budget: Budget,
    pub state: VMState,
    pub meter: ResourceMeter,
    pub created_at: Instant,
}

#[derive(Debug)]
pub enum BudgetViolation {
    Tokens,
    Cost,
    Steps,
    WallTime,
}

impl AgentVM {
    pub fn new(task_id: TaskId, agent_id: AgentId, system_prompt: String, budget: Budget) -> Self {
        let messages = vec![Message {
            role: Role::System,
            content: system_prompt,
            tool_calls: vec![],
            tool_call_id: None,
        }];
        Self {
            task_id, agent_id, messages, budget,
            state: VMState::Ready,
            meter: ResourceMeter::default(),
            created_at: Instant::now(),
        }
    }

    pub fn check_budget(&self) -> Result<(), BudgetViolation> {
        if self.meter.total_tokens >= self.budget.max_tokens { return Err(BudgetViolation::Tokens); }
        if self.meter.total_cost_microdollars >= self.budget.max_cost_microdollars { return Err(BudgetViolation::Cost); }
        if self.meter.total_steps >= self.budget.max_steps { return Err(BudgetViolation::Steps); }
        if self.created_at.elapsed() >= Duration::from_secs(self.budget.max_wall_time_s) { return Err(BudgetViolation::WallTime); }
        Ok(())
    }

    pub fn record_step(&mut self, usage: &ResourceUsage) { self.meter.record(usage); }
    pub fn suspend(&mut self, reason: SuspendReason) { self.state = VMState::Suspended { reason }; }
    pub fn resume(&mut self) { self.state = VMState::Ready; }
    pub fn complete(&mut self, output: Output) { self.state = VMState::Completed { output }; }
    pub fn fail(&mut self, error: String) { self.state = VMState::Failed { error }; }

    pub fn context_tokens(&self) -> u64 {
        self.messages.iter().map(|m| m.content.len() as u64 / 4).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use monocoil_common::TaskId;

    fn test_vm() -> AgentVM {
        AgentVM::new(TaskId::new(), AgentId("test-agent".into()), "You are a test agent.".into(),
            Budget { max_tokens: 1000, max_cost_microdollars: 500, max_steps: 10, max_wall_time_s: 60, max_concurrent_tools: 3 })
    }

    #[test]
    fn new_vm_starts_ready() {
        let vm = test_vm();
        assert!(matches!(vm.state, VMState::Ready));
        assert_eq!(vm.meter.total_steps, 0);
        assert_eq!(vm.messages.len(), 1);
    }

    #[test]
    fn budget_check_passes_initially() { assert!(test_vm().check_budget().is_ok()); }

    #[test]
    fn budget_check_fails_on_token_exhaustion() {
        let mut vm = test_vm();
        vm.meter.total_tokens = 1001;
        assert!(matches!(vm.check_budget(), Err(BudgetViolation::Tokens)));
    }

    #[test]
    fn budget_check_fails_on_cost_exhaustion() {
        let mut vm = test_vm();
        vm.meter.total_cost_microdollars = 501;
        assert!(matches!(vm.check_budget(), Err(BudgetViolation::Cost)));
    }

    #[test]
    fn budget_check_fails_on_step_exhaustion() {
        let mut vm = test_vm();
        vm.meter.total_steps = 11;
        assert!(matches!(vm.check_budget(), Err(BudgetViolation::Steps)));
    }

    #[test]
    fn suspend_and_resume() {
        let mut vm = test_vm();
        vm.suspend(SuspendReason::Preempted);
        assert!(matches!(vm.state, VMState::Suspended { .. }));
        vm.resume();
        assert!(matches!(vm.state, VMState::Ready));
    }

    #[test]
    fn record_step_updates_meter() {
        let mut vm = test_vm();
        vm.record_step(&ResourceUsage { input_tokens: 100, output_tokens: 50, cost_microdollars: 25 });
        assert_eq!(vm.meter.total_tokens, 150);
        assert_eq!(vm.meter.total_cost_microdollars, 25);
        assert_eq!(vm.meter.total_steps, 1);
    }
}
