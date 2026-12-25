//! One folder per feature. Each exposes `router()` and `types`, and `ops` when other features
//! or jobs need its operations. Its `db` and handlers stay private.
//!
//! Dependencies between features point one way, and each feature's `mod.rs` lists its own.
//! Today: orders → widgets. A feature never imports one that depends on it; when two features
//! need each other, the shared part belongs in a third.

pub mod orders;
pub mod widgets;
