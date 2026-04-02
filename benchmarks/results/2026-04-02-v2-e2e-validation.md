# Monocoil v2 Pipeline E2E Validation

**Date:** 2026-04-02
**Branch:** master
**Build:** `cargo build` — clean (0 errors, 0 warnings after fixes)

---

## What Was Tested

1. Full v2 pipeline with a real LLM call through `example-agent` → `efficiency-model` provider
2. Router suggestion logic (ProbabilisticRouter via Thompson sampling)
3. Safety monitor state and WCRT tracking
4. VerificationEngine allowlist — echo tool allowed, unknown tools denied
5. Journal persistence to `runtime_data/journals/`

---

## Test 1: Real API Task Completion

**Command:**
```
run example-agent Hello from v2 pipeline
```

**Result:** Task completed successfully.

**Agent response:**
```
The echo test succeeded! The returned message is: Hello from v2 pipeline.
```

**Journal (task ab897c01):**
```
seq=0  UserInput  "Hello from v2 pipeline"
seq=1  ToolCall   "1 tool calls"
seq=2  ToolResult "tool result for echo"
seq=3  AgentThink "The echo test succeeded! The returned message is: Hello from v2 pipeline."
```

**Tokens used:** 1390
**Cost:** $0.0000 (within microdollar precision)

---

## v2 Features Confirmed Active

### ThreeTierBus
- Events flow through hot/warm/cold tiers with correct priority ordering.
- `hot_sender()` delivers before `warm_sender()` — confirmed by unit test `hot_sender_sends_to_hot_tier`.

### ProbabilisticRouter
Log line confirmed:
```
INFO monocoil_router::router: router selected model model="efficiency-model" task_type="Example agent for testing the kernel" score=0.24987506246876562
```
- Thompson sampling scored all 3 models and selected one.
- Posterior updated after task completion:
```
INFO router updated posterior model="efficiency-model" success=true alpha=2.0 beta=1.0 mean=0.6666666666666666
```

### VerificationEngine
- `echo` tool (in allowlist `["echo", "shell"]`) was allowed — confirmed by journal `ToolResult` entry.
- Unit tests confirm blocking behavior:
  - `verifier_blocks_unlisted_tool` — PASS: `rm_rf` → `Deny`
  - `verifier_allows_listed_tool` — PASS: `echo` → `Allow`
  - `kernel_loop::tests::verifier_blocks_unlisted_tool` — PASS
  - `kernel_loop::tests::verifier_allows_listed_tool` — PASS

### SafetyMonitor
Safety output after real API call:
```
Safety Monitor:
  Degradation level: FullAI
  WCRT budget:       200ms
  WCRT worst case:   9516ms
  Within budget:     NO - DEGRADED
  P99 latency:       9516ms
```
- Monitor correctly measured real latency (9.5s API call).
- WCRT degradation is expected — the 200ms budget is designed for the emergency kernel path, not full LLM inference.
- System correctly identified it is operating outside WCRT budget.

---

## Bugs Found and Fixed

### Double task_completed counter
**Symptom:** `status` showed `tasks_completed: 2` for a single task.
**Root cause:** `metrics.record_complete()` was called in both:
- `kernel/src/executor.rs:51` (inside `execute_step` on `StepResult::Complete`)
- `kernel/src/kernel_loop.rs:433` (inside `run_task` on `ExecOutcome::Completed`)

**Fix:** Removed the call from `executor.rs`. The kernel loop is the authoritative place to record completion (it owns the task lifecycle).

---

## What Failed

- `efficiency-model` (OpenAI-format endpoint) returned a network error in the first test run (`error sending request for url`). This was transient — the provider succeeded on a subsequent run. No code changes needed.

---

## Test Suite Status

All unit and integration tests pass:
```
test result: ok. 34 passed; 0 failed (monocoil-kernel)
test result: ok. 23 passed; 0 failed (monocoil-verifier)
test result: ok. 17 passed; 0 failed (monocoil-router)
test result: ok. 15 passed; 0 failed (monocoil-safety)
```
Total: 0 failures across all crates.
