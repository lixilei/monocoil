use std::time::Instant;

#[derive(Debug, Clone)]
pub struct Priority {
    pub urgency: u8,
    pub weight: u8,
    pub aging: u16,
}

impl Priority {
    pub fn new(urgency: u8, weight: u8) -> Self {
        Self { urgency, weight, aging: 0 }
    }

    pub fn score(&self) -> u32 {
        (self.urgency as u32 * 100)
            + (self.weight as u32 * 10)
            + (self.aging as u32)
    }
}

impl PartialEq for Priority {
    fn eq(&self, other: &Self) -> bool { self.score() == other.score() }
}
impl Eq for Priority {}
impl PartialOrd for Priority {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(other)) }
}
impl Ord for Priority {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering { self.score().cmp(&other.score()) }
}

pub struct Envelope {
    pub event: super::event::KernelEvent,
    pub priority: Priority,
    pub enqueued_at: Instant,
    pub deadline: Option<Instant>,
    pub source: super::event::EventSource,
}

impl PartialEq for Envelope { fn eq(&self, other: &Self) -> bool { self.priority == other.priority } }
impl Eq for Envelope {}
impl PartialOrd for Envelope { fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(other)) } }
impl Ord for Envelope { fn cmp(&self, other: &Self) -> std::cmp::Ordering { self.priority.cmp(&other.priority) } }

pub struct PriorityDefaults {
    pub user_interactive: u8,
    pub user_background: u8,
    pub external_message: u8,
    pub agent_ipc: u8,
    pub heartbeat: u8,
    pub housekeeping: u8,
}

impl Default for PriorityDefaults {
    fn default() -> Self {
        Self {
            user_interactive: 200,
            user_background: 150,
            external_message: 120,
            agent_ipc: 100,
            heartbeat: 50,
            housekeeping: 10,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_score_calculation() {
        let p = Priority { urgency: 200, weight: 10, aging: 5 };
        assert_eq!(p.score(), 20105);
    }

    #[test]
    fn higher_urgency_wins() {
        let user = Priority::new(200, 0);
        let heartbeat = Priority::new(50, 0);
        assert!(user > heartbeat);
    }

    #[test]
    fn aging_can_overtake_weight() {
        let mut old_task = Priority { urgency: 50, weight: 0, aging: 0 };
        let new_task = Priority::new(50, 5);
        old_task.aging = 51;
        assert!(old_task > new_task);
    }

    #[test]
    fn default_urgencies_ordered() {
        let d = PriorityDefaults::default();
        assert!(d.user_interactive > d.user_background);
        assert!(d.user_background > d.external_message);
        assert!(d.external_message > d.agent_ipc);
        assert!(d.agent_ipc > d.heartbeat);
        assert!(d.heartbeat > d.housekeeping);
    }
}
