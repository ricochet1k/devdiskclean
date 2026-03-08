use std::path::Path;
use crate::models::{Category, DiscoveryResult, RiskLevel};
use crate::cleaners::{Cleaner, calculate_dir_size};
use chrono::{DateTime, Utc};
use home::home_dir;

pub struct XcodeCleaner;

impl Cleaner for XcodeCleaner {
    fn name(&self) -> &str {
        "Xcode Cleaner"
    }

    fn description(&self) -> &str {
        "Cleans Xcode DerivedData and iOS DeviceSupport files."
    }

    fn probe(&self, _path: &Path) -> Vec<DiscoveryResult> {
        Vec::new() // Xcode paths are global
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

                    results.push(DiscoveryResult {
                        path,
                        size,
                        last_accessed,
                        category: Category::BuildArtifact,
                        risk_level: RiskLevel::Low,
                        risk_justification: "Safe to delete; Xcode will recreate as needed.".to_string(),
                    });
                }
            }
        }

        results
    }
}
