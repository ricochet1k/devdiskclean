use std::path::Path;
use crate::models::{Category, DiscoveryResult, RiskLevel};
use crate::cleaners::{Cleaner, calculate_dir_size};
use chrono::{DateTime, Utc};

pub struct NodeCleaner;

impl Cleaner for NodeCleaner {
    fn name(&self) -> &str {
        "Node.js Cleaner"
    }

    fn description(&self) -> &str {
        "Removes node_modules directories from projects."
    }

    fn probe(&self, path: &Path) -> Vec<DiscoveryResult> {
        let mut results = Vec::new();
        
        let node_modules = path.join("node_modules");
        let package_json = path.join("package.json");
        
        if node_modules.exists() && node_modules.is_dir() && package_json.exists() {
            let size = calculate_dir_size(&node_modules);
            let metadata = node_modules.metadata().ok();
            let last_accessed = metadata.and_then(|m| m.accessed().ok())
                .map(|t| DateTime::<Utc>::from(t));

            let is_dirty = crate::utils::is_git_dirty(path);
            let (risk_level, risk_justification) = if is_dirty {
                (RiskLevel::Medium, "Project has uncommitted git changes.".to_string())
            } else {
                (RiskLevel::Low, "Safe to delete; 'npm install' can restore it.".to_string())
            };

            results.push(DiscoveryResult {
                path: node_modules,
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
