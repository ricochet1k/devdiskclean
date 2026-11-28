//! devdiskclean: context-aware cleanup of developer disk clutter.
//!
//! The binary is a thin TUI/CLI wrapper; the engine lives here so it can be
//! tested without a terminal or the real home directory.

pub mod app;
pub mod cleaners;
pub mod models;
pub mod scan;
pub mod utils;

pub use app::App;
pub use models::{Category, DiscoveryResult, RiskLevel, Target};
pub use scan::{ScanOptions, scan};
