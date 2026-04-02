use monocoil_common::ResourceUsage;
use std::sync::atomic::{AtomicU64, Ordering};

pub struct KernelMetrics {
    pub tasks_submitted: AtomicU64,
    pub tasks_completed: AtomicU64,
    pub tasks_failed: AtomicU64,
    pub preemptions: AtomicU64,
    pub idle_cycles: AtomicU64,
    pub total_tokens: AtomicU64,
    pub total_cost_microdollars: AtomicU64,
}

impl KernelMetrics {
    pub fn new() -> Self {
        Self {
            tasks_submitted: AtomicU64::new(0),
            tasks_completed: AtomicU64::new(0),
            tasks_failed: AtomicU64::new(0),
            preemptions: AtomicU64::new(0),
            idle_cycles: AtomicU64::new(0),
            total_tokens: AtomicU64::new(0),
            total_cost_microdollars: AtomicU64::new(0),
        }
    }

    pub fn record_submit(&self) { self.tasks_submitted.fetch_add(1, Ordering::Relaxed); }
    pub fn record_complete(&self) { self.tasks_completed.fetch_add(1, Ordering::Relaxed); }
    pub fn record_fail(&self) { self.tasks_failed.fetch_add(1, Ordering::Relaxed); }
    pub fn record_preemption(&self) { self.preemptions.fetch_add(1, Ordering::Relaxed); }
    pub fn record_idle(&self) { self.idle_cycles.fetch_add(1, Ordering::Relaxed); }

    pub fn record_usage(&self, usage: &ResourceUsage) {
        self.total_tokens.fetch_add(usage.total_tokens(), Ordering::Relaxed);
        self.total_cost_microdollars.fetch_add(usage.cost_microdollars, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> MetricsSnapshot {
        MetricsSnapshot {
            tasks_submitted: self.tasks_submitted.load(Ordering::Relaxed),
            tasks_completed: self.tasks_completed.load(Ordering::Relaxed),
            tasks_failed: self.tasks_failed.load(Ordering::Relaxed),
            preemptions: self.preemptions.load(Ordering::Relaxed),
            idle_cycles: self.idle_cycles.load(Ordering::Relaxed),
            total_tokens: self.total_tokens.load(Ordering::Relaxed),
            total_cost_microdollars: self.total_cost_microdollars.load(Ordering::Relaxed),
        }
    }
}

#[derive(Debug, Clone)]
pub struct MetricsSnapshot {
    pub tasks_submitted: u64,
    pub tasks_completed: u64,
    pub tasks_failed: u64,
    pub preemptions: u64,
    pub idle_cycles: u64,
    pub total_tokens: u64,
    pub total_cost_microdollars: u64,
}
