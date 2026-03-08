use std::path::Path;
use crate::models::{Category, DiscoveryResult, RiskLevel};
use crate::cleaners::{Cleaner, calculate_dir_size, find_root_indices};
use chrono::{DateTime, Utc};
use ratatui::text::Line;

pub struct FlutterCleaner;

impl Cleaner for FlutterCleaner {
    fn id(&self) -> &str { "flutter" }
    fn name(&self) -> &str { "Flutter Cleaner" }
    fn description(&self) -> &str { "Removes build artifacts and tool data from Flutter projects." }

    fn triggers(&self) -> &[&str] {
        &["pubspec.yaml", "build", ".dart_tool"]
    }

    fn on_trigger(&self, parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        let mut results = Vec::new();
        let is_flutter = parent.join("pubspec.yaml").exists();
        
        if is_flutter {
            let target_dirs = vec!["build", ".dart_tool"];
            for dir_name in target_dirs {
                let target_path = parent.join(dir_name);
                if target_path.exists() && target_path.is_dir() {
                    let size = calculate_dir_size(&target_path);
                    let metadata = target_path.metadata().ok();
                    let last_accessed = metadata.and_then(|m| m.accessed().ok())
                        .map(|t| DateTime::<Utc>::from(t));

                    let is_dirty = crate::utils::is_git_dirty(parent);
                    let (risk_level, risk_justification) = if is_dirty {
                        (RiskLevel::Medium, "Project has uncommitted git changes.".to_string())
                    } else {
                        (RiskLevel::Low, "Flutter/Dart build artifacts; safe to delete.".to_string())
                    };

                    let (repo_root_index, project_root_index) = find_root_indices(&target_path, parent);

                    results.push(DiscoveryResult {
                        id: target_path.to_string_lossy().to_string(),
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
            }
        }
        results
    }

    fn format_location<'a>(&self, result: &'a DiscoveryResult) -> Line<'a> {
        crate::cleaners::format_standard_path(&result.id, result.repo_root_index, result.project_root_index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use std::fs;

    #[test]
    fn test_flutter_discovery_positive() {
        let dir = tempdir().unwrap();
        let path = dir.path();
        
        fs::write(path.join("pubspec.yaml"), "").unwrap();
        fs::create_dir(path.join("build")).unwrap();
        fs::write(path.join("build/app.apk"), "data").unwrap();

        let cleaner = FlutterCleaner;
        let results = cleaner.on_trigger(path, "pubspec.yaml");
        
        assert_eq!(results.len(), 1);
        assert!(results[0].id.contains("build"));
    }

    #[test]
    fn test_flutter_discovery_negative_no_anchor() {
        let dir = tempdir().unwrap();
        let path = dir.path();
        
        fs::create_dir(path.join("build")).unwrap();

        let cleaner = FlutterCleaner;
        let results = cleaner.on_trigger(path, "build");
        
        assert_eq!(results.len(), 0);
    }
}
