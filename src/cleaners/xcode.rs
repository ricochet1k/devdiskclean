use std::path::Path;
use crate::models::{Category, DiscoveryResult, RiskLevel};
use crate::cleaners::{Cleaner, calculate_dir_size, format_standard_path, find_last_index};
use chrono::{DateTime, Utc};
use home::home_dir;
use ratatui::text::Line;

pub struct XcodeCleaner;

impl Cleaner for XcodeCleaner {
    fn id(&self) -> &str { "xcode" }
    fn name(&self) -> &str { "Xcode Cleaner" }
    fn description(&self) -> &str { "Cleans Xcode DerivedData and iOS DeviceSupport files." }

    fn triggers(&self) -> &[&str] {
        &[] // Xcode is primarily global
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
            (home.join("Library/Developer/Xcode/DerivedData"), "DerivedData"),
            (home.join("Library/Developer/Xcode/iOS DeviceSupport"), "iOS DeviceSupport"),
            (home.join("Library/Developer/Xcode/Archives"), "Archives"),
            (home.join("Library/Developer/CoreSimulator/Devices"), "iOS Simulators"),
        ];

        for (path, _label) in paths {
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
                        category: Category::BuildArtifact,
                        risk_level: RiskLevel::Low,
                        risk_justification: "Safe to delete; Xcode will recreate as needed.".to_string(),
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
    fn test_xcode_discovery() {
        let cleaner = XcodeCleaner;
        // global_discovery depends on home_dir, hard to test without environment manipulation
        // but we can verify it doesn't crash
        let _ = cleaner.global_discovery();
    }
}
