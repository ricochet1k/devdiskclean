use std::path::Path;

use crate::cleaners::{Cleaner, PruneRule};
use crate::models::{Category, DiscoveryResult};

pub struct JavaCleaner;

impl Cleaner for JavaCleaner {
    fn id(&self) -> &str {
        "java"
    }
    fn name(&self) -> &str {
        "Java/Kotlin Cleaner"
    }
    fn description(&self) -> &str {
        "Removes build artifacts from Gradle and Maven projects."
    }

    fn triggers(&self) -> &[&str] {
        &[
            "build.gradle",
            "build.gradle.kts",
            "pom.xml",
            "build",
            "target",
        ]
    }

    fn prunable(&self) -> Vec<PruneRule> {
        vec![
            PruneRule {
                dir: "build",
                anchors: &["build.gradle", "build.gradle.kts"],
                anchor_exts: &[],
            },
            PruneRule {
                dir: "target",
                anchors: &["pom.xml"],
                anchor_exts: &[],
            },
        ]
    }

    fn on_trigger(&self, parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        let mut results = Vec::new();

        let is_gradle =
            parent.join("build.gradle").is_file() || parent.join("build.gradle.kts").is_file();
        if is_gradle {
            let build_dir = parent.join("build");
            if build_dir.is_dir() {
                results.push(DiscoveryResult::local(
                    &build_dir,
                    parent,
                    Category::BuildArtifact,
                    self.id(),
                    "'./gradlew assemble' rebuilds it.",
                ));
            }
        }

        if parent.join("pom.xml").is_file() {
            let target_dir = parent.join("target");
            if target_dir.is_dir() {
                results.push(DiscoveryResult::local(
                    &target_dir,
                    parent,
                    Category::BuildArtifact,
                    self.id(),
                    "'mvn package' rebuilds it.",
                ));
            }
        }

        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_java_discovery_gradle() {
        let dir = tempdir().unwrap();
        let path = dir.path();

        fs::write(path.join("build.gradle"), "").unwrap();
        fs::create_dir(path.join("build")).unwrap();
        fs::write(path.join("build/artifact.jar"), "data").unwrap();

        let results = JavaCleaner.on_trigger(path, "build.gradle");

        assert_eq!(results.len(), 1);
        assert!(results[0].target.key().contains("build"));
    }

    #[test]
    fn test_java_discovery_maven() {
        let dir = tempdir().unwrap();
        let path = dir.path();

        fs::write(path.join("pom.xml"), "").unwrap();
        fs::create_dir(path.join("target")).unwrap();
        fs::write(path.join("target/app.jar"), "data").unwrap();

        let results = JavaCleaner.on_trigger(path, "pom.xml");

        assert_eq!(results.len(), 1);
        assert!(results[0].target.key().contains("target"));
    }

    #[test]
    fn test_java_no_anchor_no_results() {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("build")).unwrap();
        assert_eq!(JavaCleaner.on_trigger(dir.path(), "build").len(), 0);
    }
}
