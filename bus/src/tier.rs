/// Event tier determines routing through the bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EventTier {
    /// Hot: < 1ms, in-memory only, safety-critical
    Hot,
    /// Warm: < 10ms, in-memory + file shadow, normal operations
    Warm,
    /// Cold: < 1s, file-based, background/audit
    Cold,
}
