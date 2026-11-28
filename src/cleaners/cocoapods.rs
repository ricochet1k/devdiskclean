use std::path::Path;

use home::home_dir;

use crate::cleaners::{Cleaner, PruneRule};
use crate::models::{Category, DiscoveryResult, RiskLevel};

pub struct CocoaPodsCleaner;

impl Cleaner for CocoaPodsCleaner {
    fn id(&self) -> &str {
        "cocoapods"
    }
    fn name(&self) -> &str {
        "CocoaPods Cleaner"
    }
    fn description(&self) -> &str {
        "Cleans global CocoaPods specs and project Pods directories."
    }

    fn triggers(&self) -> &[&str] {
        &["Podfile", "Pods"]
    }

    fn prunable(&self) -> Vec<PruneRule> {
        vec![PruneRule {
            dir: "Pods",
            anchors: &["Podfile"],
            anchor_exts: &[],
        }]
    }

    fn on_trigger(&self, parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        let pods_dir = parent.join("Pods");

        if pods_dir.is_dir() && parent.join("Podfile").is_file() {
            vec![DiscoveryResult::local(
                &pods_dir,
                parent,
                Category::BuildArtifact,
                self.id(),
                "'pod install' restores it.",
            )]
        } else {
            Vec::new()
        }
    }

    fn global_discovery(&self) -> Vec<DiscoveryResult> {
        let Some(home) = home_dir() else {
            return Vec::new();
        };

        let repo_cache = home.join(".cocoapods/repos");
        if repo_cache.is_dir() {
            vec![DiscoveryResult::global(
                &repo_cache,
                Category::PackageCache,
                self.id(),
                RiskLevel::Low,
                "Global CocoaPods spec repository; 'pod repo update' restores it.",
            )]
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_cocoapods_discovery_positive() {
        let dir = tempdir().unwrap();
        let path = dir.path();

        fs::write(path.join("Podfile"), "").unwrap();
        fs::create_dir(path.join("Pods")).unwrap();
        fs::write(path.join("Pods/some_pod"), "data").unwrap();

        let results = CocoaPodsCleaner.on_trigger(path, "Podfile");

        assert_eq!(results.len(), 1);
        assert!(results[0].target.key().contains("Pods"));
    }

    #[test]
    fn test_cocoapods_discovery_negative() {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("Pods")).unwrap();

        assert_eq!(CocoaPodsCleaner.on_trigger(dir.path(), "Pods").len(), 0);
    }
}
