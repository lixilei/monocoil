//! `monocoil-safety` — Safety-Critical Scheduling and Emergency Kernel
//!
//! Provides worst-case response time (WCRT) bounded scheduling and a four-level
//! fail-safe degradation chain for safety-critical environments (autonomous
//! driving, robotics).
//!
//! Degradation chain:
//! - Level 0: Full AI (LLM reasoning) — normal operation
//! - Level 1: Cached AI (previous similar decision) — model timeout
//! - Level 2: Rule engine (deterministic rules) — cache miss
//! - Level 3: Emergency stop (hardware failsafe) — rule engine failure
//!
//! WCRT target: ≤200ms on the emergency kernel path (LLM path),
//! ≤1ms on the rule engine path.
//!
//! Safety target: ISO 26262 ASIL-B / IEC 61508 SIL-2.
//! No `.unwrap()` or `.expect()` in any safety-critical path.
//!
//! Dependency boundary: `monocoil-common` + `monocoil-bus` + `monocoil-kernel`.
//! This is the only non-kernel/binary crate permitted to depend on `monocoil-kernel`.

pub mod context;
pub mod degradation;
pub mod monitor;
pub mod wcrt;

pub use context::*;
pub use degradation::*;
pub use monitor::*;
pub use wcrt::*;
