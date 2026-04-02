//! `monocoil-edge` — Edge Runtime for Constrained Devices
//!
//! Lightweight agent runtime supporting direct function-call integration with
//! local GGUF/ONNX models. Eliminates HTTP serialization overhead (~5-10ms)
//! via direct Rust bindings, achieving ~0.01ms call overhead.
//!
//! Features:
//! - Model pre-loading at kernel boot (zero cold-start)
//! - Persistent KV cache across requests (avoids system-prompt re-prefill)
//! - Batch inference for low-priority requests
//! - Model hot-swap: replace weights without kernel restart
//! - `provider.toml` `format = "local"` support
//!
//! Dependency boundary: `monocoil-common` + `monocoil-runtime`.
//! Never depends on `monocoil-kernel`.

pub mod cache;
pub mod config;
pub mod runtime;

pub use cache::*;
pub use config::*;
pub use runtime::*;
