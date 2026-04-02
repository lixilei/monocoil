use crate::{DegradationChain, DegradationLevel, SafetyContext, WcrtTracker};
use std::time::Duration;

/// Top-level safety monitor — orchestrates degradation and WCRT tracking.
///
/// Ties together the degradation chain, WCRT tracker, and safety context.
/// Auto-degrades when consecutive timeouts exceed `timeout_threshold`, and
/// auto-recovers when sustained fast responses are observed.
pub struct SafetyMonitor {
    pub chain: DegradationChain,
    pub wcrt: WcrtTracker,
    pub context: SafetyContext,
    /// Number of consecutive timeouts (triggers degradation when threshold hit).
    consecutive_timeouts: u32,
    /// Number of consecutive timeouts before auto-degrading.
    timeout_threshold: u32,
}

impl SafetyMonitor {
    pub fn new(wcrt_budget: Duration) -> Self {
        Self {
            chain: DegradationChain::new(),
            wcrt: WcrtTracker::new(wcrt_budget),
            context: SafetyContext::new(),
            consecutive_timeouts: 0,
            timeout_threshold: 3,
        }
    }

    /// Record a successful response within the time budget.
    ///
    /// Resets the consecutive-timeout counter. If the system was degraded and
    /// response time is comfortably below budget (< 50%), attempts recovery to
    /// full AI.
    pub fn record_success(&mut self, duration: Duration) {
        self.wcrt.record(duration);
        self.consecutive_timeouts = 0;
        // Auto-recover only when sustained performance is well within budget.
        if self.chain.is_degraded() && duration < self.wcrt.budget() / 2 {
            self.chain.reset();
        }
    }

    /// Record a timeout — may trigger degradation after `timeout_threshold`
    /// consecutive timeouts.
    pub fn record_timeout(&mut self) {
        self.consecutive_timeouts = self.consecutive_timeouts.saturating_add(1);
        if self.consecutive_timeouts >= self.timeout_threshold {
            self.chain.degrade();
            self.consecutive_timeouts = 0;
        }
    }

    pub fn current_level(&self) -> DegradationLevel {
        self.chain.current_level()
    }

    /// Returns `true` if the worst-case observed latency is within the WCRT
    /// budget (i.e., the system is considered safe from a timing perspective).
    pub fn is_safe(&self) -> bool {
        self.wcrt.is_within_budget()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget() -> Duration {
        Duration::from_millis(200)
    }

    #[test]
    fn test_initial_state() {
        let monitor = SafetyMonitor::new(budget());
        assert_eq!(monitor.current_level(), DegradationLevel::FullAI);
        assert!(monitor.is_safe());
    }

    #[test]
    fn test_record_success_updates_wcrt() {
        let mut monitor = SafetyMonitor::new(budget());
        monitor.record_success(Duration::from_millis(100));
        assert_eq!(monitor.wcrt.worst_case(), Duration::from_millis(100));
        assert!(monitor.is_safe());
    }

    #[test]
    fn test_record_timeout_triggers_degradation_at_threshold() {
        let mut monitor = SafetyMonitor::new(budget());
        // threshold is 3 — two timeouts should not degrade
        monitor.record_timeout();
        monitor.record_timeout();
        assert_eq!(monitor.current_level(), DegradationLevel::FullAI);
        // third timeout crosses threshold
        monitor.record_timeout();
        assert_eq!(monitor.current_level(), DegradationLevel::CachedAI);
    }

    #[test]
    fn test_record_timeout_counter_resets_after_degradation() {
        let mut monitor = SafetyMonitor::new(budget());
        monitor.record_timeout();
        monitor.record_timeout();
        monitor.record_timeout(); // degrades + resets counter
        // One more round of 3 timeouts should degrade again
        monitor.record_timeout();
        monitor.record_timeout();
        monitor.record_timeout();
        assert_eq!(monitor.current_level(), DegradationLevel::RuleEngine);
    }

    #[test]
    fn test_record_success_resets_timeout_counter() {
        let mut monitor = SafetyMonitor::new(budget());
        monitor.record_timeout();
        monitor.record_timeout();
        // success resets the counter
        monitor.record_success(Duration::from_millis(10));
        // two more timeouts should not degrade (counter was reset)
        monitor.record_timeout();
        monitor.record_timeout();
        assert_eq!(monitor.current_level(), DegradationLevel::FullAI);
    }

    #[test]
    fn test_auto_recovery_when_fast_responses() {
        let mut monitor = SafetyMonitor::new(budget());
        // Degrade to CachedAI
        monitor.record_timeout();
        monitor.record_timeout();
        monitor.record_timeout();
        assert_eq!(monitor.current_level(), DegradationLevel::CachedAI);
        // Fast response (< budget/2 = 100ms) triggers recovery
        monitor.record_success(Duration::from_millis(50));
        assert_eq!(monitor.current_level(), DegradationLevel::FullAI);
    }

    #[test]
    fn test_no_auto_recovery_when_slow_response() {
        let mut monitor = SafetyMonitor::new(budget());
        // Degrade
        monitor.record_timeout();
        monitor.record_timeout();
        monitor.record_timeout();
        assert_eq!(monitor.current_level(), DegradationLevel::CachedAI);
        // Response is >= budget/2 — no recovery
        monitor.record_success(Duration::from_millis(120));
        assert_eq!(monitor.current_level(), DegradationLevel::CachedAI);
    }

    #[test]
    fn test_is_safe_false_when_wcrt_exceeded() {
        let mut monitor = SafetyMonitor::new(budget());
        monitor.record_success(Duration::from_millis(201));
        assert!(!monitor.is_safe());
    }

    #[test]
    fn test_degrade_through_all_levels_via_timeouts() {
        let mut monitor = SafetyMonitor::new(budget());
        for _ in 0..3 {
            monitor.record_timeout();
        }
        assert_eq!(monitor.current_level(), DegradationLevel::CachedAI);
        for _ in 0..3 {
            monitor.record_timeout();
        }
        assert_eq!(monitor.current_level(), DegradationLevel::RuleEngine);
        for _ in 0..3 {
            monitor.record_timeout();
        }
        assert_eq!(monitor.current_level(), DegradationLevel::EmergencyStop);
    }
}
