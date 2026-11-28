use std::path::Path;

use crate::cleaners::{Cleaner, PruneRule};
use crate::models::{Category, DiscoveryResult};

pub struct FlutterCleaner;

impl Cleaner for FlutterCleaner {
    fn id(&self) -> &str {
        "flutter"
    }
    fn name(&self) -> &str {
        "Flutter Cleaner"
    }
    fn description(&self) -> &str {
        "Removes build artifacts and tool data from Flutter projects."
    }

    fn triggers(&self) -> &[&str] {
        &["pubspec.yaml", "build", ".dart_tool"]
    }

    fn prunable(&self) -> Vec<PruneRule> {
        vec![PruneRule {
            dir: "build",
            anchors: &["pubspec.yaml"],
            anchor_exts: &[],
        }]
    }

    fn on_trigger(&self, parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        if !parent.join("pubspec.yaml").is_file() {
            return Vec::new();
        }

        ["build", ".dart_tool"]
            .iter()
            .map(|dir| parent.join(dir))
            .filter(|path| path.is_dir())
            .map(|path| {
                DiscoveryResult::local(
                    &path,
                    parent,
                    Category::BuildArtifact,
                    self.id(),
                    "'flutter pub get && flutter build' rebuilds it.",
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_flutter_discovery_positive() {
        let dir = tempdir().unwrap();
        let path = dir.path();

        fs::write(path.join("pubspec.yaml"), "").unwrap();
        fs::create_dir(path.join("build")).unwrap();
        fs::write(path.join("build/app.apk"), "data").unwrap();

        let results = FlutterCleaner.on_trigger(path, "pubspec.yaml");

        assert_eq!(results.len(), 1);
        assert!(results[0].target.key().contains("build"));
    }

    #[test]
    fn test_flutter_discovery_negative_no_anchor() {
        let dir = tempdir().unwrap();
        let path = dir.path();

        fs::create_dir(path.join("build")).unwrap();

        assert_eq!(FlutterCleaner.on_trigger(path, "build").len(), 0);
    }
}
