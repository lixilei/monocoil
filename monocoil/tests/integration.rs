use monocoil_bus::PreassembledEvent;
use monocoil_common::*;
use monocoil_kernel::*;
use monocoil_queue::*;
use monocoil_runtime::*;
use monocoil_tools::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

fn temp_agents_dir() -> PathBuf {
    std::env::temp_dir().join(format!("monocoil-integ-agents-{}", uuid::Uuid::new_v4()))
}

/// Mock agent that completes after N steps of tool calls.
#[allow(dead_code)]
struct MockRuntime {
    steps_to_complete: u32,
    step_counter: AtomicU32,
}

impl MockRuntime {
    #[allow(dead_code)]
    fn new(steps: u32) -> Self {
        Self { steps_to_complete: steps, step_counter: AtomicU32::new(0) }
    }
}

#[async_trait::async_trait]
impl AgentRuntime for MockRuntime {
    async fn step(&self, _messages: &[Message]) -> StepResult {
        let step = self.step_counter.fetch_add(1, Ordering::SeqCst);
        let usage = ResourceUsage { input_tokens: 100, output_tokens: 50, cost_microdollars: 10 };
        if step + 1 >= self.steps_to_complete {
            StepResult::Complete {
                output: Output { content: format!("done after {} steps", step + 1) },
                usage,
            }
        } else {
            StepResult::ToolCall {
                calls: vec![ToolCall {
                    id: format!("call-{}", step),
                    tool_name: "echo".into(),
                    arguments: serde_json::json!({"step": step}),
                }],
                usage,
            }
        }
    }
    fn compute_requirements(&self) -> Vec<ComputeRequirement> { vec![ComputeRequirement::default()] }
    fn tools(&self) -> Vec<ToolSpec> {
        vec![ToolSpec { name: "echo".into(), description: "test tool".into(), parameters_schema: serde_json::json!({}) }]
    }
}

#[tokio::test]
async fn kernel_idle_and_event_dispatch() {
    let config = KernelConfig {
        scheduling: SchedulingConfig { idle_timeout_ms: 50, ..Default::default() },
        ..Default::default()
    };
    let pool = ComputePool::from_units(vec![]);
    let mut state = KernelState::new(config, pool, temp_agents_dir(), PathBuf::from("/nonexistent"), PathBuf::from("/nonexistent"));

    // First tick: should idle (no events)
    let action = state.tick().await;
    assert!(matches!(action, LoopAction::Idle));

    // Submit a task
    let tx = state.sender();
    tx.send(PreassembledEvent::warm(
        KernelEvent::UserTask(TaskSpec {
            id: TaskId::new(), agent_id: AgentId("test".into()),
            input: "hello world".into(), compute: ComputeRequirement::default(), urgency_override: None,
        }),
        Priority::new(128, 0),
    )).unwrap();

    // Tick ingests and spawns — task fails (no compute units) and result comes back
    state.tick().await;
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    let action = state.tick().await;
    assert!(matches!(action, LoopAction::TaskFailed { .. }));

    let snap = state.metrics().snapshot();
    assert_eq!(snap.tasks_submitted, 1);
    assert_eq!(snap.idle_cycles, 1);
}

#[tokio::test]
async fn priority_ordering_user_before_heartbeat() {
    let config = KernelConfig {
        scheduling: SchedulingConfig { idle_timeout_ms: 500, ..Default::default() },
        ..Default::default()
    };
    let pool = ComputePool::from_units(vec![]);
    let mut state = KernelState::new(config, pool, temp_agents_dir(), PathBuf::from("/nonexistent"), PathBuf::from("/nonexistent"));
    let tx = state.sender();

    tx.send(PreassembledEvent::warm(
        KernelEvent::Heartbeat(HeartbeatPayload { source: "timer".into() }),
        Priority::new(10, 0),
    )).unwrap();
    tx.send(PreassembledEvent::warm(
        KernelEvent::UserTask(TaskSpec {
            id: TaskId::new(), agent_id: AgentId("user".into()),
            input: "urgent".into(), compute: ComputeRequirement::default(), urgency_override: None,
        }),
        Priority::new(200, 0),
    )).unwrap();

    // Process events — user task has higher priority
    state.tick().await;
    state.tick().await;
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    let action = state.tick().await;
    assert!(matches!(action, LoopAction::TaskFailed { .. })); // Fails due to no compute, but was dispatched
    assert_eq!(state.metrics().snapshot().tasks_submitted, 2);
}

#[test]
fn provider_discovery_from_filesystem() {
    let dir = std::env::temp_dir().join(format!("monocoil-e2e-{}", uuid::Uuid::new_v4()));

    let opus_dir = dir.join("text").join("opus");
    std::fs::create_dir_all(&opus_dir).unwrap();
    std::fs::write(opus_dir.join("provider.toml"), r#"
[provider]
name = "opus"
modality = "text"
tier = "high"
concurrency = 5
[limits]
max_context_tokens = 200000
max_input_tokens = 200000
max_output_tokens = 32000
capabilities = ["streaming", "tool_use", "thinking"]
[cost]
input_per_mtok = 15.0
output_per_mtok = 75.0
per_request = 0.0
"#).unwrap();

    let haiku_dir = dir.join("text").join("haiku");
    std::fs::create_dir_all(&haiku_dir).unwrap();
    std::fs::write(haiku_dir.join("provider.toml"), r#"
[provider]
name = "haiku"
modality = "text"
tier = "low"
concurrency = 50
[limits]
max_context_tokens = 200000
max_input_tokens = 200000
max_output_tokens = 8192
capabilities = ["streaming", "tool_use"]
[cost]
input_per_mtok = 0.80
output_per_mtok = 4.0
per_request = 0.0
"#).unwrap();

    let pool = ComputePool::from_filesystem(&dir).unwrap();
    assert_eq!(pool.units().len(), 2);
    let names: Vec<&str> = pool.units().iter().map(|u| u.name.as_str()).collect();
    assert!(names.contains(&"opus"));
    assert!(names.contains(&"haiku"));
    std::fs::remove_dir_all(&dir).ok();
}
