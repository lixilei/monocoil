/// v2 integration tests — verify the full v2 pipeline across crate boundaries.
///
/// Each test exercises a single v2 subsystem from the perspective of the
/// `monocoil` binary crate, which is the only place all crates compose.
use std::collections::HashSet;
use std::time::Duration;

// ── Test 1: Probabilistic Router learns from outcomes ────────────────────────

#[test]
fn router_learns_model_performance() {
    use monocoil_common::{CostModel, Modality, ModelLimits, Tier, ComputeUnit};
    use monocoil_router::ProbabilisticRouter;

    let mut router = ProbabilisticRouter::new();

    // Record 10 successes for model-a, 10 failures for model-b.
    for _ in 0..10 {
        router.record_outcome("model-a", "coding", true);
        router.record_outcome("model-b", "coding", false);
    }

    // Posterior means should reflect the outcomes.
    assert!(
        router.posterior_mean("model-a", "coding") > router.posterior_mean("model-b", "coding"),
        "model-a posterior should exceed model-b after 10 successes vs 10 failures"
    );

    // Build equal-cost, equal-latency candidates to isolate quality signal.
    let candidates = vec![
        ComputeUnit {
            name: "model-a".to_string(),
            modality: Modality::Text,
            tier: Tier::Medium,
            concurrency: 4,
            latency_hint_ms: 100,
            limits: ModelLimits {
                max_context_tokens: 32_000,
                max_input_tokens: 32_000,
                max_output_tokens: 4096,
                capabilities: HashSet::new(),
            },
            cost: CostModel {
                input_per_mtok: 0.0,
                output_per_mtok: 0.0,
                per_request: 0.01,
                per_second: None,
            },
            api: None,
        },
        ComputeUnit {
            name: "model-b".to_string(),
            modality: Modality::Text,
            tier: Tier::Medium,
            concurrency: 4,
            latency_hint_ms: 100,
            limits: ModelLimits {
                max_context_tokens: 32_000,
                max_input_tokens: 32_000,
                max_output_tokens: 4096,
                capabilities: HashSet::new(),
            },
            cost: CostModel {
                input_per_mtok: 0.0,
                output_per_mtok: 0.0,
                per_request: 0.01,
                per_second: None,
            },
            api: None,
        },
    ];

    // After strong signal, the deterministic sample (pseudo-normal) should
    // favour model-a. The sampler is deterministic for a given (alpha, beta),
    // so select() is stable — we just verify the outcome once.
    let selected = router.select("coding", &candidates).expect("should select a model");
    assert_eq!(
        selected, "model-a",
        "router should prefer model-a after 10 successes vs 10 failures"
    );
}

// ── Test 2: Verification engine blocks unauthorized tools ────────────────────

#[test]
fn verifier_blocks_unauthorized_tool() {
    use monocoil_verifier::{
        Action, VerificationContext, VerificationEngine, Verdict,
    };
    use monocoil_verifier::builtin::ToolAllowlistRule;

    let mut engine = VerificationEngine::new();
    engine.add_rule(Box::new(ToolAllowlistRule::new(["echo".to_string()])));

    let action = Action {
        tool_name: "rm".to_string(),
        arguments: serde_json::json!({}),
        estimated_cost: 0.0,
    };
    let ctx = VerificationContext {
        agent_id: "test-agent".to_string(),
        budget_remaining: 1000.0,
    };

    let verdict = engine.verify(&action, &ctx);
    assert!(
        matches!(verdict, Verdict::Deny(_)),
        "engine must deny tool 'rm' not in allowlist ['echo']"
    );

    if let Verdict::Deny(reason) = verdict {
        assert!(reason.contains("rm"), "deny reason should name the blocked tool");
    }
}

// ── Test 3: Verification engine allows listed tools ──────────────────────────

#[test]
fn verifier_allows_listed_tool() {
    use monocoil_verifier::{
        Action, VerificationContext, VerificationEngine, Verdict,
    };
    use monocoil_verifier::builtin::ToolAllowlistRule;

    let mut engine = VerificationEngine::new();
    engine.add_rule(Box::new(ToolAllowlistRule::new(["echo".to_string(), "read_file".to_string()])));

    let action = Action {
        tool_name: "echo".to_string(),
        arguments: serde_json::json!({"msg": "hello"}),
        estimated_cost: 0.0,
    };
    let ctx = VerificationContext {
        agent_id: "agent-a".to_string(),
        budget_remaining: 100.0,
    };

    assert!(
        matches!(engine.verify(&action, &ctx), Verdict::Allow),
        "engine must allow tool 'echo' which is in the allowlist"
    );
}

// ── Test 4: Three-tier bus priority ordering ─────────────────────────────────

#[tokio::test]
async fn bus_hot_before_warm_before_cold() {
    use monocoil_bus::{ThreeTierBus, PreassembledEvent};
    use monocoil_bus::tier::EventTier;
    use monocoil_queue::{HeartbeatPayload, KernelEvent, Priority};

    fn heartbeat(source: &str) -> KernelEvent {
        KernelEvent::Heartbeat(HeartbeatPayload { source: source.into() })
    }

    let mut bus = ThreeTierBus::new();

    // Enqueue in reverse priority order: cold first, then warm, then hot.
    bus.cold_sender()
        .send(PreassembledEvent::cold(heartbeat("cold")))
        .unwrap();
    bus.warm_sender()
        .send(PreassembledEvent::warm(heartbeat("warm"), Priority::new(100, 0)))
        .unwrap();
    bus.hot_sender()
        .send(PreassembledEvent::hot(heartbeat("hot"), Priority::new(200, 0)))
        .unwrap();

    let timeout = Duration::from_secs(1);

    let first = bus.recv_prioritized(timeout).await.expect("should receive hot event");
    assert_eq!(first.tier, EventTier::Hot, "first received event must be Hot");

    let second = bus.recv_prioritized(timeout).await.expect("should receive warm event");
    assert_eq!(second.tier, EventTier::Warm, "second received event must be Warm");

    let third = bus.recv_prioritized(timeout).await.expect("should receive cold event");
    assert_eq!(third.tier, EventTier::Cold, "third received event must be Cold");
}

// ── Test 5: Memory store access control ─────────────────────────────────────

#[test]
fn memory_private_entries_not_accessible_by_others() {
    use chrono::Utc;
    use monocoil_memory_store::{MemoryEntry, MemoryOwner, MemoryStore, Visibility};

    let mut store = MemoryStore::new();
    let now = Utc::now();

    store.insert(MemoryEntry {
        id: "secret-1".to_string(),
        owner: MemoryOwner::Agent("agent-a".to_string()),
        visibility: Visibility::Private,
        content: "agent-a's private thought".to_string(),
        tags: vec![],
        created_at: now,
        updated_at: now,
    });

    // agent-b must not see it.
    assert!(
        store.get("secret-1", "agent-b").is_none(),
        "agent-b must not access agent-a's private entry"
    );

    // agent-a must see it.
    assert!(
        store.get("secret-1", "agent-a").is_some(),
        "agent-a must access its own private entry"
    );
}

// ── Test 6: Safety degradation chain ────────────────────────────────────────

#[test]
fn safety_degrades_after_consecutive_timeouts() {
    use monocoil_safety::{DegradationLevel, SafetyMonitor};

    let mut monitor = SafetyMonitor::new(Duration::from_millis(200));
    assert_eq!(
        monitor.current_level(),
        DegradationLevel::FullAI,
        "monitor must start at FullAI"
    );

    // Threshold is 3 — two timeouts must not degrade.
    monitor.record_timeout();
    monitor.record_timeout();
    assert_eq!(
        monitor.current_level(),
        DegradationLevel::FullAI,
        "two timeouts must not degrade (threshold is 3)"
    );

    // Third consecutive timeout must trigger degradation.
    monitor.record_timeout();
    assert_eq!(
        monitor.current_level(),
        DegradationLevel::CachedAI,
        "three consecutive timeouts must degrade to CachedAI"
    );
}

// ── Test 7: WCRT tracking ────────────────────────────────────────────────────

#[test]
fn wcrt_tracks_worst_case() {
    use monocoil_safety::WcrtTracker;

    let mut wcrt = WcrtTracker::new(Duration::from_millis(200));

    wcrt.record(Duration::from_millis(50));
    wcrt.record(Duration::from_millis(150));
    wcrt.record(Duration::from_millis(100));

    assert_eq!(
        wcrt.worst_case(),
        Duration::from_millis(150),
        "worst case must be the largest recorded duration"
    );
    assert!(wcrt.is_within_budget(), "150ms must be within 200ms budget");
}

#[test]
fn wcrt_detects_budget_breach() {
    use monocoil_safety::WcrtTracker;

    let mut wcrt = WcrtTracker::new(Duration::from_millis(200));
    wcrt.record(Duration::from_millis(201));
    assert!(
        !wcrt.is_within_budget(),
        "201ms must exceed 200ms budget"
    );
}

// ── Test 8: Edge model lifecycle ─────────────────────────────────────────────

#[test]
fn edge_model_load_unload_swap() {
    use monocoil_edge::{EdgeModelManager, LocalModelConfig, ModelBackend, ModelStatus, Quantization};

    let config = LocalModelConfig {
        model_path: "/models/llama3-8b.gguf".to_string(),
        backend: ModelBackend::LlamaCpp,
        quantization: Some(Quantization::Q4),
        max_context_tokens: 4096,
        max_output_tokens: 512,
    };

    let mut mgr = EdgeModelManager::new(config);
    assert_eq!(mgr.status(), &ModelStatus::NotLoaded, "manager must start NotLoaded");

    mgr.load().expect("load must succeed");
    assert_eq!(mgr.status(), &ModelStatus::Ready, "manager must be Ready after load");

    mgr.unload();
    assert_eq!(mgr.status(), &ModelStatus::NotLoaded, "manager must be NotLoaded after unload");

    // Hot-swap: replace model config without kernel restart.
    mgr.load().expect("reload must succeed");
    let new_config = LocalModelConfig {
        model_path: "/models/phi3-mini.gguf".to_string(),
        backend: ModelBackend::LlamaCpp,
        quantization: Some(Quantization::Q8),
        max_context_tokens: 8192,
        max_output_tokens: 1024,
    };
    mgr.swap(new_config).expect("swap must succeed");
    assert_eq!(mgr.status(), &ModelStatus::Ready, "manager must be Ready after swap");
    assert_eq!(
        mgr.config().model_path, "/models/phi3-mini.gguf",
        "config must reflect swapped model"
    );
}

// ── Test 9: KV cache warm/cold cycle ────────────────────────────────────────

#[test]
fn kv_cache_warm_cold_cycle() {
    use monocoil_edge::PersistentKVCache;

    let mut cache = PersistentKVCache::new();
    assert!(!cache.is_warm(), "new cache must be cold");
    assert_eq!(cache.cached_tokens(), 0);

    cache.warm_up(500);
    assert!(cache.is_warm(), "cache must be warm after warm_up");
    assert_eq!(cache.cached_tokens(), 500);

    cache.invalidate();
    assert!(!cache.is_warm(), "cache must be cold after invalidate");
    assert_eq!(cache.cached_tokens(), 0);
}

// ── Test 10: Cost limit rule blocks over-budget actions ──────────────────────

#[test]
fn cost_limit_rule_blocks_expensive_action() {
    use monocoil_verifier::{
        Action, VerificationContext, VerificationEngine, Verdict,
    };
    use monocoil_verifier::builtin::CostLimitRule;

    let mut engine = VerificationEngine::new();
    engine.add_rule(Box::new(CostLimitRule::new(0.05)));

    let expensive_action = Action {
        tool_name: "call_llm".to_string(),
        arguments: serde_json::json!({}),
        estimated_cost: 0.10,
    };
    let ctx = VerificationContext {
        agent_id: "agent-x".to_string(),
        budget_remaining: 1.0,
    };

    let verdict = engine.verify(&expensive_action, &ctx);
    assert!(
        matches!(verdict, Verdict::Deny(_)),
        "engine must deny action costing $0.10 against $0.05 per-action limit"
    );
}

// ── Test 11: Safety auto-recovers after fast responses ───────────────────────

#[test]
fn safety_recovers_after_fast_responses() {
    use monocoil_safety::{DegradationLevel, SafetyMonitor};

    let mut monitor = SafetyMonitor::new(Duration::from_millis(200));

    // Degrade to CachedAI via 3 consecutive timeouts.
    monitor.record_timeout();
    monitor.record_timeout();
    monitor.record_timeout();
    assert_eq!(monitor.current_level(), DegradationLevel::CachedAI);

    // A fast response (< budget/2 = 100ms) should trigger auto-recovery.
    monitor.record_success(Duration::from_millis(50));
    assert_eq!(
        monitor.current_level(),
        DegradationLevel::FullAI,
        "fast response must trigger recovery to FullAI"
    );
}

// ── Test 12: Router posterior is independent across task types ───────────────

#[test]
fn router_task_type_isolation() {
    use monocoil_router::ProbabilisticRouter;

    let mut router = ProbabilisticRouter::new();

    // Record failures for "coding" — this must not affect "reasoning".
    for _ in 0..20 {
        router.record_outcome("gpt-4", "coding", false);
    }

    let coding_mean = router.posterior_mean("gpt-4", "coding");
    let reasoning_mean = router.posterior_mean("gpt-4", "reasoning");

    assert!(
        coding_mean < 0.5,
        "gpt-4 coding mean must be below 0.5 after 20 failures"
    );
    assert!(
        (reasoning_mean - 0.5).abs() < 1e-10,
        "gpt-4 reasoning mean must remain at 0.5 (untouched)"
    );
}
