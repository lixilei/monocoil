use serde::{Deserialize, Serialize};

/// Online Beta distribution for Bayesian Thompson sampling.
///
/// Tracks successes (α) and failures (β) for a single (model, task_type) pair.
/// Alpha and beta are initialized to 1.0 (uniform prior).
///
/// This is a System 1 component — may produce different samples for the same
/// state due to stochastic sampling. Never used for deterministic verification.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BetaDistribution {
    /// Pseudo-counts: successes + 1 (prior).
    pub alpha: f64,
    /// Pseudo-counts: failures + 1 (prior).
    pub beta: f64,
}

impl BetaDistribution {
    /// Create a new Beta(1, 1) uniform prior.
    pub fn new() -> Self {
        Self { alpha: 1.0, beta: 1.0 }
    }

    /// Update on success: α += 1.
    pub fn record_success(&mut self) {
        self.alpha += 1.0;
    }

    /// Update on failure: β += 1.
    pub fn record_failure(&mut self) {
        self.beta += 1.0;
    }

    /// Posterior mean: E[X] = α / (α + β).
    pub fn mean(&self) -> f64 {
        self.alpha / (self.alpha + self.beta)
    }

    /// Total observation count (excluding priors).
    pub fn n(&self) -> f64 {
        (self.alpha + self.beta) - 2.0
    }

    /// Sample from the Beta distribution using a deterministic approximation
    /// based on the Normal approximation to the Beta.
    ///
    /// We use a pseudo-random seed derived from (α, β) via a simple hash to
    /// avoid requiring an RNG in the kernel hot path. In production, replace
    /// this with a proper PRNG seeded from thread-local state.
    ///
    /// The approximation: sample ≈ clamp(mean + z * std_dev, 0, 1)
    /// where z is drawn from a hash-based pseudo-normal and std_dev is the
    /// Beta standard deviation sqrt(α*β / (n^2 * (n+1))).
    pub fn sample(&self) -> f64 {
        let n = self.alpha + self.beta;
        let mean = self.mean();

        // With only priors (n<=2), return mean to avoid high-variance samples.
        if n <= 2.5 {
            return mean;
        }

        // Variance of Beta(α, β).
        let variance = (self.alpha * self.beta) / (n * n * (n + 1.0));
        let std_dev = variance.sqrt();

        // Deterministic pseudo-normal value for this (α, β) pair.
        let z = pseudo_normal(self.alpha, self.beta);

        (mean + z * std_dev).clamp(0.0, 1.0)
    }
}

impl Default for BetaDistribution {
    fn default() -> Self {
        Self::new()
    }
}

/// Deterministic pseudo-normal approximation via Box-Muller on hashed inputs.
///
/// Maps (alpha, beta) to a value in approximately [-3, 3]. Provides stable
/// exploration diversity across different (model, task_type) pairs without
/// requiring a thread-local RNG.
fn pseudo_normal(alpha: f64, beta: f64) -> f64 {
    let a_bits = alpha.to_bits();
    let b_bits = beta.to_bits();

    // Mix bits deterministically.
    let seed = a_bits
        .wrapping_mul(0x9e3779b97f4a7c15)
        ^ b_bits.wrapping_mul(0x6c62272e07bb0142);

    let seed2 = seed.wrapping_mul(0x517cc1b727220a95);

    // Extract two uniform values in (0, 1) from high bits.
    let u1 = ((seed >> 11) as f64 / (1u64 << 53) as f64).max(1e-10);
    let u2 = ((seed2 >> 11) as f64 / (1u64 << 53) as f64).max(1e-10);

    // Box-Muller transform.
    (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_has_uniform_prior() {
        let b = BetaDistribution::new();
        assert_eq!(b.alpha, 1.0);
        assert_eq!(b.beta, 1.0);
        assert!((b.mean() - 0.5).abs() < 1e-10);
    }

    #[test]
    fn record_success_increments_alpha() {
        let mut b = BetaDistribution::new();
        b.record_success();
        assert_eq!(b.alpha, 2.0);
        assert_eq!(b.beta, 1.0);
    }

    #[test]
    fn record_failure_increments_beta() {
        let mut b = BetaDistribution::new();
        b.record_failure();
        assert_eq!(b.alpha, 1.0);
        assert_eq!(b.beta, 2.0);
    }

    #[test]
    fn mean_converges_with_successes() {
        let mut b = BetaDistribution::new();
        for _ in 0..100 {
            b.record_success();
        }
        assert!(b.mean() > 0.9);
    }

    #[test]
    fn mean_converges_with_failures() {
        let mut b = BetaDistribution::new();
        for _ in 0..100 {
            b.record_failure();
        }
        assert!(b.mean() < 0.1);
    }

    #[test]
    fn sample_in_unit_interval() {
        let mut b = BetaDistribution::new();
        for _ in 0..20 {
            b.record_success();
        }
        for _ in 0..5 {
            b.record_failure();
        }
        let s = b.sample();
        assert!(s >= 0.0, "sample {s} below 0");
        assert!(s <= 1.0, "sample {s} above 1");
    }

    #[test]
    fn n_reflects_observation_count() {
        let mut b = BetaDistribution::new();
        assert_eq!(b.n(), 0.0);
        b.record_success();
        b.record_failure();
        assert_eq!(b.n(), 2.0);
    }

    #[test]
    fn sample_uniform_prior_returns_mean() {
        let b = BetaDistribution::new();
        assert!((b.sample() - 0.5).abs() < 1e-10);
    }
}
