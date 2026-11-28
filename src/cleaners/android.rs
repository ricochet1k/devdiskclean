use std::path::Path;

use home::home_dir;

use crate::cleaners::Cleaner;
use crate::models::{Category, DiscoveryResult, RiskLevel};

pub struct AndroidCleaner;

/// (subpath under $HOME, category, risk, justification)
const TARGETS: &[(&str, Category, RiskLevel, &str)] = &[
    (
        ".android/avd",
        Category::SimulatorImage,
        RiskLevel::Medium,
        "Re-creating AVDs requires re-downloading system images.",
    ),
    (
        ".gradle/caches",
        Category::PackageCache,
        RiskLevel::Low,
        "Gradle re-downloads dependencies as needed.",
    ),
];

const ID: &str = "android";

/// Discovery against an explicit home directory, so it can be tested
/// without touching the real `$HOME`.
pub fn discover(home: &Path) -> Vec<DiscoveryResult> {
    TARGETS
        .iter()
        .map(|(subpath, category, risk, justification)| {
            (home.join(subpath), *category, *risk, *justification)
        })
        .filter(|(path, ..)| path.is_dir())
        .map(|(path, category, risk, justification)| {
            DiscoveryResult::global(&path, category, ID, risk, justification)
        })
        .filter(|result| result.size > 0)
        .collect()
}

impl Cleaner for AndroidCleaner {
    fn id(&self) -> &str {
        ID
    }
    fn name(&self) -> &str {
        "Android Cleaner"
    }
    fn description(&self) -> &str {
        "Cleans global Android simulator images and Gradle caches."
    }

    fn triggers(&self) -> &[&str] {
        &[] // Android is global
    }

    fn on_trigger(&self, _parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        Vec::new()
    }

    fn global_discovery(&self) -> Vec<DiscoveryResult> {
        match home_dir() {
            Some(home) => discover(&home),
            None => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn avds_are_marked_as_simulator_images() {
        let (_, category, _, _) = TARGETS
            .iter()
            .find(|(subpath, ..)| subpath.ends_with("avd"))
            .expect("avd target");
        assert_eq!(*category, Category::SimulatorImage);
    }

    #[test]
    fn discovers_avd_and_gradle_caches() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        fs::create_dir_all(home.join(".android/avd/Pixel.avd")).unwrap();
        fs::write(home.join(".android/avd/Pixel.avd/data"), vec![0u8; 16]).unwrap();
        fs::create_dir_all(home.join(".gradle/caches/modules")).unwrap();
        fs::write(home.join(".gradle/caches/modules/jar"), vec![0u8; 16]).unwrap();

        let results = discover(home);
        assert_eq!(results.len(), 2);

        let avd = results
            .iter()
            .find(|r| r.target.key().contains("avd"))
            .unwrap();
        assert_eq!(avd.category, Category::SimulatorImage);
        assert_eq!(avd.risk_level, RiskLevel::Medium);

        let gradle = results
            .iter()
            .find(|r| r.target.key().contains("gradle"))
            .unwrap();
        assert_eq!(gradle.category, Category::PackageCache);
    }
}
