//! devdiskclean: context-aware cleanup of developer disk clutter.
//!
//! The binary is a thin TUI/CLI wrapper; the engine lives here so it can be
//! tested without a terminal or the real home directory.

pub mod app;
pub mod cleaners;
pub mod input;
pub mod models;
pub mod output;
pub mod scan;
pub mod utils;

pub use app::{App, Effect};
pub use input::{Mode, action_for};
pub use models::{Category, DiscoveryResult, RiskLevel, SizeBasis, Target};
pub use output::{Action, DeletionSummary, Report};
pub use scan::{ScanOptions, scan};
