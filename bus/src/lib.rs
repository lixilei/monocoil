//! `monocoil-bus` — Three-Tier Real-Time Event Bus
//!
//! Provides typed pub/sub event routing across three latency tiers:
//! - **Hot** (in-memory, <1ms): safety-critical events such as collision alerts
//! - **Warm** (in-memory + file shadow, <10ms): normal operational events
//! - **Cold** (file directory watch, <1s): background events (heartbeats, GC)
//!
//! Event producers pre-assemble context before writing to the bus, eliminating
//! context assembly from the kernel's critical path (analogous to DMA).
//!
//! Dependency boundary: `monocoil-common` + `monocoil-queue` only.
//! Never depends on `monocoil-kernel` or `monocoil-runtime`.

pub mod tier;
pub mod preassembled;
pub mod event_bus;

pub use tier::*;
pub use preassembled::*;
pub use event_bus::*;
