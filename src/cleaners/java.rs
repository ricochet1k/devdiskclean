use std::path::Path;
use crate::models::{Category, DiscoveryResult, RiskLevel};
use crate::cleaners::{Cleaner, calculate_dir_size, find_root_indices};
use chrono::{DateTime, Utc};
use ratatui::text::Line;

pub struct JavaCleaner;

impl Cleaner for JavaCleaner {
    fn id(&self) -> &str { "java" }
    fn name(&self) -> &str { "Java/Kotlin Cleaner" }
    fn description(&self) -> &str { "Removes build artifacts from Gradle and Maven projects." }

    fn triggers(&self) -> &[&str] {
        &["build.gradle", "build.gradle.kts", "pom.xml", "build", "target"]
    }

    fn on_trigger(&self, parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        let mut results = Vec::new();
        let is_gradle = parent.join("build.gradle").exists() || parent.join("build.gradle.kts").exists();
        let is_maven = parent.join("pom.xml").exists();
        
        if is_gradle {
            let build_dir = parent.join("build");
            if build_dir.exists() && build_dir.is_dir() {
                let size = calculate_dir_size(&build_dir);
                let metadata = build_dir.metadata().ok();
                let last_accessed = metadata.and_then(|m| m.accessed().ok())
                    .map(|t| DateTime::<Utc>::from(t));

                let is_dirty = crate::utils::is_git_dirty(parent);
                let (risk_level, risk_justification) = if is_dirty {
                    (RiskLevel::Medium, "Project has uncommitted git changes.".to_string())
                } else {
                    (RiskLevel::Low, "Gradle build artifacts; safe to delete.".to_string())
                };

                let (repo_root_index, project_root_index) = find_root_indices(&build_dir, parent);

                results.push(DiscoveryResult {
                    id: build_dir.to_string_lossy().to_string(),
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

        if is_maven {
            let target_dir = parent.join("target");
            if target_dir.exists() && target_dir.is_dir() {
                let size = calculate_dir_size(&target_dir);
                let metadata = target_dir.metadata().ok();
                let last_accessed = metadata.and_then(|m| m.accessed().ok())
                    .map(|t| DateTime::<Utc>::from(t));

                let is_dirty = crate::utils::is_git_dirty(parent);
                let (risk_level, risk_justification) = if is_dirty {
                    (RiskLevel::Medium, "Project has uncommitted git changes.".to_string())
                } else {
                    (RiskLevel::Low, "Maven build artifacts; safe to delete.".to_string())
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
    fn test_java_discovery_gradle() {
        let dir = tempdir().unwrap();
        let path = dir.path();
        
        fs::write(path.join("build.gradle"), "").unwrap();
        fs::create_dir(path.join("build")).unwrap();
        fs::write(path.join("build/artifact.jar"), "data").unwrap();

        let cleaner = JavaCleaner;
        let results = cleaner.on_trigger(path, "build.gradle");
        
        assert_eq!(results.len(), 1);
        assert!(results[0].id.contains("build"));
    }

    #[test]
    fn test_java_discovery_maven() {
        let dir = tempdir().unwrap();
        let path = dir.path();
        
        fs::write(path.join("pom.xml"), "").unwrap();
        fs::create_dir(path.join("target")).unwrap();
        fs::write(path.join("target/app.jar"), "data").unwrap();

        let cleaner = JavaCleaner;
        let results = cleaner.on_trigger(path, "pom.xml");
        
        assert_eq!(results.len(), 1);
        assert!(results[0].id.contains("target"));
    }
}
