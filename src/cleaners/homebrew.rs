use std::path::Path;
use crate::models::{Category, DiscoveryResult, RiskLevel};
use crate::cleaners::{Cleaner, calculate_dir_size, format_standard_path, find_last_index};
use chrono::{DateTime, Utc};
use home::home_dir;
use ratatui::text::Line;

pub struct HomebrewCleaner;

impl Cleaner for HomebrewCleaner {
    fn id(&self) -> &str { "homebrew" }
    fn name(&self) -> &str { "Homebrew Cleaner" }
    fn description(&self) -> &str { "Cleans global Homebrew download cache." }

    fn triggers(&self) -> &[&str] {
        &[] // Homebrew is global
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
            home.join("Library/Caches/Homebrew"),
            Path::new("/home/linuxbrew/.cache/Homebrew").to_path_buf(),
        ];

        for path in paths {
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
                        category: Category::PackageCache,
                        risk_level: RiskLevel::Low,
                        risk_justification: "Homebrew download cache; safe to clear.".to_string(),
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
    fn test_homebrew_discovery() {
        let cleaner = HomebrewCleaner;
        let _ = cleaner.global_discovery();
    }
}
