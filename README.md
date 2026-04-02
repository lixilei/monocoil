# Monocoil

**An OS-Kernel-Inspired Microkernel for Probabilistic Intelligence Orchestration**

Monocoil is an open-source operating system kernel for AI agents. It manages heterogeneous AI compute resources (cloud LLMs, edge models, specialized chips), schedules multi-task agent workloads, isolates resources per-agent, and guarantees safety through a dual-system architecture.

## The Problem

AI agents today run in a "bare metal" era — directly on inference APIs with no kernel mediating scheduling, resource isolation, safety enforcement, or cost management. This is analogous to running programs directly on hardware without an operating system.

## The Solution: Dual-System Architecture

Monocoil applies OS kernel principles to AI agent orchestration:

- **System 1 (Probabilistic):** Thompson sampling router selects optimal model/provider pairs; confidence verifier evaluates result quality
- **System 2 (Deterministic):** Rule engine verifies every LLM-proposed action before execution — no agent action reaches the external world without deterministic verification

```
Event → ThreeTierBus (Hot > Warm > Cold)
     → Scheduler (Priority + Aging)
     → ProbabilisticRouter (Thompson Sampling)
     → AgentRuntime.step() (LLM Inference)
     → VerificationEngine (Deterministic Safety)
     → Tool Execution
     → SafetyMonitor (WCRT + Degradation)
     → MemoryStore + Journal (Audit Trail)
```

## Key Features

| Feature | Description |
|---------|------------|
| **Heterogeneous Compute Pool** | Route tasks to optimal models (big.LITTLE for LLMs) |
| **Tool-Call Cooperative Scheduling** | LLM tool invocations as natural preemption points |
| **Per-Agent Resource Isolation** | Budget enforcement: tokens, cost, steps, wall-time |
| **Filesystem-as-Architecture** | `ls providers/` = API discovery, `mkdir agents/new/` = register agent |
| **Three-Tier Event Bus** | Hot (< 1ms) / Warm (< 10ms) / Cold (< 1s) priority channels |
| **Safety-Critical Scheduling** | WCRT tracking, 4-level degradation chain, emergency kernel |
| **Hierarchical Memory** | Shared/private/encrypted memory with access control |

## Quick Start

```bash
# Clone
git clone https://github.com/lixilei/monocoil.git
cd monocoil

# Build
cargo build

# Run tests (243 tests)
cargo test --workspace

# Configure your API key
echo "MONOCOIL_API_KEY=your-api-key" > .env

# Run
cargo run
```

## Architecture

13-crate Rust workspace with microkernel design:

```
monocoil (bin) → kernel → { common, queue, runtime, observe, tools,
                             bus, memory-store, router, verifier, edge, safety }
```

| Crate | Responsibility |
|-------|---------------|
| `common` | Shared types (Modality, Tier, CostModel, ComputeUnit) |
| `queue` | Unified event pipeline (KernelEvent, Priority) |
| `bus` | Three-tier event bus (Hot/Warm/Cold) |
| `router` | Probabilistic model routing (Thompson sampling) |
| `verifier` | Deterministic action verification |
| `runtime` | Agent lifecycle (AgentVM, ContextManager, Journal) |
| `memory-store` | Hierarchical memory with access control |
| `edge` | Edge/local model integration |
| `safety` | Emergency kernel, WCRT, degradation chain |
| `observe` | Metrics and cost accounting |
| `tools` | Tool registry and execution |
| `kernel` | Scheduler, compute pool, main loop |
| `monocoil` | CLI entry point |

## Adding a Provider

Create a directory with a `provider.toml`:

```bash
mkdir -p providers/text/my-model
```

```toml
# providers/text/my-model/provider.toml
[provider]
name = "my-model"
modality = "text"
tier = "medium"
concurrency = 10

[api]
base_url = "https://api.example.com/v1"
key_env = "MY_API_KEY"
format = "openai"    # or "anthropic"
model_id = "my-model-id"

[limits]
max_context_tokens = 128000
max_input_tokens = 128000
max_output_tokens = 8192
capabilities = ["streaming", "tool_use"]

[cost]
input_per_mtok = 1.0
output_per_mtok = 3.0
per_request = 0.0
```

No code changes needed. The kernel discovers providers from the filesystem at startup.

## Paper

> **Monocoil: A Dual-System Microkernel Architecture for Probabilistic Intelligence Orchestration**
> Lib Li, 2026. [arXiv preprint]

See `papers/position-paper/` for the full paper.

## License

Licensed under either of:

- MIT license ([LICENSE-MIT](LICENSE-MIT) or http://opensource.org/licenses/MIT)
- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)

at your option.

## Contributing

Contributions welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) before submitting PRs.
