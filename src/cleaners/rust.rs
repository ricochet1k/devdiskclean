use std::path::Path;
use crate::models::{Category, DiscoveryResult, RiskLevel};
use crate::cleaners::{Cleaner, calculate_dir_size, find_root_indices};
use chrono::{DateTime, Utc};
use ratatui::text::Line;

pub struct RustCleaner;

impl Cleaner for RustCleaner {
    fn id(&self) -> &str { "rust" }
    fn name(&self) -> &str { "Rust Cleaner" }
    fn description(&self) -> &str { "Removes the target directory from Cargo projects." }

    fn triggers(&self) -> &[&str] {
        &["Cargo.toml", "target"]
    }

    fn on_trigger(&self, parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        let mut results = Vec::new();
        let target_dir = parent.join("target");
        let cargo_toml = parent.join("Cargo.toml");
        
        if target_dir.exists() && target_dir.is_dir() && cargo_toml.exists() {
            let size = calculate_dir_size(&target_dir);
            let metadata = target_dir.metadata().ok();
            let last_accessed = metadata.and_then(|m| m.accessed().ok())
                .map(|t| DateTime::<Utc>::from(t));

            let is_dirty = crate::utils::is_git_dirty(parent);
            let (risk_level, risk_justification) = if is_dirty {
                (RiskLevel::Medium, "Project has uncommitted git changes.".to_string())
            } else {
                (RiskLevel::Low, "Artifacts can be rebuilt using 'cargo build'.".to_string())
            };

            let (repo_root_index, project_root_index) = find_root_indices(&target_dir, parent);

            results.push(DiscoveryResult {
                id: target_dir.to_string_lossy().to_string(),
                size,
                last_accessed,
                category: Category::BuildArtifact,
                risk_level,
                risk_justification,
                cleaner_id: self.id().to_string(),
                repo_root_index,
                project_root_index,
            });
        }
        results
    }

    fn format_location<'a>(&self, result: &'a DiscoveryResult) -> Line<'a> {
        crate::cleaners::format_standard_path(&result.id, result.repo_root_index, result.project_root_index)
    }

}
