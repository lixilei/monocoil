//! `monocoil-memory-store` — Hierarchical Agent Memory
//!
//! Persistent vector + episodic memory store with three ownership dimensions:
//! - **Ownership**: shared, agent-private, user-private
//! - **Temporality**: working (seconds), short-term (days), long-term (permanent)
//! - **Sensitivity**: public, restricted, private, encrypted
//!
//! Memory access is filtered by calling agent identity at context-assembly time.
//! Semantic distillation compresses episodic memory into entity-relation triples
//! at ~10:1 ratio with minimal semantic loss.
//!
//! Dependency boundary: `monocoil-common` only.
//! Never depends on `monocoil-kernel`, `monocoil-runtime`, or any other crate.

pub mod entry;
pub mod index;
pub mod store;
pub mod visibility;

pub use entry::*;
pub use index::*;
pub use store::*;
pub use visibility::*;
