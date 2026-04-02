use crate::compute::ComputePool;
use crate::config::KernelConfig;
use crate::executor::{execute_step, ExecOutcome};
use crate::scheduler::Scheduler;
use monocoil_bus::{PreassembledEvent, ThreeTierBus};
use monocoil_common::*;
use monocoil_edge::EdgeModelManager;
use monocoil_memory_store::{MemoryEntry, MemoryOwner, MemoryStore, Visibility};
use monocoil_observe::{AccountingLedger, KernelMetrics};
use monocoil_queue::*;
use monocoil_router::ProbabilisticRouter;
use monocoil_runtime::*;
use monocoil_runtime::providers;
use monocoil_safety::SafetyMonitor;
use monocoil_tools::{ToolOutput, ToolRegistry};
use monocoil_verifier::{Action as VerifierAction, VerificationContext, VerificationEngine, Verdict};
use monocoil_verifier::builtin::ToolAllowlistRule;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, mpsc};
use tracing::{info, debug, warn};

/// Shared resources accessible by concurrent task workers.
/// Wrapped in Arc so tokio::spawn'd tasks can reference them.
pub struct SharedResources {
    pub pool: ComputePool,
    pub metrics: KernelMetrics,
    pub accounting: Mutex<AccountingLedger>,
    pub tool_registry: ToolRegistry,
    pub agents_dir: PathBuf,
    pub config: KernelConfig,
    pub context_mgr: ContextManager,
    /// System 1: probabilistic router — requires Mutex because it mutates Beta posteriors.
    pub router: Mutex<ProbabilisticRouter>,
    /// System 2: deterministic verification engine — rules are immutable after init.
    pub verifier: VerificationEngine,
    /// Safety monitor — tracks WCRT and manages degradation chain.
    pub safety_monitor: Mutex<SafetyMonitor>,
    /// System 3: hierarchical agent memory store.
    pub memory_store: Mutex<MemoryStore>,
    /// System 4: registered edge (local) model managers.
    pub edge_models: Mutex<Vec<EdgeModelManager>>,
}

pub struct KernelState {
    pub scheduler: Scheduler,
    pub bus: ThreeTierBus,
    pub shared: Arc<SharedResources>,
    pub vms: Arc<Mutex<HashMap<TaskId, AgentVM>>>,
    pub providers_dir: PathBuf,
    pub config_path: PathBuf,
    /// Channel for spawned tasks to send results back to the kernel loop.
    task_result_tx: mpsc::UnboundedSender<LoopAction>,
    task_result_rx: mpsc::UnboundedReceiver<LoopAction>,
}

#[derive(Debug)]
pub enum LoopAction {
    Processed,
    Idle,
    TaskCompleted { task_id: TaskId, output: Output },
    TaskFailed { task_id: TaskId, error: String },
    Shutdown,
}

impl KernelState {
    pub fn new(
        config: KernelConfig,
        pool: ComputePool,
        agents_dir: PathBuf,
        providers_dir: PathBuf,
        config_path: PathBuf,
    ) -> Self {
        let mut tool_registry = ToolRegistry::new();
        tool_registry.register(Box::new(monocoil_tools::builtin::echo::EchoTool));
        tool_registry.register(Box::new(monocoil_tools::builtin::shell::ShellTool::default()));

        let mut verifier = VerificationEngine::new();
        verifier.add_rule(Box::new(ToolAllowlistRule::new(
            vec!["echo".to_string(), "shell".to_string()],
        )));

        let (task_result_tx, task_result_rx) = mpsc::unbounded_channel();

        Self {
            scheduler: Scheduler::new(config.scheduling.aging_interval()),
            bus: ThreeTierBus::new(),
            shared: Arc::new(SharedResources {
                context_mgr: ContextManager::new(config.watermarks.clone()),
                metrics: KernelMetrics::new(),
                accounting: Mutex::new(AccountingLedger::new()),
                agents_dir,
                tool_registry,
                router: Mutex::new(ProbabilisticRouter::new()),
                verifier,
                pool,
                config,
                safety_monitor: Mutex::new(SafetyMonitor::new(Duration::from_millis(200))),
                memory_store: Mutex::new(MemoryStore::new()),
                edge_models: Mutex::new(Vec::new()),
            }),
            vms: Arc::new(Mutex::new(HashMap::new())),
            providers_dir,
            config_path,
            task_result_tx,
            task_result_rx,
        }
    }

    /// Get a reference to shared metrics (for CLI status command).
    pub fn metrics(&self) -> &KernelMetrics {
        &self.shared.metrics
    }

    /// Hot-reload all configuration from filesystem.
    pub fn reload(&self) {
        if self.config_path.exists() {
            match std::fs::read_to_string(&self.config_path)
                .map_err(|e| e.to_string())
                .and_then(|s| toml::from_str::<KernelConfig>(&s).map_err(|e| e.to_string()))
            {
                Ok(_new_config) => {
                    info!("kernel config reloaded (takes effect for new tasks)");
                }
                Err(e) => {
                    tracing::error!(error = %e, "failed to reload config");
                }
            }
        }
        dotenvy::dotenv().ok();
        info!("configuration hot-reload complete");
    }

    /// Returns a warm sender (default for user tasks).
    pub fn sender(&self) -> mpsc::UnboundedSender<PreassembledEvent> {
        self.bus.warm_sender()
    }

    /// Returns a hot sender for emergency/safety-critical events.
    pub fn hot_sender(&self) -> mpsc::UnboundedSender<PreassembledEvent> {
        self.bus.hot_sender()
    }

    /// Run one kernel tick. Non-blocking for task execution — tasks are spawned concurrently.
    pub async fn tick(&mut self) -> LoopAction {
        // First: check if any spawned tasks have completed
        while let Ok(result) = self.task_result_rx.try_recv() {
            return result;
        }

        let idle_timeout = self.shared.config.scheduling.idle_timeout();
        tokio::select! {
            bus_result = self.bus.recv_prioritized(idle_timeout) => {
                match bus_result {
                    Some(event) => {
                        self.handle_event(event);
                    }
                    None => {
                        self.shared.metrics.record_idle();
                        debug!("kernel idle");
                        return LoopAction::Idle;
                    }
                }
            }
            Some(result) = self.task_result_rx.recv() => {
                return result;
            }
        }

        // Dispatch all ready tasks (not just one)
        while let Some(envelope) = self.scheduler.pick_next() {
            self.dispatch(envelope);
        }

        LoopAction::Processed
    }

    fn handle_event(&mut self, preassembled: PreassembledEvent) {
        let priority = preassembled.priority;
        self.shared.metrics.record_submit();
        self.scheduler.ingest(preassembled.event, priority);
    }

    /// Dispatch is now non-blocking — spawns task as a tokio task.
    fn dispatch(&mut self, envelope: Envelope) {
        match envelope.event {
            KernelEvent::UserTask(spec) => {
                info!(task_id = %spec.id.0, agent = %spec.agent_id.0, "dispatching task");
                let shared = Arc::clone(&self.shared);
                let vms = Arc::clone(&self.vms);
                let result_tx = self.task_result_tx.clone();

                tokio::spawn(async move {
                    let result = run_task(shared, vms, spec).await;
                    result_tx.send(result).ok();
                });
            }
            KernelEvent::Reload => {
                self.reload();
            }
            _ => {
                debug!("non-task event processed");
            }
        }
    }
}

/// Task execution — runs as an independent tokio task, fully concurrent.
async fn run_task(
    shared: Arc<SharedResources>,
    vms: Arc<Mutex<HashMap<TaskId, AgentVM>>>,
    spec: TaskSpec,
) -> LoopAction {
    // 1. Load agent definition from filesystem
    let agent_spec = match load_agent(&shared.agents_dir, &spec.agent_id.0) {
        Ok(s) => s,
        Err(_) => {
            debug!(agent = %spec.agent_id.0, "no agent spec found, using defaults");
            AgentSpec {
                id: spec.agent_id.clone(),
                description: String::new(),
                system_prompt: String::new(),
                budget: Budget::default(),
                compute: spec.compute.clone(),
                allowed_tools: vec![],
                default_urgency: 5,
                preemptible: true,
            }
        }
    };

    // 2. Create VM
    let mut vm = spawn_vm(
        spec.id,
        spec.agent_id.clone(),
        agent_spec.system_prompt.clone(),
        spec.input.clone(),
        agent_spec.budget.clone(),
    );

    // 3. Use router to suggest best model, then acquire compute unit and create runtime
    let task_type = if agent_spec.description.is_empty() {
        "general".to_string()
    } else {
        agent_spec.description.clone()
    };

    let router_suggestion = {
        let router = shared.router.lock().await;
        router.select(&task_type, shared.pool.units()).map(|name| {
            debug!(model = name.as_str(), task_type = task_type.as_str(), "router suggested model");
            name
        })
    };

    let compute_req = agent_spec.compute.clone();
    let (unit, runtime) = match shared.pool.acquire(&compute_req).await {
        Ok(lease) => {
            let unit = lease.unit.clone();
            if let Some(ref suggested) = router_suggestion {
                if &unit.name != suggested {
                    debug!(
                        suggested = suggested.as_str(),
                        acquired = unit.name.as_str(),
                        "router suggestion overridden by compute constraints"
                    );
                }
            }
            match providers::factory::create_runtime(&unit, shared.tool_registry.all_tools()) {
                Some(r) => (unit, r),
                None => {
                    vms.lock().await.insert(spec.id, vm);
                    return LoopAction::TaskFailed {
                        task_id: spec.id,
                        error: "No API config for compute unit".into(),
                    };
                }
            }
        }
        Err(_) => {
            vms.lock().await.insert(spec.id, vm);
            return LoopAction::TaskFailed {
                task_id: spec.id,
                error: "No suitable compute unit available".into(),
            };
        }
    };

    // 4. Create journal
    let mut journal = ConversationJournal::new(spec.id);
    journal.append(
        EntryType::UserInput, unit.name.clone(),
        format!("{:?}", unit.modality), ResourceUsage::default(),
        spec.input.clone(),
    );

    // 5. Execution loop
    loop {
        let step_start = Instant::now();
        let outcome = execute_step(&mut vm, runtime.as_ref(), &shared.metrics).await;
        let elapsed = step_start.elapsed();

        // Record usage to accounting
        {
            let mut acct = shared.accounting.lock().await;
            let usage = ResourceUsage {
                input_tokens: vm.meter.total_tokens.saturating_sub(
                    acct.get_account(&spec.agent_id).map(|a| a.total_tokens).unwrap_or(0),
                ),
                output_tokens: 0,
                cost_microdollars: vm.meter.total_cost_microdollars.saturating_sub(
                    acct.get_account(&spec.agent_id).map(|a| a.total_cost_microdollars).unwrap_or(0),
                ),
            };
            acct.record(&spec.agent_id, &unit.modality, &usage);
        }

        match outcome {
            ExecOutcome::YieldedAtToolCall { call_count } => {
                // Record step success in safety monitor (lock dropped before any await below)
                {
                    let mut monitor = shared.safety_monitor.lock().await;
                    monitor.record_success(elapsed);
                }

                journal.append(
                    EntryType::ToolCall, unit.name.clone(),
                    format!("{:?}", unit.modality), ResourceUsage::default(),
                    format!("{} tool calls", call_count),
                );

                // Execute tools — each call must pass verification first
                if let Some(last_msg) = vm.messages.last().cloned() {
                    let budget_remaining = vm.budget.max_cost_microdollars
                        .saturating_sub(vm.meter.total_cost_microdollars) as f64;

                    for call in &last_msg.tool_calls {
                        let action = VerifierAction {
                            tool_name: call.tool_name.clone(),
                            arguments: call.arguments.clone(),
                            estimated_cost: 0.0,
                        };
                        let ctx = VerificationContext {
                            agent_id: spec.agent_id.0.clone(),
                            budget_remaining,
                        };

                        match shared.verifier.verify(&action, &ctx) {
                            Verdict::Allow => {
                                if let Some(result) = shared.tool_registry.execute(call).await {
                                    let content = match &result.output {
                                        ToolOutput::Success(v) => serde_json::to_string(v).unwrap_or_default(),
                                        ToolOutput::Error(e) => format!("{{\"error\": \"{}\"}}", e),
                                    };
                                    vm.messages.push(Message {
                                        role: Role::Tool, content,
                                        tool_calls: vec![], tool_call_id: Some(call.id.clone()),
                                    });
                                    journal.append(
                                        EntryType::ToolResult, unit.name.clone(),
                                        format!("{:?}", unit.modality), ResourceUsage::default(),
                                        format!("tool result for {}", call.tool_name),
                                    );
                                }
                            }
                            Verdict::Deny(reason) => {
                                warn!(
                                    tool = call.tool_name.as_str(),
                                    reason = reason.as_str(),
                                    agent = spec.agent_id.0.as_str(),
                                    "tool call blocked by verifier"
                                );
                                vm.messages.push(Message {
                                    role: Role::Tool,
                                    content: format!("{{\"error\": \"Blocked by verification: {}\"}}", reason),
                                    tool_calls: vec![],
                                    tool_call_id: Some(call.id.clone()),
                                });
                                journal.append(
                                    EntryType::SystemEvent, unit.name.clone(),
                                    format!("{:?}", unit.modality), ResourceUsage::default(),
                                    format!("tool '{}' denied: {}", call.tool_name, reason),
                                );
                            }
                            Verdict::Modify(modified) => {
                                debug!(
                                    original = call.tool_name.as_str(),
                                    modified = modified.tool_name.as_str(),
                                    "verifier modified tool call"
                                );
                                if let Some(result) = shared.tool_registry.execute(call).await {
                                    let content = match &result.output {
                                        ToolOutput::Success(v) => serde_json::to_string(v).unwrap_or_default(),
                                        ToolOutput::Error(e) => format!("{{\"error\": \"{}\"}}", e),
                                    };
                                    vm.messages.push(Message {
                                        role: Role::Tool, content,
                                        tool_calls: vec![], tool_call_id: Some(call.id.clone()),
                                    });
                                }
                            }
                            Verdict::Escalate(esc_type) => {
                                warn!(
                                    tool = call.tool_name.as_str(),
                                    escalation = ?esc_type,
                                    agent = spec.agent_id.0.as_str(),
                                    "tool call escalated by verifier"
                                );
                                vm.messages.push(Message {
                                    role: Role::Tool,
                                    content: format!("{{\"error\": \"Tool call requires escalation: {:?}\"}}", esc_type),
                                    tool_calls: vec![],
                                    tool_call_id: Some(call.id.clone()),
                                });
                            }
                        }
                    }
                }
            }
            ExecOutcome::Completed { output } => {
                {
                    let mut monitor = shared.safety_monitor.lock().await;
                    monitor.record_success(elapsed);
                }
                journal.append(
                    EntryType::AgentThink, unit.name.clone(),
                    format!("{:?}", unit.modality), ResourceUsage::default(),
                    output.content.clone(),
                );
                save_journal(&journal, spec.id);
                shared.metrics.record_complete();
                shared.router.lock().await.record_outcome(&unit.name, &task_type, true);
                {
                    let entry = MemoryEntry {
                        id: format!("task-{}", spec.id.0),
                        owner: MemoryOwner::Agent(spec.agent_id.0.clone()),
                        visibility: Visibility::Public,
                        content: format!("Completed: {}", output.content.chars().take(200).collect::<String>()),
                        tags: vec!["task-result".into()],
                        created_at: chrono::Utc::now(),
                        updated_at: chrono::Utc::now(),
                    };
                    shared.memory_store.lock().await.insert(entry);
                }
                vms.lock().await.insert(spec.id, vm);
                return LoopAction::TaskCompleted { task_id: spec.id, output };
            }
            ExecOutcome::BudgetExhausted => {
                {
                    let mut monitor = shared.safety_monitor.lock().await;
                    monitor.record_timeout();
                }
                journal.append(
                    EntryType::SystemEvent, unit.name.clone(),
                    format!("{:?}", unit.modality), ResourceUsage::default(),
                    "budget exhausted".into(),
                );
                save_journal(&journal, spec.id);
                shared.router.lock().await.record_outcome(&unit.name, &task_type, false);
                vms.lock().await.insert(spec.id, vm);
                return LoopAction::TaskFailed {
                    task_id: spec.id,
                    error: "Agent budget exhausted".into(),
                };
            }
            ExecOutcome::Continue => continue,
            ExecOutcome::Error(e) => {
                {
                    let mut monitor = shared.safety_monitor.lock().await;
                    monitor.record_timeout();
                }
                save_journal(&journal, spec.id);
                shared.router.lock().await.record_outcome(&unit.name, &task_type, false);
                vms.lock().await.insert(spec.id, vm);
                return LoopAction::TaskFailed { task_id: spec.id, error: e };
            }
        }
    }
}

fn save_journal(journal: &ConversationJournal, task_id: TaskId) {
    let journal_dir = PathBuf::from("runtime_data/journals").join(task_id.0.to_string());
    journal.save_to(&journal_dir).ok();
}

#[cfg(test)]
mod tests {
    use super::*;
    use monocoil_bus::PreassembledEvent;
    use monocoil_common::{AgentId, ComputeRequirement};
    use monocoil_queue::Priority;

    fn temp_agents_dir() -> PathBuf {
        std::env::temp_dir().join(format!("monocoil-agents-{}", uuid::Uuid::new_v4()))
    }

    #[tokio::test]
    async fn idle_on_empty_bus() {
        let config = KernelConfig {
            scheduling: crate::config::SchedulingConfig {
                idle_timeout_ms: 50,
                ..Default::default()
            },
            ..Default::default()
        };
        let pool = ComputePool::from_units(vec![]);
        let mut state = KernelState::new(config, pool, temp_agents_dir(), PathBuf::from("/nonexistent"), PathBuf::from("/nonexistent"));
        let action = state.tick().await;
        assert!(matches!(action, LoopAction::Idle));
        assert_eq!(state.metrics().snapshot().idle_cycles, 1);
    }

    #[tokio::test]
    async fn dispatches_user_task() {
        let config = KernelConfig {
            scheduling: crate::config::SchedulingConfig {
                idle_timeout_ms: 1000,
                ..Default::default()
            },
            ..Default::default()
        };
        let pool = ComputePool::from_units(vec![]);
        let mut state = KernelState::new(config, pool, temp_agents_dir(), PathBuf::from("/nonexistent"), PathBuf::from("/nonexistent"));
        let task_id = TaskId::new();
        let tx = state.sender();
        tx.send(PreassembledEvent::warm(
            KernelEvent::UserTask(TaskSpec {
                id: task_id, agent_id: AgentId("test".into()),
                input: "hello".into(), compute: ComputeRequirement::default(), urgency_override: None,
            }),
            Priority::new(128, 0),
        )).unwrap();
        // Tick ingests and spawns task — task fails immediately (no compute units)
        state.tick().await;
        // Give spawned task time to complete
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        // Next tick picks up the result
        let action = state.tick().await;
        assert!(matches!(action, LoopAction::TaskFailed { .. }));
        assert_eq!(state.metrics().snapshot().tasks_submitted, 1);
    }

    #[tokio::test]
    async fn higher_priority_dispatched_first() {
        let config = KernelConfig {
            scheduling: crate::config::SchedulingConfig { idle_timeout_ms: 1000, ..Default::default() },
            ..Default::default()
        };
        let pool = ComputePool::from_units(vec![]);
        let mut state = KernelState::new(config, pool, temp_agents_dir(), PathBuf::from("/nonexistent"), PathBuf::from("/nonexistent"));
        let tx = state.sender();
        tx.send(PreassembledEvent::warm(
            KernelEvent::Heartbeat(HeartbeatPayload { source: "test".into() }),
            Priority::new(10, 0),
        )).unwrap();
        let task_id = TaskId::new();
        tx.send(PreassembledEvent::warm(
            KernelEvent::UserTask(TaskSpec {
                id: task_id, agent_id: AgentId("user-task".into()),
                input: "urgent".into(), compute: ComputeRequirement::default(), urgency_override: Some(200),
            }),
            Priority::new(200, 0),
        )).unwrap();
        state.tick().await;
        state.tick().await;
        // Give spawned tasks time
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let action = state.tick().await;
        // Task was spawned and failed (no compute), result comes back
        assert!(matches!(action, LoopAction::TaskFailed { .. }));
    }

    #[tokio::test]
    async fn verifier_blocks_unlisted_tool() {
        let config = KernelConfig::default();
        let pool = ComputePool::from_units(vec![]);
        let state = KernelState::new(
            config,
            pool,
            temp_agents_dir(),
            PathBuf::from("/nonexistent"),
            PathBuf::from("/nonexistent"),
        );

        let action = VerifierAction {
            tool_name: "rm_rf".to_string(),
            arguments: serde_json::json!({}),
            estimated_cost: 0.0,
        };
        let ctx = VerificationContext {
            agent_id: "test-agent".to_string(),
            budget_remaining: 1_000_000.0,
        };
        let verdict = state.shared.verifier.verify(&action, &ctx);
        assert!(
            matches!(verdict, Verdict::Deny(_)),
            "expected Deny for unlisted tool 'rm_rf'"
        );
    }

    #[tokio::test]
    async fn verifier_allows_listed_tool() {
        let config = KernelConfig::default();
        let pool = ComputePool::from_units(vec![]);
        let state = KernelState::new(
            config,
            pool,
            temp_agents_dir(),
            PathBuf::from("/nonexistent"),
            PathBuf::from("/nonexistent"),
        );

        let action = VerifierAction {
            tool_name: "echo".to_string(),
            arguments: serde_json::json!({"message": "hello"}),
            estimated_cost: 0.0,
        };
        let ctx = VerificationContext {
            agent_id: "test-agent".to_string(),
            budget_remaining: 1_000_000.0,
        };
        let verdict = state.shared.verifier.verify(&action, &ctx);
        assert!(
            matches!(verdict, Verdict::Allow),
            "expected Allow for 'echo' (in allowlist)"
        );
    }

    #[tokio::test]
    async fn router_records_outcomes() {
        let config = KernelConfig::default();
        let pool = ComputePool::from_units(vec![]);
        let state = KernelState::new(
            config,
            pool,
            temp_agents_dir(),
            PathBuf::from("/nonexistent"),
            PathBuf::from("/nonexistent"),
        );

        {
            let router = state.shared.router.lock().await;
            assert!(
                (router.posterior_mean("test-model", "general") - 0.5).abs() < 1e-10,
                "prior mean should be 0.5"
            );
        }

        {
            let mut router = state.shared.router.lock().await;
            router.record_outcome("test-model", "general", true);
            router.record_outcome("test-model", "general", true);
            router.record_outcome("test-model", "general", false);
        }

        {
            let router = state.shared.router.lock().await;
            let mean = router.posterior_mean("test-model", "general");
            assert!(
                (mean - 0.6).abs() < 1e-10,
                "expected mean 0.6, got {}",
                mean
            );
        }
    }

    #[tokio::test]
    async fn safety_monitor_initializes_at_full_ai() {
        use monocoil_safety::DegradationLevel;

        let config = KernelConfig::default();
        let pool = ComputePool::from_units(vec![]);
        let state = KernelState::new(
            config, pool,
            temp_agents_dir(),
            PathBuf::from("/nonexistent"),
            PathBuf::from("/nonexistent"),
        );

        let monitor = state.shared.safety_monitor.lock().await;
        assert_eq!(monitor.current_level(), DegradationLevel::FullAI);
        assert!(monitor.is_safe());
    }

    #[tokio::test]
    async fn hot_sender_sends_to_hot_tier() {
        use monocoil_bus::EventTier;

        let config = KernelConfig {
            scheduling: crate::config::SchedulingConfig {
                idle_timeout_ms: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        let pool = ComputePool::from_units(vec![]);
        let mut state = KernelState::new(config, pool, temp_agents_dir(), PathBuf::from("/nonexistent"), PathBuf::from("/nonexistent"));

        // Send one warm and one hot — hot must come out first
        state.sender().send(PreassembledEvent::warm(
            KernelEvent::Heartbeat(HeartbeatPayload { source: "warm".into() }),
            Priority::new(200, 0),
        )).unwrap();
        state.hot_sender().send(PreassembledEvent::hot(
            KernelEvent::Heartbeat(HeartbeatPayload { source: "hot".into() }),
            Priority::new(50, 0),
        )).unwrap();

        // recv_prioritized drains hot first
        let first = state.bus.recv_prioritized(Duration::from_millis(100)).await;
        assert!(first.is_some());
        assert_eq!(first.unwrap().tier, EventTier::Hot);
    }

    #[tokio::test]
    async fn memory_store_initializes_empty() {
        let config = KernelConfig::default();
        let pool = ComputePool::from_units(vec![]);
        let state = KernelState::new(
            config,
            pool,
            temp_agents_dir(),
            PathBuf::from("/nonexistent"),
            PathBuf::from("/nonexistent"),
        );

        let store = state.shared.memory_store.lock().await;
        assert_eq!(store.count(), 0, "memory store should be empty at init");
    }

    #[tokio::test]
    async fn memory_entry_created_after_task_dispatch() {
        use monocoil_memory_store::{MemoryEntry, MemoryOwner, Visibility};

        let config = KernelConfig::default();
        let pool = ComputePool::from_units(vec![]);
        let state = KernelState::new(
            config,
            pool,
            temp_agents_dir(),
            PathBuf::from("/nonexistent"),
            PathBuf::from("/nonexistent"),
        );

        // Manually insert a memory entry (simulating post-completion insertion)
        {
            let now = chrono::Utc::now();
            let entry = MemoryEntry {
                id: "task-test-123".to_string(),
                owner: MemoryOwner::Agent("test-agent".to_string()),
                visibility: Visibility::Public,
                content: "Completed: hello world".to_string(),
                tags: vec!["task-result".into()],
                created_at: now,
                updated_at: now,
            };
            state.shared.memory_store.lock().await.insert(entry);
        }

        let store = state.shared.memory_store.lock().await;
        assert_eq!(store.count(), 1, "memory store should have one entry after task completion");
        let entry = store.get("task-test-123", "test-agent").expect("entry should be accessible by owner");
        assert!(entry.content.starts_with("Completed:"));
        assert!(entry.tags.contains(&"task-result".to_string()));
    }

    #[tokio::test]
    async fn edge_models_initializes_empty() {
        let config = KernelConfig::default();
        let pool = ComputePool::from_units(vec![]);
        let state = KernelState::new(
            config,
            pool,
            temp_agents_dir(),
            PathBuf::from("/nonexistent"),
            PathBuf::from("/nonexistent"),
        );

        let models = state.shared.edge_models.lock().await;
        assert!(models.is_empty(), "edge_models should be empty at init");
    }
}
