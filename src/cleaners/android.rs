use std::path::Path;
use crate::models::{Category, DiscoveryResult, RiskLevel};
use crate::cleaners::{Cleaner, calculate_dir_size, format_standard_path, find_last_index};
use chrono::{DateTime, Utc};
use home::home_dir;
use ratatui::text::Line;

pub struct AndroidCleaner;

impl Cleaner for AndroidCleaner {
    fn id(&self) -> &str { "android" }
    fn name(&self) -> &str { "Android Cleaner" }
    fn description(&self) -> &str { "Cleans global Android simulator images and Gradle caches." }

    fn triggers(&self) -> &[&str] {
        &[] // Android is global
    }

    fn on_trigger(&self, _parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        Vec::new()
    }

    fn global_discovery(&self) -> Vec<DiscoveryResult> {
        let mut results = Vec::new();
        let home = match home_dir() {
            Some(h) => h,
            None => return results,
        };

        let paths = vec![
            (home.join(".android/avd"), RiskLevel::Medium, "Re-creating AVDs requires re-downloading system images."),
            (home.join(".gradle/caches"), RiskLevel::Low, "Gradle will re-download dependencies as needed."),
        ];

        for (path, risk_level, risk_justification) in paths {
            if path.exists() && path.is_dir() {
                let size = calculate_dir_size(&path);
                if size > 0 {
                    let metadata = path.metadata().ok();
                    let last_accessed = metadata.and_then(|m| m.accessed().ok())
                        .map(|t| DateTime::<Utc>::from(t));

                    let project_root_index = find_last_index(&path);

                    results.push(DiscoveryResult {
                        id: path.to_string_lossy().to_string(),
                        size,
                        last_accessed,
                        category: if path.to_string_lossy().contains("avd") { Category::SimulatorImage } else { Category::PackageCache },
                        risk_level,
                        risk_justification: risk_justification.to_string(),
                        cleaner_id: self.id().to_string(),
                        repo_root_index: None,
                        project_root_index,
                    });
                }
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

    #[test]
    fn test_android_discovery() {
        let cleaner = AndroidCleaner;
        let _ = cleaner.global_discovery();
    }
}
