use std::path::Path;

use home::home_dir;

use crate::cleaners::Cleaner;
use crate::models::{Category, DiscoveryResult, RiskLevel};

pub struct CargoCacheCleaner;

const ID: &str = "cargo";

/// Discovery against an explicit home directory, so it can be tested without
/// touching the real `$HOME`.
pub fn discover(home: &Path) -> Vec<DiscoveryResult> {
    [
        home.join(".cargo/registry/cache"),
        home.join(".cargo/registry/src"),
        home.join(".cargo/git/db"),
    ]
    .iter()
    .filter(|path| path.is_dir())
    .map(|path| {
        let unpacked = path.ends_with("registry/src");
        DiscoveryResult::global(
            path,
            Category::PackageCache,
            ID,
            if unpacked {
                RiskLevel::Medium
            } else {
                RiskLevel::Low
            },
            if unpacked {
                "Unpacked crate sources; Cargo re-extracts them (offline builds break until then)."
            } else {
                "Global cache; Cargo re-downloads packages as needed."
            },
        )
    })
    .filter(|result| result.size > 0)
    .collect()
}

impl Cleaner for CargoCacheCleaner {
    fn id(&self) -> &str {
        ID
    }
    fn name(&self) -> &str {
        "Cargo Cache"
    }
    fn description(&self) -> &str {
        "Cleans global Cargo package and git caches."
    }

    fn triggers(&self) -> &[&str] {
        &[] // Cargo cache is global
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
    fn discovers_cache_and_src_with_different_risk() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        fs::create_dir_all(home.join(".cargo/registry/cache/pkg")).unwrap();
        fs::write(
            home.join(".cargo/registry/cache/pkg/a.crate"),
            vec![0u8; 10],
        )
        .unwrap();
        fs::create_dir_all(home.join(".cargo/registry/src/pkg")).unwrap();
        fs::write(home.join(".cargo/registry/src/pkg/lib.rs"), vec![0u8; 10]).unwrap();

        let results = discover(home);
        assert_eq!(results.len(), 2);

        let cache = results
            .iter()
            .find(|r| r.target.key().ends_with("cache"))
            .unwrap();
        let src = results
            .iter()
            .find(|r| r.target.key().ends_with("src"))
            .unwrap();
        assert_eq!(cache.risk_level, RiskLevel::Low);
        assert_eq!(src.risk_level, RiskLevel::Medium);
    }

    #[test]
    fn missing_directories_are_skipped() {
        let dir = tempdir().unwrap();
        assert!(discover(dir.path()).is_empty());
    }

    #[test]
    fn discovery_does_not_crash() {
        let _ = CargoCacheCleaner.global_discovery();
    }
}
