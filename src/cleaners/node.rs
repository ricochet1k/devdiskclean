use std::path::Path;
use crate::models::{Category, DiscoveryResult, RiskLevel};
use crate::cleaners::{Cleaner, calculate_dir_size, find_root_indices};
use chrono::{DateTime, Utc};
use ratatui::text::Line;

pub struct NodeCleaner;

impl Cleaner for NodeCleaner {
    fn id(&self) -> &str { "node" }
    fn name(&self) -> &str { "Node.js Cleaner" }
    fn description(&self) -> &str { "Removes node_modules directories from projects." }

    fn triggers(&self) -> &[&str] {
        &["package.json", "node_modules"]
    }

    fn on_trigger(&self, parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        let mut results = Vec::new();
        let node_modules = parent.join("node_modules");
        let package_json = parent.join("package.json");
        
        if node_modules.exists() && node_modules.is_dir() && package_json.exists() {
            let size = calculate_dir_size(&node_modules);
            let metadata = node_modules.metadata().ok();
            let last_accessed = metadata.and_then(|m| m.accessed().ok())
                .map(|t| DateTime::<Utc>::from(t));

            let is_dirty = crate::utils::is_git_dirty(parent);
            let (risk_level, risk_justification) = if is_dirty {
                (RiskLevel::Medium, "Project has uncommitted git changes.".to_string())
            } else {
                (RiskLevel::Low, "Safe to delete; 'npm install' can restore it.".to_string())
            };

            let (repo_root_index, project_root_index) = find_root_indices(&node_modules, parent);

            results.push(DiscoveryResult {
                id: node_modules.to_string_lossy().to_string(),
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
