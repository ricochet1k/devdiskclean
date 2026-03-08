use std::path::Path;
use crate::models::{Category, DiscoveryResult, RiskLevel};
use crate::cleaners::{Cleaner, calculate_dir_size, find_root_indices, format_standard_path};
use chrono::{DateTime, Utc};
use home::home_dir;
use ratatui::text::Line;

pub struct CocoaPodsCleaner;

impl Cleaner for CocoaPodsCleaner {
    fn id(&self) -> &str { "cocoapods" }
    fn name(&self) -> &str { "CocoaPods Cleaner" }
    fn description(&self) -> &str { "Cleans global CocoaPods specs and project Pods directories." }

    fn triggers(&self) -> &[&str] {
        &["Podfile", "Pods"]
    }

    fn on_trigger(&self, parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        let mut results = Vec::new();
        let pods_dir = parent.join("Pods");
        let podfile = parent.join("Podfile");
        
        if pods_dir.exists() && pods_dir.is_dir() && podfile.exists() {
            let size = calculate_dir_size(&pods_dir);
            let metadata = pods_dir.metadata().ok();
            let last_accessed = metadata.and_then(|m| m.accessed().ok())
                .map(|t| DateTime::<Utc>::from(t));

            let is_dirty = crate::utils::is_git_dirty(parent);
            let (risk_level, risk_justification) = if is_dirty {
                (RiskLevel::Medium, "Project has uncommitted git changes.".to_string())
            } else {
                (RiskLevel::Low, "Pods can be restored via 'pod install'.".to_string())
            };

            let (repo_root_index, project_root_index) = find_root_indices(&pods_dir, parent);

            results.push(DiscoveryResult {
                id: pods_dir.to_string_lossy().to_string(),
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

    fn global_discovery(&self) -> Vec<DiscoveryResult> {
        let mut results = Vec::new();
        let home = match home_dir() {
            Some(h) => h,
            None => return results,
        };

        let repo_cache = home.join(".cocoapods/repos");
        if repo_cache.exists() && repo_cache.is_dir() {
            let size = calculate_dir_size(&repo_cache);
            if size > 0 {
                let metadata = repo_cache.metadata().ok();
                let last_accessed = metadata.and_then(|m| m.accessed().ok())
                    .map(|t| DateTime::<Utc>::from(t));

                results.push(DiscoveryResult {
                    id: repo_cache.to_string_lossy().to_string(),
                    size,
                    last_accessed,
                    category: Category::PackageCache,
                    risk_level: RiskLevel::Low,
                    risk_justification: "Global CocoaPods spec repository; safe to clear.".to_string(),
                    cleaner_id: self.id().to_string(),
                    repo_root_index: None,
                    project_root_index: None,
                });
            }
        }
        results
    }

    fn format_location<'a>(&self, result: &'a DiscoveryResult) -> Line<'a> {
        format_standard_path(&result.id, result.repo_root_index, result.project_root_index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use std::fs;

    #[test]
    fn test_cocoapods_discovery_positive() {
        let dir = tempdir().unwrap();
        let path = dir.path();
        
        fs::write(path.join("Podfile"), "").unwrap();
        fs::create_dir(path.join("Pods")).unwrap();
        fs::write(path.join("Pods/some_pod"), "data").unwrap();

        let cleaner = CocoaPodsCleaner;
        let results = cleaner.on_trigger(path, "Podfile");
        
        assert_eq!(results.len(), 1);
        assert!(results[0].id.contains("Pods"));
    }

    #[test]
    fn test_cocoapods_discovery_negative() {
        let dir = tempdir().unwrap();
        let path = dir.path();
        
        fs::create_dir(path.join("Pods")).unwrap();
        let cleaner = CocoaPodsCleaner;
        assert_eq!(cleaner.on_trigger(path, "Pods").len(), 0);
    }
}
