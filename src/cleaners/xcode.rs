use std::path::Path;

use home::home_dir;

use crate::cleaners::Cleaner;
use crate::models::{Category, DiscoveryResult, RiskLevel};

pub struct XcodeCleaner;

/// (subpath under $HOME, category, risk, justification)
///
/// Risk levels matter here: `--delete-globals` can remove all of these in one
/// command, and Archives/CoreSimulator contain data that cannot be regenerated
/// (TRACKING.md C3).
const TARGETS: &[(&str, Category, RiskLevel, &str)] = &[
    (
        "Library/Developer/Xcode/DerivedData",
        Category::BuildArtifact,
        RiskLevel::Low,
        "Xcode rebuilds derived data on the next build.",
    ),
    (
        "Library/Developer/Xcode/iOS DeviceSupport",
        Category::BuildArtifact,
        RiskLevel::Medium,
        "Re-copied from the device on the next debug session.",
    ),
    (
        "Library/Developer/Xcode/Archives",
        Category::BuildArtifact,
        RiskLevel::High,
        "Archived builds are not regenerable; App Store submissions and dSYMs may be lost.",
    ),
    (
        "Library/Developer/CoreSimulator/Devices",
        Category::SimulatorImage,
        RiskLevel::High,
        "Deletes every simulator plus all installed app data and state.",
    ),
];

const ID: &str = "xcode";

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

impl Cleaner for XcodeCleaner {
    fn id(&self) -> &str {
        ID
    }
    fn name(&self) -> &str {
        "Xcode Cleaner"
    }
    fn description(&self) -> &str {
        "Cleans Xcode DerivedData, Archives, DeviceSupport and simulators."
    }

    fn triggers(&self) -> &[&str] {
        &[] // Xcode is primarily global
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
    fn archives_and_simulators_are_high_risk() {
        for (subpath, _, risk, _) in TARGETS {
            let expected = match *subpath {
                p if p.contains("Archives") || p.contains("CoreSimulator") => RiskLevel::High,
                p if p.contains("DeviceSupport") => RiskLevel::Medium,
                _ => RiskLevel::Low,
            };
            assert_eq!(*risk, expected, "{subpath}");
        }
    }

    #[test]
    fn discovers_only_paths_that_exist() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        fs::create_dir_all(home.join("Library/Developer/Xcode/DerivedData/abc")).unwrap();
        fs::write(
            home.join("Library/Developer/Xcode/DerivedData/abc/blob"),
            vec![0u8; 32],
        )
        .unwrap();
        fs::create_dir_all(home.join("Library/Developer/Xcode/Archives/2024")).unwrap();
        fs::write(
            home.join("Library/Developer/Xcode/Archives/2024/app.xcarchive"),
            vec![0u8; 32],
        )
        .unwrap();

        let results = discover(home);
        assert_eq!(results.len(), 2);

        let archives = results
            .iter()
            .find(|r| r.target.key().contains("Archives"))
            .expect("archives discovered");
        assert_eq!(archives.risk_level, RiskLevel::High);
        assert!(archives.is_global);
    }

    #[test]
    fn empty_home_discovers_nothing() {
        let dir = tempdir().unwrap();
        assert!(discover(dir.path()).is_empty());
    }
}
