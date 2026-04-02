use monocoil_queue::{Envelope, KernelEvent, Priority, EventSource};
use std::collections::BinaryHeap;
use std::time::{Duration, Instant};

pub struct Scheduler {
    ready: BinaryHeap<Envelope>,
    aging_interval: Duration,
    last_aging: Instant,
}

impl Scheduler {
    pub fn new(aging_interval: Duration) -> Self {
        Self { ready: BinaryHeap::new(), aging_interval, last_aging: Instant::now() }
    }

    pub fn ingest(&mut self, event: KernelEvent, priority: Priority) {
        self.ready.push(Envelope {
            event, priority, enqueued_at: Instant::now(), deadline: None, source: EventSource::System,
        });
    }

    pub fn pick_next(&mut self) -> Option<Envelope> {
        self.apply_aging();
        self.ready.pop()
    }

    pub fn has_higher_priority_than(&self, current_score: u32) -> bool {
        self.ready.peek().map(|top| top.priority.score() > current_score).unwrap_or(false)
    }

    pub fn ready_count(&self) -> usize { self.ready.len() }

    fn apply_aging(&mut self) {
        if self.last_aging.elapsed() < self.aging_interval { return; }
        self.last_aging = Instant::now();
        let mut items: Vec<Envelope> = std::mem::take(&mut self.ready).into_vec();
        for envelope in &mut items {
            let waited_secs = envelope.enqueued_at.elapsed().as_secs();
            envelope.priority.aging = (waited_secs / self.aging_interval.as_secs()) as u16;
        }
        self.ready = BinaryHeap::from(items);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use monocoil_queue::{HeartbeatPayload, TaskSpec};
    use monocoil_common::{AgentId, ComputeRequirement, TaskId};

    fn heartbeat_event() -> KernelEvent {
        KernelEvent::Heartbeat(HeartbeatPayload { source: "test".into() })
    }

    fn task_event(name: &str) -> KernelEvent {
        KernelEvent::UserTask(TaskSpec {
            id: TaskId::new(), agent_id: AgentId(name.into()),
            input: "test".into(), compute: ComputeRequirement::default(), urgency_override: None,
        })
    }

    #[test]
    fn picks_highest_priority() {
        let mut sched = Scheduler::new(Duration::from_secs(30));
        sched.ingest(heartbeat_event(), Priority::new(50, 0));
        sched.ingest(task_event("user"), Priority::new(200, 0));
        sched.ingest(heartbeat_event(), Priority::new(50, 0));
        let top = sched.pick_next().unwrap();
        assert_eq!(top.priority.urgency, 200);
    }

    #[test]
    fn has_higher_priority_check() {
        let mut sched = Scheduler::new(Duration::from_secs(30));
        sched.ingest(task_event("urgent"), Priority::new(200, 0));
        assert!(sched.has_higher_priority_than(5000));
        assert!(!sched.has_higher_priority_than(25000));
    }

    #[test]
    fn empty_scheduler_returns_none() {
        let mut sched = Scheduler::new(Duration::from_secs(30));
        assert!(sched.pick_next().is_none());
        assert!(!sched.has_higher_priority_than(0));
    }

    #[test]
    fn ready_count_tracks_queue_size() {
        let mut sched = Scheduler::new(Duration::from_secs(30));
        assert_eq!(sched.ready_count(), 0);
        sched.ingest(heartbeat_event(), Priority::new(50, 0));
        assert_eq!(sched.ready_count(), 1);
        sched.pick_next();
        assert_eq!(sched.ready_count(), 0);
    }
}
