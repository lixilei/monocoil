use std::collections::HashMap;

use monocoil_common::ComputeUnit;
use tracing::{debug, info};

use crate::sampler::BetaDistribution;

/// Probabilistic router using Thompson sampling for model/provider selection.
///
/// Maintains a Beta distribution per `(model_name, task_type)` pair and uses
/// Thompson sampling to balance exploration (trying new models) against
/// exploitation (using known-good models).
///
/// System 1 component — may route differently for identical inputs as the
/// posterior evolves. Deterministic fallback: when history is empty for a
/// (model, task_type) pair, uses Beta(1,1) prior (uniform selection).
///
/// Dependency boundary: never calls LLMs, never references `monocoil-kernel`.
#[derive(Debug, Default)]
pub struct ProbabilisticRouter {
    /// Per-(model_name, task_type) performance history.
    history: HashMap<(String, String), BetaDistribution>,
}

impl ProbabilisticRouter {
    pub fn new() -> Self {
        Self {
            history: HashMap::new(),
        }
    }

    /// Select the best candidate for `task_type` using Thompson sampling.
    ///
    /// Each candidate is scored by sampling from its Beta posterior, then
    /// multiplied by a latency factor (1 / latency_ms) and cost factor
    /// (1 / per_request_cost) to incorporate non-quality dimensions.
    ///
    /// Returns `None` if `candidates` is empty.
    pub fn select(&self, task_type: &str, candidates: &[ComputeUnit]) -> Option<String> {
        if candidates.is_empty() {
            return None;
        }

        let best = candidates
            .iter()
            .map(|c| {
                let key = (c.name.clone(), task_type.to_string());
                let dist = self
                    .history
                    .get(&key)
                    .cloned()
                    .unwrap_or_else(BetaDistribution::new);

                let quality_sample = dist.sample();
                let latency_factor = 1.0 / (c.latency_hint_ms as f64 + 1.0);
                let cost_factor = 1.0 / (c.cost.per_request + 0.001);
                let score = quality_sample * latency_factor * cost_factor;

                debug!(
                    model = c.name.as_str(),
                    task_type,
                    quality_sample,
                    score,
                    "thompson sample scored"
                );

                (score, c.name.clone())
            })
            .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

        if let Some((score, ref name)) = best {
            info!(model = name.as_str(), task_type, score, "router selected model");
        }

        best.map(|(_, name)| name)
    }

    /// Record the outcome of a completed task for the given model and task type.
    ///
    /// `success = true` → α += 1 (quality confirmation)
    /// `success = false` → β += 1 (quality refutation)
    pub fn record_outcome(&mut self, model: &str, task_type: &str, success: bool) {
        let key = (model.to_string(), task_type.to_string());
        let dist = self.history.entry(key).or_insert_with(BetaDistribution::new);
        if success {
            dist.record_success();
        } else {
            dist.record_failure();
        }
        info!(
            model,
            task_type,
            success,
            alpha = dist.alpha,
            beta = dist.beta,
            mean = dist.mean(),
            "router updated posterior"
        );
    }

    /// Return the current posterior mean for a (model, task_type) pair.
    ///
    /// Returns 0.5 (uniform prior mean) if no observations have been recorded.
    pub fn posterior_mean(&self, model: &str, task_type: &str) -> f64 {
        self.history
            .get(&(model.to_string(), task_type.to_string()))
            .map(|d| d.mean())
            .unwrap_or(0.5)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use monocoil_common::{CostModel, Modality, ModelLimits, Tier};

    use super::*;

    fn make_unit(name: &str, latency_ms: u64, cost_per_req: f64) -> ComputeUnit {
        ComputeUnit {
            name: name.to_string(),
            modality: Modality::Text,
            tier: Tier::Medium,
            concurrency: 4,
            latency_hint_ms: latency_ms,
            limits: ModelLimits {
                max_context_tokens: 128_000,
                max_input_tokens: 128_000,
                max_output_tokens: 4096,
                capabilities: HashSet::new(),
            },
            cost: CostModel {
                input_per_mtok: 0.0,
                output_per_mtok: 0.0,
                per_request: cost_per_req,
                per_second: None,
            },
            api: None,
        }
    }

    #[test]
    fn empty_candidates_returns_none() {
        let router = ProbabilisticRouter::new();
        assert!(router.select("code", &[]).is_none());
    }

    #[test]
    fn single_candidate_always_selected() {
        let router = ProbabilisticRouter::new();
        let units = vec![make_unit("gpt-4", 1000, 0.01)];
        assert_eq!(router.select("code", &units), Some("gpt-4".to_string()));
    }

    #[test]
    fn high_success_rate_model_preferred() {
        let mut router = ProbabilisticRouter::new();

        // Feed strong signal: many successes for model-a, many failures for model-b.
        for _ in 0..50 {
            router.record_outcome("model-a", "reasoning", true);
            router.record_outcome("model-b", "reasoning", false);
        }

        let units = vec![
            make_unit("model-a", 1000, 0.01),
            make_unit("model-b", 1000, 0.01),
        ];

        let result = router.select("reasoning", &units);
        assert_eq!(result, Some("model-a".to_string()));
    }

    #[test]
    fn posterior_mean_starts_at_half() {
        let router = ProbabilisticRouter::new();
        assert!((router.posterior_mean("m", "t") - 0.5).abs() < 1e-10);
    }

    #[test]
    fn posterior_mean_updates_correctly() {
        let mut router = ProbabilisticRouter::new();
        router.record_outcome("m", "t", true);
        router.record_outcome("m", "t", true);
        router.record_outcome("m", "t", false);
        // alpha=3, beta=2 → mean = 3/5 = 0.6
        assert!((router.posterior_mean("m", "t") - 0.6).abs() < 1e-10);
    }

    #[test]
    fn history_is_independent_per_task_type() {
        let mut router = ProbabilisticRouter::new();
        router.record_outcome("gpt-4", "code", true);
        router.record_outcome("gpt-4", "code", true);

        // "reasoning" history untouched.
        assert!((router.posterior_mean("gpt-4", "reasoning") - 0.5).abs() < 1e-10);
        assert!(router.posterior_mean("gpt-4", "code") > 0.5);
    }

    #[test]
    fn history_is_independent_per_model() {
        let mut router = ProbabilisticRouter::new();
        router.record_outcome("gpt-4", "code", false);
        router.record_outcome("gpt-4", "code", false);

        // Different model untouched.
        assert!((router.posterior_mean("claude-3", "code") - 0.5).abs() < 1e-10);
        assert!(router.posterior_mean("gpt-4", "code") < 0.5);
    }
}
