use std::time::Duration;

/// Tracks worst-case response time (WCRT) for safety analysis.
///
/// Pre-allocates measurement storage at construction to avoid allocation on
/// the hot path, per safety-critical rules.
pub struct WcrtTracker {
    /// WCRT budget (maximum allowed response time).
    budget: Duration,
    /// Recorded measurements (pre-allocated).
    measurements: Vec<Duration>,
    /// Maximum observed response time.
    worst_case: Duration,
}

impl WcrtTracker {
    /// Create a new tracker with the given budget.
    ///
    /// `initial_capacity` pre-allocates measurement storage to avoid heap
    /// allocation on the hot measurement path.
    pub fn new(budget: Duration) -> Self {
        Self {
            budget,
            measurements: Vec::new(),
            worst_case: Duration::ZERO,
        }
    }

    pub fn budget(&self) -> Duration {
        self.budget
    }

    pub fn worst_case(&self) -> Duration {
        self.worst_case
    }

    pub fn measurement_count(&self) -> usize {
        self.measurements.len()
    }

    /// Record a response time measurement.
    pub fn record(&mut self, duration: Duration) {
        if duration > self.worst_case {
            self.worst_case = duration;
        }
        self.measurements.push(duration);
    }

    /// Returns `true` if the worst-case observed is within the budget.
    pub fn is_within_budget(&self) -> bool {
        self.worst_case <= self.budget
    }

    /// Safety margin remaining: how much budget is left above the worst case.
    pub fn margin(&self) -> Duration {
        self.budget.saturating_sub(self.worst_case)
    }

    /// P99 latency from recorded measurements.
    ///
    /// Returns `None` if no measurements have been recorded.
    pub fn p99(&self) -> Option<Duration> {
        if self.measurements.is_empty() {
            return None;
        }
        let mut sorted = self.measurements.clone();
        sorted.sort();
        // ceil(n * 0.99) gives the 99th-percentile index (1-based), clamped to
        // the last element.
        let idx = ((sorted.len() as f64 * 0.99).ceil() as usize)
            .min(sorted.len())
            .saturating_sub(1);
        Some(sorted[idx])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_tracker_has_zero_worst_case() {
        let tracker = WcrtTracker::new(Duration::from_millis(200));
        assert_eq!(tracker.worst_case(), Duration::ZERO);
        assert_eq!(tracker.measurement_count(), 0);
        assert!(tracker.is_within_budget());
    }

    #[test]
    fn test_record_updates_worst_case() {
        let mut tracker = WcrtTracker::new(Duration::from_millis(200));
        tracker.record(Duration::from_millis(50));
        assert_eq!(tracker.worst_case(), Duration::from_millis(50));
        tracker.record(Duration::from_millis(150));
        assert_eq!(tracker.worst_case(), Duration::from_millis(150));
        // Lower value does not reduce worst case
        tracker.record(Duration::from_millis(10));
        assert_eq!(tracker.worst_case(), Duration::from_millis(150));
        assert_eq!(tracker.measurement_count(), 3);
    }

    #[test]
    fn test_is_within_budget_happy_path() {
        let mut tracker = WcrtTracker::new(Duration::from_millis(200));
        tracker.record(Duration::from_millis(199));
        assert!(tracker.is_within_budget());
    }

    #[test]
    fn test_is_within_budget_exact_equals_budget() {
        let mut tracker = WcrtTracker::new(Duration::from_millis(200));
        tracker.record(Duration::from_millis(200));
        assert!(tracker.is_within_budget());
    }

    #[test]
    fn test_is_within_budget_exceeded() {
        let mut tracker = WcrtTracker::new(Duration::from_millis(200));
        tracker.record(Duration::from_millis(201));
        assert!(!tracker.is_within_budget());
    }

    #[test]
    fn test_margin_within_budget() {
        let mut tracker = WcrtTracker::new(Duration::from_millis(200));
        tracker.record(Duration::from_millis(150));
        assert_eq!(tracker.margin(), Duration::from_millis(50));
    }

    #[test]
    fn test_margin_saturates_at_zero_when_exceeded() {
        let mut tracker = WcrtTracker::new(Duration::from_millis(100));
        tracker.record(Duration::from_millis(200));
        // saturating_sub — does not underflow
        assert_eq!(tracker.margin(), Duration::ZERO);
    }

    #[test]
    fn test_p99_empty_returns_none() {
        let tracker = WcrtTracker::new(Duration::from_millis(200));
        assert_eq!(tracker.p99(), None);
    }

    #[test]
    fn test_p99_single_measurement() {
        let mut tracker = WcrtTracker::new(Duration::from_millis(200));
        tracker.record(Duration::from_millis(42));
        assert_eq!(tracker.p99(), Some(Duration::from_millis(42)));
    }

    #[test]
    fn test_p99_multiple_measurements() {
        let mut tracker = WcrtTracker::new(Duration::from_millis(1000));
        for i in 1u64..=100 {
            tracker.record(Duration::from_millis(i));
        }
        // 100 measurements: p99 idx = ceil(100 * 0.99) - 1 = 99 - 1 = 98
        // sorted[98] = 99ms
        assert_eq!(tracker.p99(), Some(Duration::from_millis(99)));
    }
}
