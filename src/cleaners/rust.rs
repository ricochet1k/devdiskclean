use std::path::Path;

use crate::cleaners::{Cleaner, PruneRule};
use crate::models::{Category, DiscoveryResult};

pub struct RustCleaner;

impl Cleaner for RustCleaner {
    fn id(&self) -> &str {
        "rust"
    }
    fn name(&self) -> &str {
        "Rust Cleaner"
    }
    fn description(&self) -> &str {
        "Removes the target directory from Cargo projects."
    }

    fn triggers(&self) -> &[&str] {
        &["Cargo.toml", "target"]
    }

    fn prunable(&self) -> Vec<PruneRule> {
        vec![PruneRule {
            dir: "target",
            anchors: &["Cargo.toml"],
            anchor_exts: &[],
        }]
    }

    fn on_trigger(&self, parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        let target_dir = parent.join("target");

        if target_dir.is_dir() && parent.join("Cargo.toml").is_file() {
            vec![DiscoveryResult::local(
                &target_dir,
                parent,
                Category::BuildArtifact,
                self.id(),
                "'cargo build' rebuilds it.",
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
    fn test_rust_discovery_positive() {
        let dir = tempdir().unwrap();
        let path = dir.path();

        fs::create_dir(path.join("target")).unwrap();
        fs::write(path.join("Cargo.toml"), "").unwrap();
        fs::write(path.join("target/binary"), "data").unwrap();

        let results = RustCleaner.on_trigger(path, "Cargo.toml");

        assert_eq!(results.len(), 1);
        assert!(results[0].target.key().contains("target"));
        assert!(results[0].size > 0);
    }

    #[test]
    fn test_rust_discovery_negative() {
        let cleaner = RustCleaner;

        // 1. Missing target
        let dir1 = tempdir().unwrap();
        fs::write(dir1.path().join("Cargo.toml"), "").unwrap();
        assert_eq!(cleaner.on_trigger(dir1.path(), "Cargo.toml").len(), 0);

        // 2. Missing Cargo.toml
        let dir2 = tempdir().unwrap();
        fs::create_dir(dir2.path().join("target")).unwrap();
        assert_eq!(cleaner.on_trigger(dir2.path(), "target").len(), 0);
    }
}
