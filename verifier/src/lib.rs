//! `monocoil-verifier` — System 2 Deterministic Verification Layer
//!
//! All LLM-proposed actions pass through this rule engine before execution.
//! Provides composable, non-bypassable safety enforcement as a system primitive.
//!
//! Core trait:
//! ```text
//! VerificationRule::verify(action, context) -> Verdict
//! ```
//!
//! Verdict variants: Allow, Deny(reason), Modify(action), Escalate(type)
//!
//! Every `Verdict::Deny` includes a human-readable reason string.
//!
//! Built-in rules: tool allowlist, cost limit, PII/credential detection,
//! idempotency check, rate limiting.
//!
//! Safety target: ISO 26262 ASIL-B / IEC 61508 SIL-2.
//! No `.unwrap()` or `.expect()` in any verification path.
//!
//! Dependency boundary: `monocoil-common` + `monocoil-tools`.
//! Never depends on `monocoil-kernel` or `monocoil-runtime`.

pub mod rule;
pub mod engine;
pub mod builtin;

pub use rule::*;
pub use engine::*;
