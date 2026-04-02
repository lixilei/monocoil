# Monocoil Benchmark Suite

## Overview

Three benchmark categories measuring the v0.1 kernel's performance characteristics:

| Benchmark | What it measures | How to run |
|-----------|-----------------|------------|
| Throughput | Tasks/second under varying concurrency | `cargo test -p monocoil --test benchmarks -- bench_throughput --ignored --nocapture` |
| Latency | P50/P95/P99 event-to-completion times | `cargo test -p monocoil --test benchmarks -- bench_latency --ignored --nocapture` |
| Cost routing | $/task across routing strategies | `cargo test -p monocoil --test benchmarks -- bench_cost_routing --ignored --nocapture` |

Run all benchmarks at once:

```bash
cargo test -p monocoil --test benchmarks -- --ignored --nocapture
```

## Benchmark Modes

### Mock mode (default, no API key needed)

Uses `MockRuntime` — deterministic, zero-cost, measures pure kernel overhead (scheduling, dispatch, concurrency). Good for CI and comparing scheduler changes.

### Live mode (requires `.env` with `WITHIN7_API_KEY`)

Enabled by setting `MONOCOIL_BENCH_LIVE=1`. Sends real API calls; measures true end-to-end latency including network and model inference. Use small tasks ("What is 2+2?") to minimize cost.

```bash
MONOCOIL_BENCH_LIVE=1 cargo test -p monocoil --test benchmarks -- --ignored --nocapture
```

## What Each Benchmark Measures

### Throughput (`bench_throughput`)

- Submits N tasks concurrently (N = 1, 3, 5, 10)
- Measures wall-clock time from first submit to last completion
- Reports: tasks/second, average latency per configuration
- Mock: uses 1-step MockRuntime, isolates scheduler + dispatch overhead
- Live: uses `example-agent` with "What is 2+2?" prompt

### Latency (`bench_latency`)

- Submits 50 tasks sequentially, records per-task start-to-completion time
- Calculates P50, P95, P99 percentiles
- Mock: uses 2-step MockRuntime (one tool call + completion)
- Live: uses `example-agent` with "Reply with just the number 4."

### Cost routing (`bench_cost_routing`)

- Simulates 100 tasks through three routing strategies:
  1. **Always cheapest**: always picks lowest cost provider
  2. **Always best**: always picks highest capability provider
  3. **Monocoil cost-optimal**: current `ComputePool.acquire()` selection logic
- Reports $/task and total cost comparison
- Uses real provider pricing from `providers/` directory
- Live mode makes actual API calls for 10 tasks (1/10th scale) and extrapolates

## Reproducibility

Each benchmark run prints:
- Hardware summary (CPU count, OS)
- Rust version
- Git commit hash
- Provider list and pricing
- Full raw data before percentile calculations

Results are saved to `benchmarks/results/` with timestamps. Follow the format in `results/2026-04-01-v0.1-baseline.md` for paper-ready tables.

## Academic Standards

Benchmark standards:
- Run each benchmark 3 times and report mean ± std
- Include raw data in results file
- Note any outliers and their cause
- Tag the git commit used for baseline with `bench-v0.1`
