use std::path::{Path, PathBuf};

use home::home_dir;

use crate::cleaners::Cleaner;
use crate::models::{Category, DiscoveryResult, RiskLevel};

pub struct HomebrewCleaner;

impl Cleaner for HomebrewCleaner {
    fn id(&self) -> &str {
        "homebrew"
    }
    fn name(&self) -> &str {
        "Homebrew Cleaner"
    }
    fn description(&self) -> &str {
        "Cleans global Homebrew download cache."
    }

    fn triggers(&self) -> &[&str] {
        &[] // Homebrew is global
    }

    fn on_trigger(&self, _parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        Vec::new()
    }

    fn global_discovery(&self) -> Vec<DiscoveryResult> {
        let mut paths: Vec<PathBuf> = Vec::new();
        if let Some(home) = home_dir() {
            paths.push(home.join("Library/Caches/Homebrew"));
        }
        paths.push(Path::new("/home/linuxbrew/.cache/Homebrew").to_path_buf());

        paths
            .iter()
            .filter(|path| path.is_dir())
            .map(|path| {
                DiscoveryResult::global(
                    path,
                    Category::PackageCache,
                    self.id(),
                    RiskLevel::Low,
                    "Homebrew download cache; 'brew cleanup' also works.",
                )
            })
            .filter(|result| result.size > 0)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_homebrew_discovery_does_not_crash() {
        let _ = HomebrewCleaner.global_discovery();
    }
}
