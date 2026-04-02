use std::time::Duration;

/// Four-level degradation chain for safety-critical AI systems.
///
/// Each level represents a fallback when the previous level fails to respond
/// within its WCRT budget. The chain is monotonic: once degraded, it stays
/// at the current level until explicitly reset after verified recovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DegradationLevel {
    /// Level 0: Full AI reasoning (LLM) — normal operation
    FullAI,
    /// Level 1: Cached decision (reuse similar previous response)
    CachedAI,
    /// Level 2: Deterministic rule engine (no LLM)
    RuleEngine,
    /// Level 3: Hardware emergency stop
    EmergencyStop,
}

impl DegradationLevel {
    /// Returns the index of this level (used for array indexing).
    pub fn index(self) -> usize {
        match self {
            DegradationLevel::FullAI => 0,
            DegradationLevel::CachedAI => 1,
            DegradationLevel::RuleEngine => 2,
            DegradationLevel::EmergencyStop => 3,
        }
    }
}

/// Orchestrates the four-level degradation chain.
pub struct DegradationChain {
    current_level: DegradationLevel,
    /// Timeout for each level before degrading further.
    level_timeouts: [Duration; 4],
}

impl DegradationChain {
    pub fn new() -> Self {
        Self {
            current_level: DegradationLevel::FullAI,
            level_timeouts: [
                Duration::from_millis(200), // Full AI: 200ms
                Duration::from_millis(50),  // Cached: 50ms
                Duration::from_millis(5),   // Rules: 5ms
                Duration::from_millis(1),   // Emergency: 1ms (hardware)
            ],
        }
    }

    pub fn current_level(&self) -> DegradationLevel {
        self.current_level
    }

    pub fn timeout_for_current(&self) -> Duration {
        self.level_timeouts[self.current_level.index()]
    }

    /// Degrade to the next level. Returns the new level, or `None` if already
    /// at `EmergencyStop` (cannot degrade further).
    pub fn degrade(&mut self) -> Option<DegradationLevel> {
        match self.current_level {
            DegradationLevel::FullAI => {
                self.current_level = DegradationLevel::CachedAI;
                Some(DegradationLevel::CachedAI)
            }
            DegradationLevel::CachedAI => {
                self.current_level = DegradationLevel::RuleEngine;
                Some(DegradationLevel::RuleEngine)
            }
            DegradationLevel::RuleEngine => {
                self.current_level = DegradationLevel::EmergencyStop;
                Some(DegradationLevel::EmergencyStop)
            }
            DegradationLevel::EmergencyStop => None,
        }
    }

    /// Reset to full AI after verified recovery.
    pub fn reset(&mut self) {
        self.current_level = DegradationLevel::FullAI;
    }

    /// Returns `true` if the system is operating below Level 0.
    pub fn is_degraded(&self) -> bool {
        self.current_level != DegradationLevel::FullAI
    }
}

impl Default for DegradationChain {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_initial_state() {
        let chain = DegradationChain::new();
        assert_eq!(chain.current_level(), DegradationLevel::FullAI);
        assert!(!chain.is_degraded());
    }

    #[test]
    fn test_degrade_through_all_levels() {
        let mut chain = DegradationChain::new();

        let level = chain.degrade();
        assert_eq!(level, Some(DegradationLevel::CachedAI));
        assert_eq!(chain.current_level(), DegradationLevel::CachedAI);
        assert!(chain.is_degraded());

        let level = chain.degrade();
        assert_eq!(level, Some(DegradationLevel::RuleEngine));
        assert_eq!(chain.current_level(), DegradationLevel::RuleEngine);

        let level = chain.degrade();
        assert_eq!(level, Some(DegradationLevel::EmergencyStop));
        assert_eq!(chain.current_level(), DegradationLevel::EmergencyStop);
    }

    #[test]
    fn test_degrade_at_emergency_stop_returns_none() {
        let mut chain = DegradationChain::new();
        chain.degrade();
        chain.degrade();
        chain.degrade();
        // Already at EmergencyStop — cannot degrade further
        let level = chain.degrade();
        assert_eq!(level, None);
        assert_eq!(chain.current_level(), DegradationLevel::EmergencyStop);
    }

    #[test]
    fn test_reset_after_degradation() {
        let mut chain = DegradationChain::new();
        chain.degrade();
        chain.degrade();
        assert!(chain.is_degraded());

        chain.reset();
        assert_eq!(chain.current_level(), DegradationLevel::FullAI);
        assert!(!chain.is_degraded());
    }

    #[test]
    fn test_timeout_for_current_level() {
        let mut chain = DegradationChain::new();
        assert_eq!(chain.timeout_for_current(), Duration::from_millis(200));

        chain.degrade();
        assert_eq!(chain.timeout_for_current(), Duration::from_millis(50));

        chain.degrade();
        assert_eq!(chain.timeout_for_current(), Duration::from_millis(5));

        chain.degrade();
        assert_eq!(chain.timeout_for_current(), Duration::from_millis(1));
    }

    #[test]
    fn test_is_degraded_only_false_at_full_ai() {
        let mut chain = DegradationChain::new();
        assert!(!chain.is_degraded());
        chain.degrade();
        assert!(chain.is_degraded());
        chain.reset();
        assert!(!chain.is_degraded());
    }
}
