//! `monocoil-router` — System 1 Probabilistic Router
//!
//! Bayesian online learning router for model/provider selection. Replaces
//! deterministic `min_by_key(cost)` with Thompson sampling over Beta distributions
//! maintained per `(model_id, task_type)` pair.
//!
//! Selection: expected utility = P(quality | model, task) × (1/cost) × (1/latency)
//!
//! Updates after every task completion:
//! - success → Beta(α + 1, β)
//! - failure → Beta(α, β + 1)
//!
//! Over time, routing converges to optimal model selection per task type.
//!
//! Dependency boundary: `monocoil-common` + `monocoil-runtime`.
//! Never depends on `monocoil-kernel`.

pub mod router;
pub mod sampler;

pub use router::*;
pub use sampler::*;
