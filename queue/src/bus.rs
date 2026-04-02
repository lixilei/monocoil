use tokio::sync::mpsc;
use tokio::time::{timeout, Duration};
use crate::event::KernelEvent;

pub struct MessageBus {
    tx: mpsc::UnboundedSender<KernelEvent>,
    rx: mpsc::UnboundedReceiver<KernelEvent>,
}

#[derive(Debug)]
pub struct RecvTimeout;

impl MessageBus {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        Self { tx, rx }
    }

    pub fn sender(&self) -> mpsc::UnboundedSender<KernelEvent> {
        self.tx.clone()
    }

    pub async fn recv_timeout(&mut self, dur: Duration) -> std::result::Result<KernelEvent, RecvTimeout> {
        match timeout(dur, self.rx.recv()).await {
            Ok(Some(event)) => Ok(event),
            Ok(None) => Err(RecvTimeout),
            Err(_) => Err(RecvTimeout),
        }
    }

    pub fn try_recv(&mut self) -> Option<KernelEvent> {
        self.rx.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::HeartbeatPayload;

    #[tokio::test]
    async fn send_and_receive() {
        let mut bus = MessageBus::new();
        let tx = bus.sender();
        tx.send(KernelEvent::Heartbeat(HeartbeatPayload { source: "test".into() })).unwrap();
        let event = bus.recv_timeout(Duration::from_secs(1)).await;
        assert!(event.is_ok());
        assert!(matches!(event.unwrap(), KernelEvent::Heartbeat(_)));
    }

    #[tokio::test]
    async fn timeout_on_empty_bus() {
        let mut bus = MessageBus::new();
        let result = bus.recv_timeout(Duration::from_millis(50)).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn multiple_senders() {
        let mut bus = MessageBus::new();
        let tx1 = bus.sender();
        let tx2 = bus.sender();
        tx1.send(KernelEvent::Heartbeat(HeartbeatPayload { source: "s1".into() })).unwrap();
        tx2.send(KernelEvent::Heartbeat(HeartbeatPayload { source: "s2".into() })).unwrap();
        let e1 = bus.recv_timeout(Duration::from_secs(1)).await.unwrap();
        let e2 = bus.recv_timeout(Duration::from_secs(1)).await.unwrap();
        assert!(matches!(e1, KernelEvent::Heartbeat(_)));
        assert!(matches!(e2, KernelEvent::Heartbeat(_)));
    }
}
