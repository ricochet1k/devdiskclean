use std::path::Path;
use crate::models::{Category, DiscoveryResult, RiskLevel};
use crate::cleaners::{Cleaner, calculate_dir_size};
use chrono::{DateTime, Utc};
use home::home_dir;

pub struct CargoCacheCleaner;

impl Cleaner for CargoCacheCleaner {
    fn name(&self) -> &str {
        "Cargo Cache"
    }

    fn description(&self) -> &str {
        "Cleans global Cargo package and git caches."
    }

    fn probe(&self, _path: &Path) -> Vec<DiscoveryResult> {
        Vec::new()
    }

    fn global_discovery(&self) -> Vec<DiscoveryResult> {
        let mut results = Vec::new();
        let home = match home_dir() {
            Some(h) => h,
            None => return results,
        };

        let paths = vec![
            (home.join(".cargo/registry/cache"), "Cargo Registry Cache"),
            (home.join(".cargo/git/db"), "Cargo Git DB"),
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
                        category: Category::PackageCache,
                        risk_level: RiskLevel::Low,
                        risk_justification: "Global cache; Cargo will re-download packages.".to_string(),
                    });
                }
            }
        }

        results
    }
}
