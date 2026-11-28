use std::path::Path;

use crate::cleaners::Cleaner;
use crate::models::{Category, DiscoveryResult};

pub struct NodeCleaner;

impl Cleaner for NodeCleaner {
    fn id(&self) -> &str {
        "node"
    }
    fn name(&self) -> &str {
        "Node.js Cleaner"
    }
    fn description(&self) -> &str {
        "Removes node_modules directories from projects."
    }

    fn triggers(&self) -> &[&str] {
        &["package.json", "node_modules"]
    }

    fn on_trigger(&self, parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        let node_modules = parent.join("node_modules");

        if node_modules.is_dir() && parent.join("package.json").is_file() {
            vec![DiscoveryResult::local(
                &node_modules,
                parent,
                Category::BuildArtifact,
                self.id(),
                "'npm install' restores it.",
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
    fn test_node_discovery_positive() {
        let dir = tempdir().unwrap();
        let path = dir.path();

        fs::create_dir(path.join("node_modules")).unwrap();
        fs::write(path.join("package.json"), "{}").unwrap();
        fs::write(path.join("node_modules/some_lib"), "data").unwrap();

        let results = NodeCleaner.on_trigger(path, "package.json");

        assert_eq!(results.len(), 1);
        assert!(results[0].target.key().contains("node_modules"));
        assert!(results[0].size > 0);
        assert_eq!(results[0].category, Category::BuildArtifact);
    }

    #[test]
    fn test_node_discovery_negative_missing_package_json() {
        let dir = tempdir().unwrap();
        let path = dir.path();

        fs::create_dir(path.join("node_modules")).unwrap();
        // NO package.json

        assert_eq!(NodeCleaner.on_trigger(path, "node_modules").len(), 0);
    }

    #[test]
    fn test_node_discovery_negative_missing_node_modules() {
        let dir = tempdir().unwrap();
        let path = dir.path();

        fs::write(path.join("package.json"), "{}").unwrap();
        // NO node_modules

        assert_eq!(NodeCleaner.on_trigger(path, "package.json").len(), 0);
    }
}
