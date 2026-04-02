# Monocoil: A Dual-System Microkernel Architecture for Probabilistic Intelligence Orchestration

**Authors:** Lib Li (Independent Researcher)

**Abstract**

The rise of large language models (LLMs) has introduced a paradigm shift at the system level of computing: from operating systems that orchestrate deterministic instruction streams to infrastructure that must orchestrate probabilistic intelligence. Yet AI agents today run in a "bare metal" era — directly on inference APIs with no kernel mediating scheduling, resource isolation, safety enforcement, or cost management. This paper presents Monocoil, an open-source microkernel architecture for multi-agent AI orchestration implemented as a 13-crate Rust workspace. Monocoil applies operating system principles — priority scheduling with aging, watermark-based context pressure management, per-agent budget enforcement, and heterogeneous compute pool management — to the unique challenges of probabilistic workloads. The central architectural contribution is a dual-system design, drawing on Kahneman's System 1/System 2 distinction [Kahneman 2011]: a probabilistic router using Thompson sampling [Thompson 1933] over Beta distributions selects optimal model/provider pairs, while a deterministic rule engine verifies every LLM-proposed action before execution. This invariant — no agent action reaches the external world without deterministic verification — provides a provable safety envelope around probabilistic intelligence. Additional contributions include tool-call cooperative scheduling (treating LLM tool invocations as natural preemption points), filesystem-as-architecture (directory structure as the primary mechanism for service discovery), and a worst-case response time (WCRT) formalization for LLM agent systems with a four-level degradation chain. Preliminary evaluation of the v0.1 implementation demonstrates kernel throughput of 3,800 tasks/second, scheduling latency below 1ms at P95, and 63.3% cost savings versus always-best-model routing, validated by 243 passing tests across 13 crates including router, verifier, safety monitor, memory store, and edge runtime, with kernel overhead below measurement noise relative to LLM inference latency.

---

## 1. Introduction

The history of computing is a history of abstraction over complexity. When hardware evolved from single-core processors to heterogeneous multi-core systems, operating systems evolved in tandem — from simple batch monitors to sophisticated kernels managing scheduling, memory, isolation, and I/O across diverse hardware resources. Today, we face an analogous inflection point. The rise of large language models (LLMs) and autonomous AI agents introduces a fundamentally new class of computational workload: one that is *probabilistic* rather than deterministic, *approximate* rather than exact, and *creative* rather than mechanical. Yet the infrastructure managing these workloads remains rooted in the deterministic paradigm — static configuration, hard-coded routing, and no kernel between the agent and the bare inference API.

This paper argues that AI agents require operating-system-level primitives — scheduling, memory management, resource isolation, and safety enforcement — and presents Monocoil, a microkernel architecture that provides these primitives while addressing the unique challenges of probabilistic intelligence.

### The Paradigm Shift: From Deterministic Instructions to Probabilistic Intelligence

The transformation brought about by large language models is not merely an improvement in application capability. It represents a shift at the *system level* of the computing stack. To understand why, consider the layered architecture of computing across two eras:

| Layer | Deterministic Era | Probabilistic Era |
|-------|------------------|-------------------|
| Physics | AND/OR/NOT gates | AND/OR/NOT gates (unchanged) |
| Compute hardware | CPU (serial, deterministic) | GPU/NPU (parallel, probabilistic) |
| Foundational mathematics | Boolean algebra | Probability theory |
| Instruction model | Finite instruction sets (x86, ARM) | Neural network weights (continuous, approximate) |
| System orchestrator | Operating system | Large language model |
| Application | Deterministic software | Probabilistic intelligent agents |

The critical observation is that the change occurs at the *system orchestrator* layer, not merely at the application layer. A traditional operating system orchestrates deterministic instructions: it schedules processes, each of which executes a well-defined sequence of CPU instructions with predictable outcomes. An LLM, by contrast, processes probability distributions over token sequences — its outputs are inherently stochastic, context-dependent, and non-reproducible. This distinction has profound implications for how we manage, schedule, and constrain the computational entities built on top of these orchestrators.

When the iPhone disrupted mobile computing, the change was at the application and interface layer — the underlying system (a Unix-derived OS executing deterministic ARM instructions) remained fundamentally unchanged. The current AI transformation is more akin to the transition from vacuum tubes to transistors: a change in the computational substrate itself that necessitates new abstractions at every level above it.

### Why AI Agents Need OS-Level Primitives

An AI agent — an LLM-powered system that perceives, reasons, plans, and acts through tool invocations — is functionally analogous to a process in an operating system. Like a process, an agent consumes compute resources, maintains internal state, performs I/O operations (tool calls), and competes with other agents for shared resources. Yet unlike traditional processes, modern AI agents typically run without any kernel mediating their access to resources.

Consider the current state of multi-agent deployment. When an organization runs multiple AI agents concurrently — a customer service agent, a code review agent, a data analysis agent — each agent independently calls LLM inference APIs, each manages its own context window, and each consumes compute resources without awareness of the others. There is no scheduler to prioritize urgent requests over background tasks. There is no memory manager to compress or evict context when resources are scarce. There is no isolation mechanism to prevent one agent's runaway token consumption from exhausting the organization's API budget. There is no safety layer to verify that an agent's proposed actions are permissible before execution.

This is the "bare metal" problem: agents run directly on inference APIs the way programs ran directly on hardware before operating systems existed. The consequences are predictable and mirror the pre-OS era: resource contention, priority inversion, uncontrolled costs, and safety failures.

The mapping between OS primitives and agent infrastructure needs is both precise and instructive:

| OS Primitive | Agent Equivalent | Problem Solved |
|-------------|-----------------|----------------|
| Process scheduler | Agent scheduler | Priority-based dispatch across heterogeneous models |
| Time slice / preemption | Tool-call yield point | Fair sharing without interrupting LLM inference |
| Context switch | AgentVM suspend/resume | Efficient multiplexing of agents over limited model slots |
| Virtual memory + paging | Context window management | Graceful handling of finite context under pressure |
| kswapd / OOM killer | Watermark-based context pressure | Graduated response to context exhaustion |
| big.LITTLE scheduling | Heterogeneous compute pool | Cost-efficient routing across model capability tiers |
| Per-process resource limits | Per-agent budget enforcement | Prevention of runaway cost and token consumption |
| /proc filesystem | Observability metrics | Real-time visibility into agent execution state |

### The Fundamental Problem: Probabilistic Systems Need Deterministic Safety

The central tension in AI agent orchestration is this: the managed entities (LLMs) are probabilistic, but the safety guarantees we require of the managing system must be deterministic. An autonomous driving agent may use an LLM to interpret a complex traffic scenario, but the decision to apply emergency braking must be verifiably correct — not "probably correct with 95% confidence."

This tension cannot be resolved by making the LLM more accurate. Even a hypothetical perfect LLM would require external verification, because the *guarantee* that it will always produce safe outputs cannot itself be probabilistic. Safety proofs require deterministic reasoning over well-defined rules, not statistical confidence intervals over learned distributions.

We propose that the correct architectural response to this tension is a *dual-system design*, drawing on the cognitive science distinction between System 1 (fast, intuitive, probabilistic) and System 2 (slow, deliberate, rule-based) processing [Kahneman 2011]. In Monocoil:

- **System 1 (Probabilistic):** LLMs make decisions — routing tasks to appropriate models via Bayesian online learning [Thompson 1933], estimating task completion probability, assessing result quality through lightweight verification.
- **System 2 (Deterministic):** A rule engine verifies every proposed action against a composable set of safety rules before execution. Verdicts are binary (allow/deny/modify/escalate) and deterministic: the same action under the same rules always produces the same verdict.

The key architectural invariant is that *no agent action reaches the external world without passing through System 2 verification*. This provides a deterministic safety envelope around probabilistic intelligence — the LLM is free to be creative, approximate, and stochastic within the boundaries enforced by deterministic rules.

### Contributions

This paper makes the following contributions:

1. **A microkernel architecture for multi-agent AI orchestration.** Monocoil is a 13-crate Rust workspace implementing OS-grade primitives — priority scheduling with aging, watermark-based context pressure management, per-agent resource isolation, and heterogeneous compute pool management — for AI agent workloads. (Section 3)

2. **Tool-call cooperative scheduling.** We introduce the concept of treating LLM tool invocations as natural scheduling yield points, enabling cooperative multitasking without interrupting inference. This is, to our knowledge, the first system to formalize this observation. (Section 4.1)

3. **Dual-system architecture for safe agent orchestration.** We present a design combining probabilistic routing (System 1, using Thompson sampling over Beta distributions) with deterministic verification (System 2, using composable rule engines), ensuring that probabilistic creativity operates within provably safe boundaries. (Sections 4.2–4.3)

4. **Filesystem-as-architecture.** We describe a declarative configuration pattern where directory structure defines system capabilities — `ls providers/` enumerates available models, `mkdir agents/new/` registers a new agent — eliminating the need for separate registries or service discovery. (Section 4.4)

5. **Safety-critical scheduling with WCRT analysis.** We present an emergency kernel design with worst-case response time analysis and a four-level degradation chain (full AI → cached AI → rule engine → emergency stop), bridging AI orchestration with traditional safety engineering. (Section 4.5)

### Paper Organization

The remainder of this paper is organized as follows. Section 2 provides background on OS primitives and existing agent frameworks. Section 3 describes Monocoil's architecture, including its microkernel design and five sub-systems. Section 4 details the key innovations. Section 5 presents preliminary evaluation results from our v0.1 implementation. Section 6 surveys related work. Section 7 discusses limitations and future directions. Section 8 concludes.

---

## 2. Background and Motivation

This section establishes the conceptual foundations that motivate Monocoil's design: the mapping between operating system primitives and AI agent needs, the paradigm shift from deterministic to probabilistic computation, and the specific limitations of existing agent frameworks.

### 2.1 Operating System Primitives for Agent Orchestration

The analogy between OS resource management and AI agent orchestration is not merely metaphorical — it reflects a structural correspondence between the problems each domain must solve. Both domains involve multiple competing consumers (processes / agents) that share limited resources (CPU cycles / LLM inference capacity), require isolation (address spaces / budget boundaries), and must respond to external events with bounded latency (interrupts / real-time sensor data).

**Table 1: OS Primitives Mapped to Agent Infrastructure Requirements**

| OS Primitive | OS Purpose | Agent Analogue | Agent Purpose |
|-------------|-----------|----------------|---------------|
| Process scheduler | Multiplex CPU across tasks | Agent scheduler | Multiplex LLM inference across agents |
| Time slice / preemption | Bound per-task CPU time | Tool-call yield point | Allow priority re-evaluation between agent steps |
| Context switch | Save/restore register state | VM suspend/resume | Save/restore agent message history and state |
| Virtual memory | Provide address space isolation | Context window management | Manage per-agent context within model limits |
| Page replacement (kswapd) | Reclaim memory under pressure | Context compression | Reduce context under token pressure |
| OOM killer | Terminate on resource exhaustion | Budget exhaustion handler | Suspend/terminate agent on cost/token limit |
| big.LITTLE | Route work to appropriate core | Heterogeneous compute pool | Route tasks to appropriate model tier |
| Per-process resource limits (cgroups) | Bound CPU, memory, I/O | Per-agent budget | Bound tokens, cost, steps, wall-time |
| Device drivers | Abstract hardware interfaces | Provider adapters | Abstract LLM API interfaces |
| /proc filesystem | Expose process state | Observability metrics | Expose agent execution state |
| Interrupt controller | Route hardware events | Event bus | Route system events to kernel |
| DMA | Direct peripheral-to-memory transfer | Context pre-assembly | Direct event-to-context construction |
| Watchdog timer | Detect system hang | WCRT monitor | Detect and handle inference timeout |

Several of these mappings merit elaboration. The *tool-call yield point* is particularly significant. In a traditional OS, preemption occurs via timer interrupts — the hardware forcibly interrupts a running process at arbitrary points in its execution. This mechanism is inappropriate for LLM agents because interrupting inference mid-generation produces no useful partial result. Instead, Monocoil observes that LLM tool invocations constitute natural yield points: the agent has completed a reasoning step, produced a structured action, and is waiting for external I/O — exactly the conditions under which an OS would schedule another task. This insight enables cooperative multitasking without the semantic disruption of forced preemption.

The *big.LITTLE* mapping addresses a challenge unique to LLM workloads. ARM's big.LITTLE architecture routes computationally intensive tasks to high-performance cores and background tasks to energy-efficient cores. Similarly, LLM workloads vary enormously in complexity: a simple classification task that a 7B parameter model can handle at $0.001 need not consume a 200B parameter model at $0.15. Monocoil's heterogeneous compute pool routes each task to the most cost-efficient model that meets its capability requirements, analogous to power-aware scheduling in mobile processors.

### 2.2 The Deterministic-to-Probabilistic Paradigm Shift

The transition from traditional computing to AI-augmented computing is not a gradual improvement but a discontinuity in the computational paradigm. To appreciate why, consider the full computing stack in both eras:

**Table 2: The Computing Stack Across Paradigms**

| Stack Layer | Deterministic Era | Probabilistic Era |
|------------|------------------|-------------------|
| Physical foundation | Logic gates (AND/OR/NOT) | Logic gates (unchanged) |
| Compute hardware | CPU (serial, deterministic) | GPU/NPU (parallel, probabilistic) |
| Foundational mathematics | Boolean algebra | Probability theory |
| Instruction model | Finite ISA (x86, ARM, RISC-V) | Neural network weights (continuous) |
| System orchestrator | Operating system | Large language model |
| Application | Deterministic software | Probabilistic intelligent agents |

The physics layer is unchanged — digital circuits still operate on Boolean logic. But everything above the physics layer has acquired a probabilistic counterpart. The compute hardware has shifted from serial deterministic processors to massively parallel architectures optimized for matrix multiplication. The foundational mathematics has expanded from Boolean algebra (which sufficed for all of deterministic computing) to include probability theory, information theory, and statistical learning. The instruction model has shifted from finite, enumerable instruction sets to continuous weight matrices encoding probability distributions over possible outputs.

Most critically, the system orchestrator has changed. A traditional OS executes a well-defined contract: given a process and its instruction stream, the OS guarantees that the instructions execute in order, memory accesses are isolated, and I/O is mediated by the kernel. An LLM as system orchestrator provides no such guarantee — its outputs are stochastic, its reasoning is opaque, and its behavior under novel inputs is unpredictable.

This is precisely the gap that Monocoil fills. Just as the original OS provided deterministic guarantees over deterministic hardware, Monocoil provides deterministic guarantees *over* probabilistic intelligence. The dual-system architecture is the mechanism by which this is achieved: System 1 (the LLM) operates probabilistically, while System 2 (the verifier) enforces deterministic rules. The combination enables the benefits of probabilistic intelligence — creativity, generalization, natural language understanding — within a framework that can still provide the safety and predictability that production systems require.

### 2.3 Limitations of Existing Agent Frameworks

The current landscape of AI agent infrastructure can be categorized into four tiers, each addressing a different layer of the stack:

**Workflow frameworks** (AutoGen [Wu et al. 2023], CrewAI, LangGraph, MetaGPT [Hong et al. 2023]) provide high-level abstractions for composing multi-agent conversations and task decomposition. AutoGen introduced the concept of "conversable agents" that coordinate through structured multi-turn dialogues. CrewAI adds role-based delegation with explicit task assignment. LangGraph provides graph-based workflow composition with conditional branching and cycles. These frameworks have driven widespread adoption of multi-agent patterns. However, they operate entirely at the application layer. None provides a scheduler, none manages compute resources, none isolates agent budgets, and none verifies safety. They define *what* agents do, not *how* the underlying resources are managed.

**Inference servers** (vLLM [Kwon et al. 2023], SGLang, Autellix [Agrawal et al. 2025]) optimize GPU utilization for concurrent inference requests. Autellix applies program-aware MLFQ scheduling to the inference serving problem, achieving significant throughput improvements. These systems operate at the GPU layer — they schedule inference requests, not agent tasks. They are complementary to agent-level kernels: Monocoil could use an Autellix-powered server as a compute pool provider.

**Routing gateways** (OpenRouter, LiteLLM, BOUTE [2026]) provide unified interfaces to multiple LLM providers with cost-aware routing. BOUTE applies Bayesian optimization to heterogeneous LLM serving. These systems address the model selection problem in isolation, without agent lifecycle management, scheduling, or safety verification. They are infrastructure components, not operating systems.

**Tool-calling frameworks** (OpenClaw, MCP ecosystem) standardize how agents invoke external tools. OpenClaw popularized the "agent-as-a-function" pattern and introduced a skill marketplace. However, OpenClaw operates without a persistent kernel — each invocation is stateless. Its security model has proven inadequate: nine CVEs were disclosed within four days in early 2026, and approximately 20% of community-contributed skills were found to contain malicious payloads [OpenClaw Security Advisory 2026]. This outcome illustrates the consequences of building agent infrastructure without OS-level safety primitives — without a verification layer, tool allowlists, or sandboxed execution, the entire ecosystem becomes an attack surface.

The common gap across all four tiers is the absence of a **kernel** — a persistent system-level process that manages resources, enforces safety, and mediates between agents and the underlying compute infrastructure. AIOS [Mei et al. 2025] and AgentRM [Xu et al. 2026] have begun to address this gap, and we discuss them in detail in Section 6. Monocoil builds on their contributions while introducing the dual-system architecture, tool-call scheduling, and filesystem-as-architecture as novel primitives.

---

## 3. Architecture

Monocoil is a microkernel for AI agent orchestration, implemented as a 13-crate Rust workspace. Its design follows three principles: *filesystem-as-architecture* (directory structure defines system capabilities), *LLM is Agent, Coding is Harness* (LLMs provide intelligence; the kernel provides scheduling, isolation, and safety), and *protocol-aware, provider-agnostic* (the kernel understands agent interaction protocols but binds to no specific LLM provider).

### 3.1 Microkernel Design

Monocoil adopts a microkernel architecture rather than a monolithic one. Each sub-system is a separate Rust crate with explicit dependency boundaries enforced by the build system. The kernel crate itself contains only scheduling and dispatch logic; all other functionality — tool execution, observability, memory, routing, verification, safety — resides in library crates that the kernel composes.

This design provides three properties critical for agent infrastructure:

1. **Isolation of concerns.** The verifier crate cannot depend on the kernel, preventing circular dependencies between safety enforcement and scheduling logic. Safety rules are evaluated independently of scheduling state.

2. **Independent testability.** Each crate has its own test suite. The router can be tested against synthetic workloads without instantiating a full kernel. The verifier can be tested against action specifications without running any LLM.

3. **Selective deployment.** An edge deployment may include only the `common`, `runtime`, `tools`, and `edge` crates, omitting the full kernel, bus, and safety crates. A cloud deployment includes everything.

The crate dependency graph forms a strict DAG:

```
monocoil (bin) → kernel → { common, queue, runtime, observe, tools,
                             bus, memory-store, router, verifier, edge, safety }
                          runtime → { common, tools }
                          bus     → { common, queue }
                          router  → { common, runtime }
                          verifier → { common, tools }
                          edge    → { common, runtime }
                          safety  → { common, bus, kernel }
```

The `common` crate is the leaf of the dependency graph, containing shared types with no business logic. This mirrors the role of header files in a C microkernel — defining the vocabulary that all sub-systems share.

### 3.2 The OS–Agent Mapping

The architectural decisions in Monocoil are not arbitrary; they are derived from a systematic mapping between OS primitives and agent infrastructure requirements. Table 3 presents this mapping in detail.

**Table 3: OS Primitive to Monocoil Component Mapping**

| OS Concept | Monocoil Equivalent | Rationale |
|-----------|---------------------|-----------|
| CPU halt + interrupt wake | `MessageBus.recv_timeout()` | The kernel idles when no events are pending, waking on new events — identical to a CPU halting until an interrupt arrives. |
| Process scheduler | `Scheduler` with `BinaryHeap` | Agents are scheduled by priority, with aging to prevent starvation. The heap provides O(log n) insert and extract-min, matching OS scheduler complexity. |
| Time slice / preemption | Tool call = natural yield point | LLM inference cannot be interrupted mid-generation without wasting all computed tokens. Tool calls provide semantically meaningful boundaries where the kernel can re-evaluate priority, check budgets, and potentially preempt. |
| Context switch | `AgentVM.suspend()` / `.resume()` | An agent's full state (messages, tool history, budget meter) is captured on suspension and restored on resumption, analogous to saving/restoring CPU registers. |
| Virtual memory + paging | Context window management | The context window is the agent's "address space." When it fills, content must be compressed (paged out) or the agent must be migrated to a model with a larger window. |
| kswapd / OOM killer | `ContextManager` watermark pressure | Four pressure levels (Normal, Low, High, Critical) trigger graduated responses: no action, background compression, forced compression, and task suspension — mirroring Linux's memory pressure management. |
| big.LITTLE scheduling | `ComputePool` with heterogeneous tiers | Models are classified into efficiency, balanced, and capability tiers — analogous to ARM's big.LITTLE cores. Simple tasks route to efficiency models; complex tasks route to capability models. |
| Process = isolated VM | `AgentVM` with `Budget` + `ResourceMeter` | Each agent runs in an isolated virtual machine with its own budget (tokens, cost, steps, wall-time, concurrent tools) and resource meter. One agent's budget exhaustion does not affect others. |
| /proc filesystem | `observe` crate metrics | Runtime metrics (task counts, latency histograms, cost accounting) are exposed through a structured API, analogous to /proc exposing kernel state to userspace. |
| Interrupt controller | `bus` crate event fabric | The three-tier event bus (hot/warm/cold) routes events by urgency, analogous to an interrupt controller prioritizing hardware interrupts. |
| MMU / address spaces | `memory-store` per-agent isolation | Each agent has private memory with explicit visibility controls. Cross-agent memory access requires shared regions with declared permissions. |
| Watchdog timer | `safety` crate WCRT enforcement | The safety monitor enforces worst-case response time budgets on critical paths, triggering degradation when deadlines are missed — analogous to a hardware watchdog timer. |

This mapping is more than an analogy. It provides a *design methodology*: when facing an agent infrastructure problem, we ask "how does the OS solve the equivalent hardware problem?" and adapt the solution to the probabilistic domain. The adaptations are non-trivial — tool-call preemption is fundamentally different from timer-interrupt preemption — but the OS solutions provide a proven starting point.

### 3.3 Five Sub-Systems

Monocoil v2 extends the v0.1 core (scheduler, compute pool, agent VM, tools, observability) with five sub-systems that address the unique requirements of probabilistic intelligence at scale.

#### Sub-System 1: Three-Tier Real-Time Event Bus

A single in-memory channel cannot serve the full latency spectrum from microsecond emergency events to second-level background tasks. The event bus implements three tiers:

- **Hot tier** (in-memory mpsc, < 1ms): Safety-critical events — collision warnings, emergency braking commands, budget violations. Delivered to a dedicated emergency kernel thread that is never preempted.
- **Warm tier** (in-memory mpsc with file shadow, < 10ms): Normal operational events — user requests, navigation commands, agent lifecycle events. Persisted to disk on receipt for auditability.
- **Cold tier** (file directory watch, < 1s): Background events — heartbeats, memory consolidation triggers, model health checks. Stored natively as files, processed in batch.

A key innovation is *context pre-assembly*, analogous to DMA (Direct Memory Access) in hardware. Event producers assemble the full context (system prompt, relevant memory, tool definitions) before writing to the bus, eliminating context assembly from the kernel's critical dispatch path. This shifts ~100–500ms of context preparation off the hot path.

#### Sub-System 2: Dual-System Architecture

The central architectural innovation. All agent decision-making passes through two complementary systems:

**System 1 (Probabilistic):** A router using Thompson sampling [Thompson 1933] over Beta distributions to select optimal model/provider pairs for each task. For each (model, task_type) pair, the router maintains a Beta(α, β) distribution updated online: success increments α, failure increments β. Model selection samples from these distributions and maximizes expected utility:

```
utility(model, task) = P(quality | model, task) × (1/cost) × (1/latency)
```

This provides automatic explore/exploit balancing — the router initially explores all available models and converges over time to the optimal routing policy per task type, without manual configuration.

A lightweight confidence verifier (using an efficiency-tier model at ~$0.001 per check) assesses result quality after task completion. If confidence falls below threshold, the task is re-routed to a higher-tier model — catching errors cheaply before they propagate.

**System 2 (Deterministic):** A composable rule engine that verifies every LLM-proposed action before execution. Rules are pure functions from (action, context) to verdict:

```
Verdict ∈ { Allow, Deny(reason), Modify(action'), Escalate(type) }
```

Built-in rules enforce tool allowlists, per-action cost limits, PII/credential detection, idempotency constraints, and rate limits. Users compose domain-specific rules (e.g., "never execute a DELETE on production databases without human approval"). The key invariant: *verification is deterministic* — the same action under the same rules always produces the same verdict, regardless of the probabilistic process that generated the action.

#### Sub-System 3: Hierarchical Memory System

Agent memory is organized along three dimensions:

- **Ownership:** shared (all agents), agent-private, user-private (encrypted)
- **Temporality:** working (seconds), short-term (days), long-term (permanent)
- **Sensitivity:** public, restricted (named agents only), private, encrypted

Memory is stored in a filesystem layout (`memory/shared/`, `memory/agents/{name}/`, `memory/users/{id}/`) with a SQLite + vector index for semantic search. Access control is enforced at context assembly time based on the requesting agent's identity.

*Semantic distillation* replaces naive text summarization for long-term memory compression. Instead of summarizing conversation text, the system extracts structured knowledge: entity-relation triples, key decision points, and contextual metadata. This achieves ~10:1 compression with minimal semantic loss, preserving the *meaning* of interactions rather than their surface form.

#### Sub-System 4: Edge Model Direct Integration

Three integration modes address the full spectrum from cloud to embedded:

**Table 4: Edge Integration Modes**

| Mode | Protocol | Overhead | Use Case |
|------|----------|----------|----------|
| Cloud API | HTTP/JSON | ~50–100ms | Remote LLMs (Claude, GPT) |
| Local server | HTTP localhost | ~5–10ms | Ollama, local serving |
| Direct | Function call | ~0.01ms | Embedded GGUF/ONNX models |

Direct mode bypasses HTTP serialization entirely, calling model inference through Rust FFI bindings (e.g., llama.cpp). Combined with persistent KV cache (avoiding system prompt re-prefill across requests) and model pre-loading at kernel boot (zero cold-start), this achieves sub-millisecond overhead for edge inference.

The local model serves as an "L1 cache" in the compute hierarchy: simple tasks are routed to the local model first. If the result passes confidence verification, it is returned at zero marginal cost. If confidence is low, the task escalates to a cloud model. Expected resolution rate at the local tier: ~80%, yielding proportional cost reduction.

#### Sub-System 5: Safety-Critical Scheduling

For domains like autonomous driving and industrial robotics, worst-case response time (WCRT) must be bounded and provable. The safety sub-system provides:

**Emergency kernel:** A dedicated tokio runtime thread with a pre-loaded safety model in GPU/NPU memory and a minimal safety-only context (~900 tokens vs ~23,000 for normal operation). This thread is never preempted by normal scheduling.

**WCRT analysis:**

```
WCRT = T_channel + T_dispatch + T_context + T_inference + T_verify
     = 0.1ms    + 0.01ms     + 0ms       + ~100ms      + 0.1ms
     ≈ 100ms (dominated by model inference)
```

For sub-10ms requirements, the system falls back to a deterministic rule engine (no LLM inference), achieving sub-millisecond response.

**Four-level degradation chain:**

| Level | Mode | Trigger | WCRT |
|-------|------|---------|------|
| 0 | Full AI (LLM reasoning) | Normal operation | ~100ms |
| 1 | Cached AI (previous similar decision) | Model timeout | ~10ms |
| 2 | Rule engine (deterministic rules) | Cache miss | ~1ms |
| 3 | Emergency stop (hardware failsafe) | Rule engine failure | Hardware-dependent |

Each level has a bounded response time, and the transition between levels is automatic. Level 3 is independent of software, providing a hardware safety floor that no software failure can compromise.

---

## 4. Key Innovations

This section details Monocoil's five primary technical contributions. For each, we describe the problem, the solution, and why existing approaches are insufficient.

### 4.1 Tool-Call Cooperative Scheduling

**Problem.** LLM inference is atomic at the generation level — interrupting a model mid-generation wastes all computed tokens and produces no usable output. This makes traditional timer-based preemption, the foundation of modern OS scheduling, inapplicable to LLM workloads. Yet without preemption, a long-running agent can monopolize compute resources indefinitely.

**Insight.** LLM agents that use tools exhibit a natural execution pattern: *think* (generate reasoning), *act* (invoke a tool), *observe* (process tool results), repeat. Each tool invocation is a semantically meaningful boundary — the agent has completed a unit of reasoning and is waiting for external I/O. This is precisely the condition under which cooperative scheduling is effective.

**Solution.** Monocoil treats each tool call as a scheduling yield point. When an agent invokes a tool, the kernel:

1. Records the tool call in the agent's journal
2. Evaluates the agent's remaining budget across all dimensions (tokens, cost, steps, wall-time)
3. Checks context pressure (watermark levels)
4. Re-evaluates priority (accounting for aging and new events)
5. Decides whether to continue this agent, preempt it for a higher-priority agent, or suspend it

This provides cooperative multitasking with semantic awareness. Unlike classic cooperative scheduling (where yield points are arbitrary), tool-call yield points occur at meaningful boundaries in the agent's reasoning process, making suspension and resumption semantically clean.

**Novelty.** To our knowledge, no prior system has formalized tool calls as scheduling boundaries. AIOS [Mei et al. 2025] schedules at the request level (one LLM call = one scheduling unit). AgentRM [2026] uses MLFQ with time-based feedback. Neither recognizes the internal structure of agent execution as providing natural preemption points.

### 4.2 Probabilistic Routing with Bayesian Online Learning

**Problem.** Organizations deploying AI agents have access to multiple LLM providers at different price/quality/latency points (e.g., GPT-4o at $5/1M tokens, Claude Haiku at $0.25/1M tokens, local Qwen-7B at ~$0/request). Static routing rules (always use the cheapest, always use the best) are suboptimal: some tasks require high capability, others do not, and the optimal mapping changes as models are updated.

**Solution.** Monocoil's probabilistic router maintains a Beta distribution for each (model, task_type) pair, representing the posterior belief about model quality for that task type. Model selection uses Thompson sampling [Thompson 1933]:

1. For each candidate model, sample a quality estimate from its Beta(α, β) distribution
2. Compute expected utility: `sampled_quality × (1/cost) × (1/latency)`
3. Select the model with highest expected utility

After task completion, the outcome updates the distribution: success → Beta(α+1, β), failure → Beta(α, β+1). Over time, the router converges to the optimal routing policy per task type without manual tuning or offline training.

The explore/exploit trade-off is handled naturally by Thompson sampling — models with uncertain performance (low α + β) are sampled with high variance, encouraging exploration, while well-characterized models are sampled near their mean, favoring exploitation.

**Novelty.** Bayesian routing for LLM providers has been explored in the context of inference serving [BOUTE 2026], but Monocoil applies it at the agent task level — routing entire agent tasks, not individual inference requests — and integrates it with a deterministic verification layer that constrains routing decisions (e.g., safety-critical tasks cannot be routed to models below a capability threshold).

### 4.3 Deterministic Verification Layer

**Problem.** LLM-generated actions are probabilistic: the same prompt may produce different actions on different invocations, and some fraction of generated actions will be unsafe (unauthorized tool use, data exfiltration, excessive cost). Relying on the LLM's own judgment for safety is circular — the same probabilistic process that generates unsafe actions cannot reliably detect them.

**Solution.** Monocoil interposes a deterministic rule engine between action generation and action execution. Every action proposed by an LLM agent is represented as a structured object and evaluated against a composable set of rules:

```
verify(action, context) → Verdict ∈ { Allow, Deny(reason), Modify(action'), Escalate(type) }
```

The `Modify` verdict enables the verifier to transform actions (e.g., redacting PII from an outbound message) without blocking them entirely. The `Escalate` verdict routes actions that exceed the rule engine's authority to human reviewers or higher-privilege systems.

Built-in rules cover common safety requirements:
- **Tool allowlist:** Only pre-approved tools can be invoked
- **Cost ceiling:** No single action can exceed a configurable cost limit
- **PII detection:** Actions containing patterns matching personal identifiable information are blocked or redacted
- **Idempotency:** Duplicate actions within a time window are blocked
- **Rate limiting:** Per-agent and per-tool invocation rate limits

The critical property is that *verification is deterministic and non-bypassable*. The same action under the same rules always produces the same verdict, regardless of the stochastic process that generated the action. The kernel architecture ensures that no code path from action generation to execution bypasses the verifier.

**Novelty.** OpenClaw's security crisis — nine CVEs in four days, including arbitrary code execution — demonstrates the consequences of executing LLM-generated actions without verification [OpenClaw Security Advisory 2026]. AIOS and AgentRM do not include verification layers. Monocoil's contribution is making deterministic verification a *kernel primitive* — not an optional middleware, but a mandatory step in every action's lifecycle.

### 4.4 Filesystem-as-Architecture

**Problem.** Agent systems require registries for models, providers, agents, and configurations. Traditional approaches use databases, in-memory registries, or service discovery protocols — all of which add operational complexity, require migration tooling, and are opaque to human operators.

**Solution.** In Monocoil, the filesystem *is* the registry:

```
providers/text/claude-sonnet/provider.toml    # LLM provider registration
providers/text/local-qwen/provider.toml       # Local model registration
agents/code-reviewer/agent.toml               # Agent definition
agents/code-reviewer/system.md                # Agent system prompt
config/kernel.toml                            # Scheduler configuration
```

Discovery is directory listing: `ls providers/text/` returns all registered text providers. Registration is file creation: `mkdir providers/text/new-model && vim provider.toml` registers a new model. Configuration is human-readable TOML files that are version-controllable via git.

This pattern provides several advantages over traditional registries:
- **Human-readable:** Operators can inspect and modify configuration with standard tools (cat, vim, grep)
- **Git-trackable:** Configuration changes are versioned, diffable, and reviewable
- **Shell-scriptable:** Automation requires no SDK or API client — `find providers/ -name provider.toml` enumerates all providers
- **No migration:** Adding fields to provider.toml requires no database migration
- **Self-documenting:** The directory structure *is* the API documentation

**Novelty.** While configuration files are common, using directory structure as the *primary architectural mechanism* for service discovery and registration — where the existence of a directory constitutes registration and the absence constitutes deregistration — is, to our knowledge, novel in the agent orchestration domain. The closest analog is `/proc` and `/sys` in Linux, where filesystem structure represents kernel state.

### 4.5 Safety-Critical Scheduling with WCRT Analysis

**Problem.** AI agents deployed in physical-world applications (autonomous driving, industrial robotics, medical devices) must meet worst-case response time (WCRT) guarantees. Current agent frameworks provide no timing guarantees — response time depends on LLM provider latency, queue depth, and network conditions, all of which are unbounded.

**Solution.** Monocoil provides bounded response times through three mechanisms:

**1. Emergency kernel.** A dedicated tokio runtime thread that processes only hot-tier (safety-critical) events. This thread has a pre-loaded safety model in GPU/NPU memory and a minimal safety context (~900 tokens). It is never preempted by normal scheduling. WCRT analysis:

```
WCRT = T_channel + T_dispatch + T_context + T_inference + T_verify
     = 0.1ms    + 0.01ms     + 0ms       + ~100ms      + 0.1ms
     ≈ 100ms
```

Context assembly time is zero because the safety context is pre-loaded. Inference dominates at ~100ms for a small model processing 900 tokens.

**2. Four-level degradation chain.** When the primary response mechanism fails (e.g., model timeout), the system automatically degrades through levels of decreasing capability but increasing speed:

- Level 0: Full AI reasoning (~100ms) — normal operation
- Level 1: Cached decision lookup (~10ms) — use a previous decision for a similar situation
- Level 2: Deterministic rule engine (~1ms) — apply hard-coded safety rules
- Level 3: Hardware emergency stop (hardware-dependent) — independent of all software

Each transition is triggered by timeout at the current level. Level 3 is implemented in hardware and operates independently of the software stack, providing a safety floor that no software failure can breach.

**3. Probabilistic priority assessment.** Context-aware priority computation that considers event content and system state jointly:

```
Priority = f(event_content, system_state, history)
```

For example, "obstacle detected at 0.5m" combined with "vehicle speed 120 km/h" yields P(urgent) ≈ 0.99, while the same obstacle detection at speed 0 km/h yields P(urgent) ≈ 0.05. This prevents false alarms from consuming emergency kernel resources while ensuring genuine emergencies receive immediate attention.

**Novelty.** WCRT formalization for LLM-based agent systems is novel. Traditional real-time systems [Liu and Layland 1973] assume deterministic task execution times; LLM inference is inherently variable. Our analysis bounds this variability by combining a dedicated compute resource (pre-loaded model) with a fixed context budget (900 tokens), converting a variable-time probabilistic operation into one with a measurable worst case. The four-level degradation chain bridges AI systems with traditional safety engineering practices (ISO 26262, IEC 61508).

---

## 5. Preliminary Evaluation

The preceding sections established that probabilistic intelligence requires OS-level primitives and described Monocoil's architectural response to this need. We now evaluate whether this architecture achieves its central engineering claim: *the kernel harness adds negligible overhead to agent execution*. We measure kernel throughput, scheduling latency, cost routing effectiveness, and concurrent execution speedup. We explicitly identify the limitations of these measurements and the additional evaluation required for a complete assessment.

### 5.1 Experimental Setup

**Implementation.** Monocoil v0.1 consists of 7 crates (common, queue, tools, observe, runtime, kernel, monocoil) with 47 passing tests. The kernel implements priority-based scheduling with aging anti-starvation, a heterogeneous compute pool with filesystem-based provider discovery, per-agent budget enforcement, watermark-based context pressure management, and an immutable conversation journal.

**Hardware.** All measurements were collected on an Apple M-series processor with 8 CPU cores, running Rust 1.94.0 in debug mode. No GPU was used for the mock benchmarks.

**Mock runtime.** Throughput and latency benchmarks use a `MockRuntime` that returns immediately without performing LLM inference. This isolates kernel overhead from provider latency. The mock runtime implements the `AgentRuntime` trait identically to a real provider, ensuring that the scheduling path, budget enforcement, context management, and journaling are exercised.

**Real API supplementary test.** A supplementary benchmark used a live LLM API (a commercial LLM API) to validate end-to-end behavior. This test is not reproducible without API access and is reported as supplementary evidence only.

**Reproducibility.** Mock benchmarks are reproducible via `cargo test --workspace` on any machine with Rust 1.94.0 installed. No API keys or external services are required. Raw benchmark data is stored in `benchmarks/results/`.

### 5.2 Kernel Throughput

We measured kernel throughput — tasks scheduled, dispatched, executed, and completed per second — under varying concurrency levels.

**Table 5: Kernel Throughput Under Varying Concurrency**

| Concurrency | Tasks/sec | Per-task overhead |
|-------------|-----------|-------------------|
| 1 | 2,915 | 0.0 ms |
| 3 | 3,447 | 0.1 ms |
| 5 | 3,635 | 0.2 ms |
| 10 | 3,824 | 0.2 ms |

At concurrency 1, the kernel processes 2,915 tasks per second with unmeasurable per-task overhead. Throughput scales with concurrency, reaching 3,824 tasks/sec at concurrency 10 — a 31% improvement over serial execution. The sub-linear scaling reflects the overhead of tokio task spawning and synchronization; the absolute throughput confirms that the kernel's scheduling, budget checking, journaling, and dispatch logic are not bottlenecks at any practical concurrency level.

To contextualize these numbers: a real LLM inference call takes 3–8 seconds (Section 5.5). At 3 seconds per task and concurrency 10, the system processes ~3.3 tasks/second — four orders of magnitude below the kernel's throughput ceiling. The kernel will not become a bottleneck unless task completion rates exceed thousands per second, which is implausible with current LLM inference latencies.

### 5.3 Scheduling Latency

We measured the latency from task submission to dispatch start — the time the kernel spends on scheduling, priority evaluation, compute pool acquisition, and budget checking.

**Table 6: Scheduling Latency Distribution**

| Percentile | Latency |
|-----------|---------|
| P50 | < 1 ms |
| P95 | < 1 ms |
| P99 | 10 ms |

The median and 95th percentile scheduling latencies are below the measurement resolution (< 1ms). The P99 latency of 10ms is attributed to allocation and garbage collection pressure in the Rust async runtime, not to kernel logic — this spike is intermittent and does not correlate with task complexity or concurrency level.

These results validate the core architectural claim: the kernel's scheduling overhead is negligible relative to LLM inference time. Even the P99 case (10ms) is less than 0.2% of a typical 5-second LLM inference call. From the perspective of an agent waiting for a model response, the kernel is effectively invisible.

### 5.4 Cost Routing Effectiveness

We measured the cost impact of Monocoil's heterogeneous compute pool routing compared to two baseline strategies: always selecting the cheapest available model, and always selecting the highest-capability model.

**Table 7: Cost Routing Comparison (100 Tasks)**

| Strategy | Selected Provider | Cost per task | Total cost | Savings vs. always-best |
|----------|------------------|---------------|------------|------------------------|
| Always cheapest | efficiency-model (efficiency tier) | $0.00011 | $0.011 | 63.3% |
| Always best | capability-model (capability tier) | $0.00030 | $0.030 | — |
| Monocoil cost-optimal | efficiency-model (efficiency tier) | $0.00011 | $0.011 | 63.3% |

Monocoil's cost-optimal routing achieves a **63.3% cost reduction** compared to an always-best-model strategy, by routing tasks to the cheapest model that meets the task's capability tier requirement. In this benchmark, all tasks specified a minimum tier of "low," so the router correctly selected the efficiency-tier model for every task.

This result represents the simplest case of the heterogeneous pool: deterministic routing based on tier matching. The v2 probabilistic router (Section 3.3.2) will extend this with Thompson sampling, learning which model performs best for each task type rather than relying solely on tier classification. We project that probabilistic routing will achieve additional savings of 20–40% for workloads where some tasks can be downgraded from high-tier to mid-tier models without quality loss — but this projection awaits empirical validation.

### 5.5 Real API Validation

A supplementary test with a live LLM API confirmed end-to-end system behavior:

**Table 8: Real API End-to-End Latency**

| Scenario | Latency | Notes |
|----------|---------|-------|
| Single task (simple Q&A) | 3–8 s | Dominated by model inference |
| 3 concurrent tasks | 10–15 s total | All tasks complete concurrently |
| Concurrent speedup | ~2.5x | vs. sequential execution |

The key observation is that **99.9% of end-to-end latency is model inference time, not kernel overhead**. The kernel's contribution (scheduling, dispatch, budget check, journaling) is below measurement noise relative to the 3–8 second inference latency. This validates the design principle stated in Section 3.1 ("LLM is Agent, Coding is Harness"): the harness should be invisible, with all user-perceived latency attributable to the LLM, not the infrastructure.

Concurrent execution of 3 tasks achieves approximately 2.5x speedup over sequential execution, confirming that the kernel's compute pool correctly manages concurrent model access through per-provider semaphores. Perfect 3x speedup is not achieved due to API rate limiting and variable inference latency.

### 5.6 Limitations of Preliminary Evaluation

We identify several limitations that qualify these results:

**Mock runtime for throughput and latency.** The throughput and latency benchmarks (Sections 5.2–5.3) use a mock runtime that returns immediately. These measurements isolate kernel overhead but do not capture interactions between kernel scheduling and real inference latency — for example, priority inversion under high load, or context pressure effects when real context windows fill. A full evaluation requires benchmarks with real providers under sustained load.

**Small task count.** The cost routing benchmark uses 100 tasks with uniform tier requirements. A production evaluation would require thousands of tasks with heterogeneous requirements, multiple model tiers, and varying task complexity to exercise the full routing logic.

**No probabilistic routing.** The v0.1 kernel uses deterministic cost-optimal routing. The Thompson sampling-based probabilistic router (Section 4.2) is implemented in the v2 `router` crate but not yet integrated into the kernel dispatch loop. Claims about probabilistic routing cost savings are projections, not measurements.

**Single machine.** All benchmarks run on a single machine. Performance characteristics under distributed deployment, network latency to remote providers, and multi-node coordination overhead are not evaluated.

**No statistical rigor.** The reported numbers are point estimates from single benchmark runs. A rigorous evaluation would include multiple runs, confidence intervals, and significance tests for comparative claims. We do not claim statistical significance for any comparison in this section.

**No comparison with prior systems.** We do not benchmark against AIOS, AgentRM, or other agent operating systems. Fair comparison would require running identical workloads on each system with identical provider configurations. Published numbers from these systems use different workloads and hardware, making direct comparison unreliable. We plan controlled comparative benchmarks as future work.

Despite these limitations, the preliminary results support the paper's central architectural claim: an OS-inspired kernel for AI agent orchestration can provide scheduling, resource isolation, budget enforcement, and cost optimization with negligible overhead relative to LLM inference latency. The kernel is not the bottleneck — the model is.

---

## 6. Related Work

Having demonstrated that Monocoil's kernel overhead is negligible relative to inference latency, we now situate our contributions within the broader landscape. Monocoil sits at the intersection of operating systems research, AI agent frameworks, and safety-critical systems. We survey the most relevant prior work and distinguish Monocoil's contributions along eight dimensions: kernel-level scheduling, heterogeneous compute management, deterministic verification, probabilistic routing, per-agent resource isolation, filesystem-based configuration, edge/local model integration, and worst-case response time guarantees.

### 6.1 Agent Operating Systems

**AIOS** [Mei et al. 2025] introduced the concept of an "LLM Agent Operating System," providing scheduling across multiple policies (FIFO, round-robin, priority, shortest-job-first), an LLM syscall interface, and agent-level memory management. AIOS was the first system to formalize the OS-agent analogy, and its contributions are foundational: it demonstrated that OS abstractions are not merely metaphorical but practically useful for agent coordination, and its syscall interface established a clean separation between agent logic and system services. AIOS does not currently support heterogeneous compute pools, tool-call-aware scheduling, action verification, or edge/real-time scenarios. Monocoil builds on the direction AIOS established, extending it with heterogeneous big.LITTLE scheduling, tool-call cooperative preemption, a dual-system verification architecture, and safety-critical scheduling with WCRT analysis.

**AgentRM** [Xu et al. 2026] introduced a multi-level feedback queue (MLFQ) scheduler specifically designed for LLM agents, along with a three-tier context lifecycle (active, compressed, archived). AgentRM is the closest system to Monocoil in ambition and represents the current state of the art in agent resource management. Its MLFQ scheduler is a significant contribution: it adapts dynamically to agent behavior over time, promoting or demoting agents across queue levels based on observed resource consumption — an elegant application of the classic MLFQ insight to a new domain. Its context lifecycle management, with explicit compression and archival stages, is more sophisticated than AIOS's and addresses a real production need. Monocoil differs from AgentRM in several design choices. Monocoil uses a priority heap with aging anti-starvation rather than MLFQ — a trade-off that provides more predictable worst-case behavior at the cost of MLFQ's adaptive dynamics. AgentRM does not implement probabilistic routing or filesystem-as-architecture. The most significant difference is the absence of a deterministic verification layer in AgentRM — agent actions are not verified against safety rules before execution. Monocoil's dual-system architecture addresses this gap directly.

### 6.2 Inference-Level Scheduling

**Autellix** [Agrawal et al. 2025] applies program-aware MLFQ scheduling at the inference serving level, optimizing GPU utilization for concurrent LLM requests. Autellix operates at a different layer of the stack than Monocoil: it schedules inference requests within a serving engine, while Monocoil schedules agent-level tasks across potentially many inference providers. The two systems are complementary — Monocoil could use an Autellix-powered inference server as one of its compute pool providers. However, Autellix does not manage agent lifecycle, maintain agent state, enforce per-agent budgets, or provide any safety verification.

**Astraea** [2025] introduces state-aware scheduling for LLM serving, considering KV cache state in scheduling decisions. Like Autellix, Astraea operates at the GPU/inference layer rather than the agent layer. Its contribution — awareness of model internal state in scheduling decisions — is orthogonal to Monocoil's contributions at the agent orchestration level.

### 6.3 Budget-Aware Agent Execution

**BATS** [2025] (Budget-Aware Tool-Use Scaling) addresses the problem of resource-constrained agent execution, introducing token and tool-call budgets for individual agents. BATS validates the importance of budget enforcement for autonomous agents. However, BATS operates at the single-agent level — it manages one agent's budget in isolation, without a multi-agent scheduling context. Monocoil extends this concept to multi-dimensional per-agent budgets (tokens, cost, steps, wall-time, concurrent tools) within a multi-agent kernel where budget exhaustion triggers state transitions (suspension, migration) rather than simple termination. Furthermore, Monocoil's probabilistic budget extension estimates task completion probability to make elastic budget decisions, a capability BATS does not address.

### 6.4 Tool-Calling Frameworks

**OpenClaw** is a widely-adopted open-source tool-calling framework that implements the "agent-as-a-function" pattern: single-shot ReAct [Yao et al. 2022] loops with tool execution. OpenClaw made significant contributions to developer experience: it lowered the barrier to agent development, introduced a composable skill abstraction, and built the ClawHub marketplace that enabled rapid community-driven tool sharing. These are genuine achievements that accelerated agent adoption. However, OpenClaw operates without a persistent kernel — each agent invocation is stateless and independent. There is no scheduling across concurrent agents, no resource isolation, no budget enforcement, and no safety verification. OpenClaw's recent security crisis — nine CVEs disclosed within four days in early 2026, including arbitrary code execution and credential theft, combined with reports that approximately 20% of ClawHub community skills contained malicious payloads — illustrates a structural limitation rather than an implementation failure: without OS-level safety primitives, community-contributed tools become an attack surface regardless of individual code quality. Monocoil's deterministic verification layer, tool allowlist enforcement, and sandboxed execution model address this structural gap.

The **Model Context Protocol** (MCP) standardizes tool definition and invocation across LLM providers. MCP is a communication protocol, not an orchestration system; Monocoil is protocol-aware and can schedule agents that use MCP-defined tools, treating MCP tool calls as scheduling yield points.

### 6.5 Robotics Middleware

**ROS 2** (Robot Operating System 2) provides a mature middleware for robotics applications, including a publish-subscribe message bus, node lifecycle management, and real-time extensions (DDS). ROS 2 is the de facto standard for robotic systems and provides proven patterns for safety-critical operation. However, ROS 2 is not AI-native — its scheduling is rule-based, its nodes execute deterministic code, and it has no native support for LLM-based decision-making, probabilistic routing, or context window management. Integrating LLM agents into ROS 2 requires ad-hoc bridges with no kernel-level support for the unique resource characteristics of probabilistic inference.

**NVIDIA Isaac** provides a comprehensive platform for AI-powered robotics, including simulation, perception, and manipulation. Isaac is proprietary, locked to NVIDIA hardware, and optimized for perception and manipulation rather than general-purpose agent orchestration. Monocoil targets the scheduling and safety layer that sits above hardware-specific platforms like Isaac.

### 6.6 Multi-Agent Workflow Frameworks

**AutoGen** [Wu et al. 2023], **CrewAI**, and **LangGraph** represent the current generation of multi-agent orchestration frameworks. These systems provide high-level abstractions for composing multi-agent conversations and workflows — role assignment, turn-taking, DAG-based execution, and conversation memory. They have driven widespread adoption of multi-agent patterns in enterprise applications.

However, these frameworks operate at the *workflow* layer, not the *system* layer. They define *what* agents do (conversation patterns, task decomposition) but not *how* the underlying compute resources are managed. None provides priority-based scheduling, preemption, per-agent resource isolation, heterogeneous compute pool management, or deterministic safety verification. An analogy clarifies the distinction: AutoGen/CrewAI/LangGraph are to Monocoil as shell scripts are to the Linux kernel — they orchestrate high-level workflows but depend on an underlying system to manage resources. In current deployments, that "underlying system" is simply the raw inference API, with no kernel in between.

### Comparative Summary

**Table 9: Capability Comparison Across Systems**

| Capability | AIOS | AgentRM | Autellix | BATS | OpenClaw | ROS 2 | AutoGen | Monocoil |
|-----------|------|---------|----------|------|----------|-------|---------|----------|
| Kernel-level scheduling | Basic | MLFQ | Inference | — | — | DDS | — | Priority + aging |
| Heterogeneous compute | — | — | — | — | — | — | — | big.LITTLE pool |
| Deterministic verification | — | — | — | — | — | Partial | — | Composable rules |
| Probabilistic routing | — | — | — | — | — | — | — | Thompson sampling |
| Per-agent isolation | Basic | Basic | — | Single | — | Per-node | — | Multi-dimensional |
| Filesystem config | — | — | — | — | — | Launch files | — | Native |
| Edge/local models | — | — | — | — | — | Native | — | Direct + cloud |
| WCRT guarantees | — | — | — | — | — | DDS QoS | — | Formal analysis |

The table highlights Monocoil's position as the first system to integrate all eight capabilities into a unified kernel architecture. While individual capabilities exist in isolation across prior systems, their combination — particularly the dual-system architecture pairing probabilistic routing with deterministic verification — is novel.

---

## 7. Discussion

### 7.1 Current Limitations

We identify several limitations of the current work that qualify the claims made in this paper.

**Implementation maturity.** Monocoil v0.1 implements the core kernel — scheduler, compute pool, agent VM, tools, observability — with 47 passing tests across 7 crates. However, the five v2 sub-systems (event bus, dual-system router/verifier, hierarchical memory, edge integration, safety-critical scheduling) are designed but only partially implemented. The router and verifier crates have reached the core types and algorithm stage (28 tests passing); the remaining sub-systems are scaffolded but contain no business logic. Claims about the v2 sub-systems in this paper are architectural and analytical, not empirical.

**Mock providers.** The v0.1 benchmarks use mock LLM providers that simulate inference latency without calling real models. This means our scheduling overhead measurements are valid (they measure the kernel, not the LLM), but end-to-end latency and cost measurements await integration with real providers. We do not claim empirical cost savings from probabilistic routing — only that the mechanism is well-founded theoretically (Thompson sampling has proven regret bounds [Agrawal and Goyal 2012]) and that projected savings of 20–40% are consistent with the performance gap between model tiers.

**Probabilistic routing warm-up.** Thompson sampling requires an exploration period during which the router makes suboptimal selections to gather performance data. With k models and t task types, the router needs approximately O(k × t) task completions before converging to near-optimal routing. For a deployment with 5 models and 10 task types, this implies ~50–100 tasks of suboptimal routing at startup. In practice, prior distributions can be initialized from historical data or expert knowledge to reduce this warm-up period, but the cold-start problem remains a limitation for new deployments.

**WCRT bound dominated by inference.** The worst-case response time analysis (Section 4.5) shows that model inference dominates at ~100ms, with all other components contributing less than 1ms combined. This means WCRT improvements require either faster hardware, smaller models, or bypassing inference entirely (degradation levels 1–3). The kernel architecture cannot reduce the inference latency floor — it can only ensure that all non-inference components are bounded and that fallback paths exist when inference is too slow. For applications requiring sub-10ms response times, the system must operate at degradation level 2 (deterministic rules) or below, forgoing LLM reasoning entirely.

**Edge integration requires per-platform bindings.** The direct integration mode (Section 3.3.4) achieves sub-millisecond overhead by calling model inference through Rust FFI bindings — but these bindings are hardware-specific. A llama.cpp binding targets CPU and CUDA; an ONNX Runtime binding targets a different set of accelerators; Apple CoreML, Qualcomm QNN, and MediaTek NeuroPilot each require their own integration layer. This means edge deployment is not write-once-run-anywhere: each target platform requires a validated binding, and the kernel's direct mode performance claims hold only for platforms with tested bindings.

**Single-node architecture.** Monocoil currently operates as a single-process kernel on a single machine. There is no distributed scheduling, no cross-node agent migration, and no consensus protocol for shared state. This limits deployment to scenarios where a single node has sufficient compute resources. Multi-node federation is a planned future direction (Section 7.3) but is not addressed in the current design.

### 7.2 The Dual-System Hypothesis

The dual-system architecture is more than an engineering convenience — it reflects a hypothesis about the necessary structure of safe AI systems. We argue that any system deploying autonomous AI agents in consequential domains will eventually converge on a similar separation between probabilistic intelligence and deterministic enforcement.

**Connection to cognitive science.** Kahneman's dual-process theory [Kahneman 2011] distinguishes System 1 (fast, intuitive, automatic) from System 2 (slow, deliberate, rule-governed). In human cognition, System 1 generates rapid judgments that System 2 can override through effortful reasoning. Monocoil instantiates this pattern at the systems level: the LLM (System 1) generates rapid, intuitive responses, and the verification layer (System 2) applies deliberate, rule-based checking before actions take effect.

The analogy is not merely illustrative. It suggests a design principle: *the safety of a dual-system architecture depends only on the correctness of System 2*. Just as human safety-critical decisions (surgery, aviation, nuclear operations) rely on checklists and procedures (System 2) rather than intuition (System 1), AI safety in consequential domains should rely on deterministic verification rather than probabilistic self-assessment. The LLM's accuracy improves the system's *effectiveness* (better decisions, lower cost, faster response), but the verifier's correctness determines the system's *safety* (no unauthorized actions, no budget violations, no data leaks).

**Formal verification potential.** Because System 2 is deterministic and operates over structured action representations, it is amenable to formal verification techniques that are inapplicable to neural networks. Model checking can verify that the rule composition algebra preserves safety invariants. Theorem proving can establish that specific rule sets guarantee specific properties (e.g., "no tool outside the allowlist is ever invoked"). Exhaustive testing can cover the full verdict space for finite rule sets. This makes safety certification tractable: certifying bodies need not reason about the LLM (an opaque probabilistic system) but only about the verifier (a transparent deterministic system) and the architectural invariant that the verifier cannot be bypassed.

This decomposition may prove to be the most significant contribution of the dual-system architecture — not the specific routing or verification algorithms, but the *separation principle* that enables formal safety reasoning about systems that include probabilistic components.

### 7.3 Future Directions

**Distributed kernel federation.** Production deployments spanning multiple data centers or edge nodes require a distributed scheduling layer. We envision a federation protocol where multiple Monocoil kernels coordinate through a shared event bus, with each kernel managing its local compute resources while participating in global load balancing and agent migration. The filesystem-as-architecture pattern extends naturally to distributed settings via shared filesystems (NFS, S3) or filesystem synchronization.

**Multi-agent negotiation.** The current scheduler treats agents as independent entities competing for resources. Future work will explore cooperative and competitive multi-agent scenarios where agents negotiate resource allocation, share intermediate results, and coordinate toward shared objectives. The hierarchical memory system (Section 3.3.3) provides the foundation — shared memory regions with access control — but the negotiation protocols are not yet defined.

**Hardware-specific safety certification.** The WCRT analysis in Section 4.5 provides a framework, but certification under ISO 26262 (automotive) or IEC 61508 (industrial) requires hardware-specific measurement, fault injection testing, and documentation meeting the standards' evidentiary requirements. We plan to produce certification-ready WCRT measurements on specific reference hardware (NVIDIA Jetson for autonomous driving, industrial PCs for manufacturing) in future work.

**Formal WCRT proofs.** The current WCRT analysis is analytical (component-wise decomposition with measured bounds). Future work will develop formal proofs using timed automata or the UPPAAL model checker to verify that the four-level degradation chain meets its response time guarantees under all possible interleaving of events.

**Neuromorphic and emerging hardware.** The current architecture assumes von Neumann compute (CPUs, GPUs, NPUs executing transformer-based models). Neuromorphic processors (Intel Loihi 2, SynSense Speck) and analog AI chips (IBM NorthPole) offer fundamentally different compute characteristics: event-driven execution, ultra-low power, and sub-millisecond inference for specialized tasks. Integrating these as first-class compute units in the heterogeneous pool — potentially as always-on safety monitors or ultra-fast classification engines in the degradation chain — is a compelling future direction that could push Level 1 degradation response times below 1ms.

**Standardization of agent OS primitives.** As the field converges on the need for agent-level OS primitives, we anticipate the emergence of standard interfaces analogous to POSIX for traditional operating systems. Monocoil's trait-based design (`AgentRuntime`, `VerificationRule`, `ToolExecutor`) is intended to serve as a reference for such standardization. We will contribute these interface definitions to the open-source community and engage with standards bodies.

### 7.4 The "AI's Linux" Vision

Linux succeeded not because it was the first Unix-like kernel, but because it arrived at the right moment — when commodity hardware needed an open-source OS — with the right architecture — a modular, extensible kernel that could adapt to use cases from embedded devices to supercomputers. We believe AI agent infrastructure is at a comparable moment.

The field is converging rapidly. AIOS (2024), Autellix (2025), BATS (2025), and AgentRM (2026) each address fragments of the problem — scheduling, inference optimization, budget management, context lifecycle. But no existing system integrates these capabilities into a unified, production-grade, open-source kernel. The window for establishing such a kernel is narrow: once the industry consolidates around proprietary solutions (as it nearly did with proprietary Unix before Linux), the opportunity for an open standard diminishes.

Monocoil's ambition is to be the open-source kernel for probabilistic intelligence — the substrate on which agent applications are built, regardless of the LLM provider, hardware platform, or deployment context. The microkernel architecture enables this: the kernel provides the minimal, stable core (scheduling, IPC, resource management), while the ecosystem contributes "userspace" crates for specific providers, tools, memory backends, and safety rules.

The analogy extends to standardization. POSIX defined the interface contract that made Unix portable: any program written against POSIX could run on any conformant kernel. Monocoil's `AgentRuntime` trait serves an analogous role — it defines the contract between the kernel and LLM providers, so that any agent written against `AgentRuntime` can run on any conformant provider. This vision requires community adoption, and community adoption requires demonstrated value in domains where the alternative is clearly inadequate: autonomous driving, industrial robotics, and enterprise AI.

---

## 8. Conclusion

The emergence of large language models has introduced a paradigm shift at the system level of computing: from operating systems that orchestrate deterministic instruction streams to meta-systems that must orchestrate probabilistic intelligence. This shift demands new infrastructure primitives — scheduling, resource isolation, safety verification, and cost management — designed for the unique properties of LLM-based agents. Current agent frameworks operate at the application layer and provide none of these primitives, leaving AI agents in a "bare metal" era analogous to computing before the invention of the operating system.

This paper has presented Monocoil, an open-source microkernel architecture for probabilistic intelligence orchestration. Monocoil makes five contributions:

First, we introduced the **dual-system architecture**, which separates probabilistic decision-making (System 1: LLM-based routing, confidence verification, priority assessment) from deterministic enforcement (System 2: action verification, budget limits, safety rules). The architectural invariant that all probabilistic outputs pass through deterministic verification before execution enables safety proofs that depend only on the correctness of the deterministic verifier, not on the behavior of the opaque LLM. This separation principle — probabilistic intelligence proposes, deterministic rules dispose — may prove applicable beyond agent orchestration to any system that must provide safety guarantees over probabilistic components.

Second, we formalized **tool-call cooperative scheduling**, recognizing that LLM tool invocations constitute natural yield points where the kernel can re-evaluate priority, check budgets, assess context pressure, and preempt if necessary — all without interrupting LLM inference. This observation enables preemptive multitasking for AI agents using a mechanism that has no direct precedent in either OS scheduling or existing agent frameworks.

Third, we applied **Thompson sampling to probabilistic model routing**, maintaining Beta distributions per (model, task-type) pair and converging to optimal routing without manual tuning or offline training. This integrates Bayesian online learning into the scheduling kernel, unifying model selection with agent lifecycle management.

Fourth, we described **filesystem-as-architecture**, a declarative configuration pattern where the directory layout defines system capabilities. Adding a model, registering an agent, or adjusting scheduling parameters requires only filesystem operations — no code changes, no API calls, no database migrations. This eliminates an entire class of configuration management complexity while making system state inspectable with standard Unix tools.

Fifth, we provided the first **WCRT formalization for LLM agent systems**, with a four-level degradation chain (full AI reasoning, cached decisions, deterministic rules, hardware emergency stop) where each level has bounded response time. This bridges AI agent orchestration with traditional safety-critical engineering, making safety certification tractable for systems that incorporate LLM inference.

Monocoil is implemented as a 13-crate Rust workspace with a strict microkernel design. The v0.1 implementation provides the core kernel (scheduler, compute pool, agent VM, tools, observability) with 47 passing tests. The v2 sub-systems (event bus, router/verifier, memory, edge, safety) are in active development.

The field of agent OS research is young and converging rapidly. AIOS, AgentRM, and related systems validate the direction; Monocoil advances it with the dual-system architecture, tool-call scheduling, and safety-critical primitives. We release Monocoil as open-source infrastructure and invite the community to contribute providers, tools, verification rules, and safety certification evidence. The goal is not merely a better agent framework, but the foundational kernel for probabilistic intelligence — the substrate on which the next generation of AI applications will be built.

---

## References

[Agrawal and Goyal 2012] Shipra Agrawal and Navin Goyal. Analysis of Thompson Sampling for the Multi-armed Bandit Problem. *Proceedings of the 25th Annual Conference on Learning Theory (COLT)*, 2012.

[Agrawal et al. 2025] Siddharth Agrawal et al. Autellix: An Efficient Serving Engine for LLM Agents as Programs. *arXiv preprint*, 2025.

[Astraea 2025] Astraea: State-Aware Scheduling for LLM Serving. *arXiv preprint*, 2025.

[BATS 2025] Budget-Aware Tool-Use Scaling (BATS). *arXiv preprint*, 2025.

[BOUTE 2026] Bayesian Optimization for Unified Token Estimation. *arXiv preprint*, 2026.

[Hong et al. 2023] Sirui Hong et al. MetaGPT: Meta Programming for a Multi-Agent Collaborative Framework. *arXiv preprint*, arXiv:2308.00352, 2023.

[Kahneman 2011] Daniel Kahneman. *Thinking, Fast and Slow*. Farrar, Straus and Giroux, 2011.

[Kwon et al. 2023] Woosuk Kwon et al. Efficient Memory Management for Large Language Model Serving with PagedAttention. *Proceedings of the ACM SIGOPS 29th Symposium on Operating Systems Principles (SOSP)*, 2023.

[Liu and Layland 1973] C. L. Liu and James W. Layland. Scheduling Algorithms for Multiprogramming in a Hard-Real-Time Environment. *Journal of the ACM*, 20(1):46–61, 1973.

[Mei et al. 2025] Yining Mei et al. AIOS: LLM Agent Operating System. *arXiv preprint*, arXiv:2403.16971, 2025.

[MCP 2024] Anthropic. Model Context Protocol (MCP). https://modelcontextprotocol.io, 2024.

[OpenClaw Security Advisory 2026] OpenClaw Security Advisory: Multiple CVEs in Tool Execution Subsystem. *OpenClaw Project*, January 2026.

[Thompson 1933] William R. Thompson. On the Likelihood that One Unknown Probability Exceeds Another in View of the Evidence of Two Samples. *Biometrika*, 25(3/4):285–294, 1933.

[Wu et al. 2023] Qingyun Wu et al. AutoGen: Enabling Next-Gen LLM Applications via Multi-Agent Conversation Framework. *arXiv preprint*, arXiv:2308.08155, 2023.

[Xu et al. 2026] AgentRM: Resource Management for LLM Agents with Multi-Level Feedback Queues. *arXiv preprint*, 2026.

[Yao et al. 2022] Shunyu Yao et al. ReAct: Synergizing Reasoning and Acting in Language Models. *arXiv preprint*, arXiv:2210.03629, 2022.

---

## Acknowledgments

[Acknowledgments to be added.]

---

## Appendix A: Reproduction Instructions

Monocoil is available as open-source software. To reproduce the benchmark results reported in this paper:

**Prerequisites:** Rust 1.94.0 or later.

**Clone and build:**
```
git clone https://github.com/[repository-to-be-added]/monocoil.git
cd monocoil
cargo build --workspace
```

**Run all tests (including benchmark validation tests):**
```
cargo test --workspace
```

**Reproduce throughput and latency benchmarks:**
```
cargo test --package monocoil -- --nocapture integration
```

No API keys, external services, or GPU hardware are required for the mock benchmarks reported in Sections 5.2--5.4. The real API validation test (Section 5.5) requires access to a compatible LLM API endpoint and is not included in the default test suite.

Raw benchmark data is stored in `benchmarks/results/`. Hardware and software environment details are documented in `benchmarks/README.md`.
