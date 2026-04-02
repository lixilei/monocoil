# Monocoil Development Methodology: Layered Complete Implementation

## The Problem with Spiral Iteration for Agent Development

Traditional software development uses spiral iteration: build a small slice end-to-end, get feedback, iterate. This works because human developers maintain continuous context — they remember previous design decisions, implicit conventions, and accumulated technical debt across iterations.

**AI agents don't have this luxury.** Each session starts with limited context. Spiral iteration with AI agents leads to:

| Failure Mode | Cause | Example |
|-------------|-------|---------|
| **Convention drift** | Later iterations forget early conventions | Module A uses `snake_case` IDs, module B uses `camelCase` because they were built in different sessions |
| **Interface mismatch** | Partial implementations create incompatible contracts | Scheduler expects `Priority.score()` → `u32`, but executor was built assuming `i64` |
| **Patch architecture** | Each iteration adds fixes rather than designed solutions | Context compression added as an afterthought, not integrated into the VM state machine |
| **Incomplete coverage** | "We'll add that next sprint" never happens with agents | Tests written for happy path, error handling deferred forever |
| **Redundant abstractions** | Different iterations create parallel solutions | Two different error types for the same domain because they were created in separate sessions |

## The Solution: Layered Complete Implementation

Instead of building features end-to-end in thin vertical slices, build each **horizontal layer** completely across all modules before moving to the next layer.

### Layer Model

```
Layer 4: Integration + Polish     (CLI, E2E tests, observability wiring)
Layer 3: Business Logic           (scheduling, compression, preemption, migration)
Layer 2: Core Abstractions        (traits, state machines, protocols)
Layer 1: Foundation               (types, errors, config, crate structure)
```

### Rules

**Rule 1: Complete each layer across ALL modules before ascending.**

Wrong:
```
✗ Build scheduler types → Build scheduler logic → Build scheduler tests
  Then: Build VM types → Build VM logic → Build VM tests
```

Right:
```
✓ Build ALL types (scheduler + VM + queue + tools) → Layer 1 complete
  Then: Build ALL abstractions (traits + state machines) → Layer 2 complete
  Then: Build ALL business logic → Layer 3 complete
```

**Rule 2: Every type/trait defined in a layer must be tested in that same layer.**

Don't defer tests. If you define `Priority::score()` in Layer 1, test it in Layer 1. Don't say "we'll test it when we build the scheduler in Layer 3."

**Rule 3: Cross-cutting concerns are resolved in the layer where they first appear.**

If error handling spans multiple modules, define the error strategy in Layer 1 (when you define error types), not in Layer 3 (when you handle errors in business logic). This prevents each module from inventing its own error approach.

**Rule 4: Layer boundaries are commit points.**

Each completed layer gets a commit (or series of commits). This creates clean rollback points and makes code review meaningful.

**Rule 5: Never partially implement a layer.**

If you start Layer 2 (abstractions), finish ALL abstractions before moving to Layer 3. A half-built trait system is worse than no trait system — it creates false constraints that later implementations must work around.

### How Monocoil Was Built Using This Method

**Layer 1: Foundation** (Tasks 1-4)
- `common` crate: ALL shared types (Modality, Tier, CostModel, ComputeUnit, ComputeRequirement, ResourceUsage, errors)
- `queue` crate: ALL event types + priority + message bus
- `tools` crate: ALL tool types + executor trait + registry
- `observe` crate: ALL metrics + accounting
- Result: Every type that any module needs is defined. No module will need to invent types later.

**Layer 2: Core Abstractions** (Task 5)
- `runtime` crate: AgentRuntime trait, AgentVM state machine, ContextManager, Journal
- Every state transition, every trait method, every protocol defined
- Result: The "shape" of the system is locked. Business logic just fills in the shapes.

**Layer 3: Business Logic** (Tasks 6-8, 11)
- `kernel` crate: ComputePool (filesystem discovery + constraint selection), Scheduler (priority + aging), main loop (idle + dispatch), executor (budget enforcement)
- Result: All scheduling, resource management, and execution logic complete.

**Layer 4: Integration** (Tasks 9-10, 12)
- CLI entry point, file system scaffolding, integration tests, smoke test
- Result: System runs end-to-end.

### Comparison with Spiral

| Aspect | Spiral Iteration | Layered Complete |
|--------|-----------------|------------------|
| Context required | High (must remember all prior iterations) | Low (each layer is self-contained) |
| Interface consistency | Drifts over iterations | Locked in Layer 1-2 |
| Testability | Tests added incrementally (often incomplete) | Tests complete per layer |
| Rollback | Difficult (features interleaved) | Clean (layer = commit boundary) |
| Parallelism | Hard (vertical slices conflict) | Easy (modules within a layer are independent) |
| Agent-friendliness | Poor (context loss between sessions) | Good (each layer fits in one session) |

### When to Break This Rule

Layered complete implementation is the DEFAULT. Use spiral only when:

1. **Exploring unknowns** — if you genuinely don't know what the types should look like, a spike/prototype is OK. But throw it away and rebuild properly.
2. **External dependencies** — if Layer 3 depends on an API that isn't available yet, you can defer that specific module while completing the rest of the layer.
3. **Performance-critical paths** — if you discover in Layer 3 that a Layer 1 type needs to change for performance, change it. But change it everywhere in one pass, not incrementally.

### Applying This to Future Monocoil Work

The next major work is implementing real LLM providers and full kernel wiring. Apply the method:

**Layer 1** (types): HTTP client types, API request/response structs, provider config extensions
**Layer 2** (abstractions): Provider trait hierarchy, compression trait, tool execution pipeline
**Layer 3** (business logic): Anthropic API calls, context compression algorithms, full dispatch loop
**Layer 4** (integration): CLI interactive mode, multi-task demo, performance benchmarks

Do not build "just the Anthropic provider" end-to-end. Build ALL provider infrastructure first, then ALL implementations, then ALL integration tests.

## Summary

> **One sentence:** Build each horizontal layer completely across all modules before ascending to the next layer, because AI agents lose context between iterations and vertical slices create convention drift.

This is not a preference — it's a constraint imposed by the nature of AI-assisted development. Work with the grain of how agents work, not against it.
