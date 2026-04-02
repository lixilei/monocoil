use std::time::Duration;
use tokio::sync::mpsc;

use crate::preassembled::PreassembledEvent;

/// Three-tier prioritized event bus.
///
/// Events are drained in strict tier order: Hot → Warm → Cold.
/// `tokio::select! biased` ensures that a non-empty hot channel is
/// always drained before warm, and warm before cold.
pub struct ThreeTierBus {
    hot_tx: mpsc::UnboundedSender<PreassembledEvent>,
    hot_rx: mpsc::UnboundedReceiver<PreassembledEvent>,

    warm_tx: mpsc::UnboundedSender<PreassembledEvent>,
    warm_rx: mpsc::UnboundedReceiver<PreassembledEvent>,

    cold_tx: mpsc::UnboundedSender<PreassembledEvent>,
    cold_rx: mpsc::UnboundedReceiver<PreassembledEvent>,
}

impl ThreeTierBus {
    pub fn new() -> Self {
        let (hot_tx, hot_rx) = mpsc::unbounded_channel();
        let (warm_tx, warm_rx) = mpsc::unbounded_channel();
        let (cold_tx, cold_rx) = mpsc::unbounded_channel();
        Self { hot_tx, hot_rx, warm_tx, warm_rx, cold_tx, cold_rx }
    }

    pub fn hot_sender(&self) -> mpsc::UnboundedSender<PreassembledEvent> {
        self.hot_tx.clone()
    }

    pub fn warm_sender(&self) -> mpsc::UnboundedSender<PreassembledEvent> {
        self.warm_tx.clone()
    }

    pub fn cold_sender(&self) -> mpsc::UnboundedSender<PreassembledEvent> {
        self.cold_tx.clone()
    }

    /// Receive the next event, checking hot first, then warm, then cold.
    /// Returns `None` when the timeout elapses with no event available.
    pub async fn recv_prioritized(&mut self, timeout: Duration) -> Option<PreassembledEvent> {
        tokio::select! {
            biased;

            Some(event) = self.hot_rx.recv() => Some(event),
            Some(event) = self.warm_rx.recv() => Some(event),
            Some(event) = self.cold_rx.recv() => Some(event),
            _ = tokio::time::sleep(timeout) => None,
        }
    }
}

impl Default for ThreeTierBus {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use monocoil_queue::{HeartbeatPayload, KernelEvent, Priority};

    use crate::preassembled::PreassembledEvent;
    use crate::tier::EventTier;

    fn heartbeat(source: &str) -> KernelEvent {
        KernelEvent::Heartbeat(HeartbeatPayload { source: source.into() })
    }

    #[tokio::test]
    async fn hot_received_before_warm() {
        let mut bus = ThreeTierBus::new();
        // Send warm first, then hot — hot must come out first.
        bus.warm_sender()
            .send(PreassembledEvent::warm(heartbeat("warm"), Priority::new(200, 0)))
            .unwrap();
        bus.hot_sender()
            .send(PreassembledEvent::hot(heartbeat("hot"), Priority::new(50, 0)))
            .unwrap();

        let first = bus.recv_prioritized(Duration::from_secs(1)).await.unwrap();
        assert_eq!(first.tier, EventTier::Hot);

        let second = bus.recv_prioritized(Duration::from_secs(1)).await.unwrap();
        assert_eq!(second.tier, EventTier::Warm);
    }

    #[tokio::test]
    async fn warm_received_before_cold() {
        let mut bus = ThreeTierBus::new();
        bus.cold_sender()
            .send(PreassembledEvent::cold(heartbeat("cold")))
            .unwrap();
        bus.warm_sender()
            .send(PreassembledEvent::warm(heartbeat("warm"), Priority::new(10, 0)))
            .unwrap();

        let first = bus.recv_prioritized(Duration::from_secs(1)).await.unwrap();
        assert_eq!(first.tier, EventTier::Warm);

        let second = bus.recv_prioritized(Duration::from_secs(1)).await.unwrap();
        assert_eq!(second.tier, EventTier::Cold);
    }

    #[tokio::test]
    async fn hot_received_before_cold() {
        let mut bus = ThreeTierBus::new();
        bus.cold_sender()
            .send(PreassembledEvent::cold(heartbeat("cold")))
            .unwrap();
        bus.hot_sender()
            .send(PreassembledEvent::hot(heartbeat("hot"), Priority::new(255, 0)))
            .unwrap();

        let first = bus.recv_prioritized(Duration::from_secs(1)).await.unwrap();
        assert_eq!(first.tier, EventTier::Hot);
    }

    #[tokio::test]
    async fn timeout_returns_none() {
        let mut bus = ThreeTierBus::new();
        let result = bus.recv_prioritized(Duration::from_millis(20)).await;
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn multiple_hot_events_all_drained_first() {
        let mut bus = ThreeTierBus::new();
        // 2 warm, then 2 hot
        bus.warm_sender()
            .send(PreassembledEvent::warm(heartbeat("w1"), Priority::new(200, 0)))
            .unwrap();
        bus.warm_sender()
            .send(PreassembledEvent::warm(heartbeat("w2"), Priority::new(200, 0)))
            .unwrap();
        bus.hot_sender()
            .send(PreassembledEvent::hot(heartbeat("h1"), Priority::new(10, 0)))
            .unwrap();
        bus.hot_sender()
            .send(PreassembledEvent::hot(heartbeat("h2"), Priority::new(10, 0)))
            .unwrap();

        let e1 = bus.recv_prioritized(Duration::from_secs(1)).await.unwrap();
        let e2 = bus.recv_prioritized(Duration::from_secs(1)).await.unwrap();
        assert_eq!(e1.tier, EventTier::Hot);
        assert_eq!(e2.tier, EventTier::Hot);

        let e3 = bus.recv_prioritized(Duration::from_secs(1)).await.unwrap();
        assert_eq!(e3.tier, EventTier::Warm);
    }

    #[tokio::test]
    async fn prebuilt_context_survives_round_trip() {
        use crate::preassembled::PrebuiltContext;

        let mut bus = ThreeTierBus::new();
        let ctx = PrebuiltContext {
            system_prompt: "navigate safely".into(),
            memory_entries: vec!["obstacle at 3m".into()],
            tool_names: vec!["brake".into(), "steer".into()],
        };
        bus.warm_sender()
            .send(PreassembledEvent::warm_with_context(
                heartbeat("nav"),
                Priority::new(150, 0),
                ctx,
            ))
            .unwrap();

        let ev = bus.recv_prioritized(Duration::from_secs(1)).await.unwrap();
        let ctx = ev.context.unwrap();
        assert_eq!(ctx.system_prompt, "navigate safely");
        assert_eq!(ctx.memory_entries, vec!["obstacle at 3m"]);
        assert_eq!(ctx.tool_names, vec!["brake", "steer"]);
    }
}
