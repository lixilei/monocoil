use monocoil_observe::KernelMetrics;
use monocoil_runtime::*;
use tracing::warn;

#[derive(Debug)]
pub enum ExecOutcome {
    YieldedAtToolCall { call_count: usize },
    Completed { output: Output },
    Continue,
    BudgetExhausted,
    Error(String),
}

pub async fn execute_step(
    vm: &mut AgentVM,
    runtime: &dyn AgentRuntime,
    metrics: &KernelMetrics,
) -> ExecOutcome {
    if let Err(violation) = vm.check_budget() {
        warn!(task_id = %vm.task_id.0, ?violation, "budget exhausted");
        vm.state = VMState::BudgetExhausted { consumed: vm.meter.clone() };
        return ExecOutcome::BudgetExhausted;
    }

    vm.state = VMState::Running {
        step: vm.meter.total_steps + 1,
        since: std::time::Instant::now(),
    };

    let result = runtime.step(&vm.messages).await;
    let usage = result.usage().clone();
    vm.record_step(&usage);
    metrics.record_usage(&usage);

    match result {
        StepResult::ToolCall { calls, .. } => {
            let count = calls.len();
            vm.meter.record_tool_calls(count as u32);
            vm.messages.push(Message {
                role: Role::Assistant, content: String::new(),
                tool_calls: calls.clone(), tool_call_id: None,
            });
            // Tool results are NOT added here — the caller (kernel dispatch loop)
            // is responsible for executing tools through the ToolRegistry and
            // appending Role::Tool messages before the next step.
            vm.state = VMState::Ready;
            ExecOutcome::YieldedAtToolCall { call_count: count }
        }
        StepResult::Complete { output, .. } => {
            vm.complete(output.clone());
            ExecOutcome::Completed { output }
        }
        StepResult::Continue { .. } => {
            vm.state = VMState::Ready;
            ExecOutcome::Continue
        }
        StepResult::Yield { .. } => {
            vm.suspend(SuspendReason::Preempted);
            ExecOutcome::YieldedAtToolCall { call_count: 0 }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use monocoil_common::{AgentId, ComputeRequirement, ResourceUsage, TaskId};
    use monocoil_tools::ToolSpec;
    use std::sync::atomic::{AtomicU32, Ordering};

    struct CountingRuntime {
        complete_at: u32,
        counter: AtomicU32,
    }

    impl CountingRuntime {
        fn new(complete_at: u32) -> Self {
            Self { complete_at, counter: AtomicU32::new(0) }
        }
    }

    #[async_trait::async_trait]
    impl AgentRuntime for CountingRuntime {
        async fn step(&self, _messages: &[Message]) -> StepResult {
            let n = self.counter.fetch_add(1, Ordering::SeqCst);
            let usage = ResourceUsage { input_tokens: 100, output_tokens: 50, cost_microdollars: 10 };
            if n + 1 >= self.complete_at {
                StepResult::Complete { output: Output { content: "done".into() }, usage }
            } else {
                StepResult::ToolCall {
                    calls: vec![monocoil_tools::ToolCall {
                        id: format!("c{}", n), tool_name: "echo".into(), arguments: serde_json::json!({}),
                    }],
                    usage,
                }
            }
        }
        fn compute_requirements(&self) -> Vec<ComputeRequirement> { vec![] }
        fn tools(&self) -> Vec<ToolSpec> { vec![] }
    }

    #[tokio::test]
    async fn executes_until_complete() {
        let runtime = CountingRuntime::new(3);
        let metrics = monocoil_observe::KernelMetrics::new();
        let mut vm = AgentVM::new(TaskId::new(), AgentId("test".into()), "system".into(), Budget::default());
        vm.messages.push(Message { role: Role::User, content: "hello".into(), tool_calls: vec![], tool_call_id: None });

        let r = execute_step(&mut vm, &runtime, &metrics).await;
        assert!(matches!(r, ExecOutcome::YieldedAtToolCall { call_count: 1 }));

        let r = execute_step(&mut vm, &runtime, &metrics).await;
        assert!(matches!(r, ExecOutcome::YieldedAtToolCall { call_count: 1 }));

        let r = execute_step(&mut vm, &runtime, &metrics).await;
        assert!(matches!(r, ExecOutcome::Completed { .. }));
        assert_eq!(vm.meter.total_steps, 3);
    }

    #[tokio::test]
    async fn budget_enforced() {
        let runtime = CountingRuntime::new(100);
        let metrics = monocoil_observe::KernelMetrics::new();
        let mut vm = AgentVM::new(TaskId::new(), AgentId("test".into()), "system".into(),
            Budget { max_steps: 2, ..Budget::default() });
        vm.messages.push(Message { role: Role::User, content: "hello".into(), tool_calls: vec![], tool_call_id: None });

        execute_step(&mut vm, &runtime, &metrics).await;
        execute_step(&mut vm, &runtime, &metrics).await;

        let r = execute_step(&mut vm, &runtime, &metrics).await;
        assert!(matches!(r, ExecOutcome::BudgetExhausted));
    }
}
