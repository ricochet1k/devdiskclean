use std::path::Path;
use crate::models::{Category, DiscoveryResult, RiskLevel};
use crate::cleaners::{Cleaner, calculate_dir_size};
use chrono::{DateTime, Utc};

pub struct RustCleaner;

impl Cleaner for RustCleaner {
    fn name(&self) -> &str {
        "Rust Cleaner"
    }

    fn description(&self) -> &str {
        "Removes the target directory from Cargo projects."
    }

    fn probe(&self, path: &Path) -> Vec<DiscoveryResult> {
        let mut results = Vec::new();
        
        let target_dir = path.join("target");
        let cargo_toml = path.join("Cargo.toml");
        
        if target_dir.exists() && target_dir.is_dir() && cargo_toml.exists() {
            let size = calculate_dir_size(&target_dir);
            let metadata = target_dir.metadata().ok();
            let last_accessed = metadata.and_then(|m| m.accessed().ok())
                .map(|t| DateTime::<Utc>::from(t));

            let is_dirty = crate::utils::is_git_dirty(path);
            let (risk_level, risk_justification) = if is_dirty {
                (RiskLevel::Medium, "Project has uncommitted git changes.".to_string())
            } else {
                (RiskLevel::Low, "Artifacts can be rebuilt using 'cargo build'.".to_string())
            };

            results.push(DiscoveryResult {
                path: target_dir,
                size,
                last_accessed,
                category: Category::BuildArtifact,
                risk_level,
                risk_justification,
            });
        }
        
        results
    }
}
