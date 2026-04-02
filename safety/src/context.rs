/// Minimal context for the emergency kernel.
///
/// Targets ~900 tokens vs ~23K for the normal kernel context, keeping
/// inference latency within the WCRT budget even on degraded paths.
pub struct SafetyContext {
    /// Pre-compiled emergency prompt (short, deterministic).
    pub emergency_prompt: String,
    /// Current safety-critical state (sensor data, speed, etc.).
    pub safety_state: String,
    /// Maximum tokens permitted for this context.
    pub max_tokens: usize,
}

impl SafetyContext {
    pub fn new() -> Self {
        Self {
            emergency_prompt: "You are a safety-critical system. Respond with the safest action only. Be extremely concise.".to_string(),
            safety_state: String::new(),
            max_tokens: 900,
        }
    }

    /// Replace the current safety-critical state snapshot.
    pub fn update_state(&mut self, state: String) {
        self.safety_state = state;
    }

    /// Estimated token count using the standard 4-chars-per-token heuristic.
    pub fn estimated_tokens(&self) -> usize {
        (self.emergency_prompt.len() + self.safety_state.len()) / 4
    }

    /// Returns `true` if the estimated token count fits within the budget.
    pub fn fits_budget(&self) -> bool {
        self.estimated_tokens() <= self.max_tokens
    }
}

impl Default for SafetyContext {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_context_fits_budget() {
        let ctx = SafetyContext::new();
        assert!(ctx.fits_budget());
        assert!(ctx.estimated_tokens() > 0);
    }

    #[test]
    fn test_update_state_changes_estimate() {
        let mut ctx = SafetyContext::new();
        let before = ctx.estimated_tokens();
        ctx.update_state("speed=72km/h heading=north obstacle=detected".to_string());
        assert!(ctx.estimated_tokens() > before);
    }

    #[test]
    fn test_fits_budget_with_large_state_fails() {
        let mut ctx = SafetyContext::new();
        // 4000 chars / 4 = 1000 tokens (> 900 budget)
        let large_state = "x".repeat(4000);
        ctx.update_state(large_state);
        assert!(!ctx.fits_budget());
    }

    #[test]
    fn test_fits_budget_with_small_state_passes() {
        let mut ctx = SafetyContext::new();
        ctx.update_state("speed=10km/h".to_string());
        assert!(ctx.fits_budget());
    }

    #[test]
    fn test_max_tokens_default() {
        let ctx = SafetyContext::new();
        assert_eq!(ctx.max_tokens, 900);
    }
}
