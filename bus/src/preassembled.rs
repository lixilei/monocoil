use monocoil_queue::{KernelEvent, Priority};
use std::time::Instant;

use crate::tier::EventTier;

/// Context pre-built by the event producer (DMA pattern).
#[derive(Debug, Clone)]
pub struct PrebuiltContext {
    pub system_prompt: String,
    pub memory_entries: Vec<String>,
    pub tool_names: Vec<String>,
}

/// Event with pre-assembled context.
#[derive(Debug)]
pub struct PreassembledEvent {
    pub event: KernelEvent,
    pub tier: EventTier,
    pub priority: Priority,
    pub timestamp: Instant,
    pub context: Option<PrebuiltContext>,
}

impl PreassembledEvent {
    /// Safety-critical hot event with the given priority.
    pub fn hot(event: KernelEvent, priority: Priority) -> Self {
        Self {
            event,
            tier: EventTier::Hot,
            priority,
            timestamp: Instant::now(),
            context: None,
        }
    }

    /// Normal warm event with the given priority.
    pub fn warm(event: KernelEvent, priority: Priority) -> Self {
        Self {
            event,
            tier: EventTier::Warm,
            priority,
            timestamp: Instant::now(),
            context: None,
        }
    }

    /// Warm event with pre-assembled context attached.
    pub fn warm_with_context(event: KernelEvent, priority: Priority, ctx: PrebuiltContext) -> Self {
        Self {
            event,
            tier: EventTier::Warm,
            priority,
            timestamp: Instant::now(),
            context: Some(ctx),
        }
    }

    /// Background cold event (minimum priority).
    pub fn cold(event: KernelEvent) -> Self {
        Self {
            event,
            tier: EventTier::Cold,
            priority: Priority::new(0, 0),
            timestamp: Instant::now(),
            context: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use monocoil_queue::{HeartbeatPayload, KernelEvent};

    fn heartbeat() -> KernelEvent {
        KernelEvent::Heartbeat(HeartbeatPayload { source: "test".into() })
    }

    #[test]
    fn hot_constructor_sets_tier() {
        let ev = PreassembledEvent::hot(heartbeat(), Priority::new(200, 0));
        assert_eq!(ev.tier, EventTier::Hot);
        assert!(ev.context.is_none());
    }

    #[test]
    fn warm_constructor_sets_tier() {
        let ev = PreassembledEvent::warm(heartbeat(), Priority::new(100, 0));
        assert_eq!(ev.tier, EventTier::Warm);
        assert!(ev.context.is_none());
    }

    #[test]
    fn warm_with_context_attaches_context() {
        let ctx = PrebuiltContext {
            system_prompt: "you are a robot".into(),
            memory_entries: vec!["mem1".into()],
            tool_names: vec!["tool_a".into()],
        };
        let ev = PreassembledEvent::warm_with_context(heartbeat(), Priority::new(100, 0), ctx);
        assert_eq!(ev.tier, EventTier::Warm);
        let ctx = ev.context.unwrap();
        assert_eq!(ctx.system_prompt, "you are a robot");
        assert_eq!(ctx.memory_entries, vec!["mem1"]);
        assert_eq!(ctx.tool_names, vec!["tool_a"]);
    }

    #[test]
    fn cold_constructor_sets_tier_and_zero_priority() {
        let ev = PreassembledEvent::cold(heartbeat());
        assert_eq!(ev.tier, EventTier::Cold);
        assert_eq!(ev.priority.score(), 0);
        assert!(ev.context.is_none());
    }
}
