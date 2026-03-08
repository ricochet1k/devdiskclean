use std::path::Path;
use crate::models::DiscoveryResult;
use walkdir::WalkDir;

pub trait Cleaner {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn probe(&self, path: &Path) -> Vec<DiscoveryResult>;
    fn global_discovery(&self) -> Vec<DiscoveryResult> {
        Vec::new()
    }
}

/// Helper function to calculate recursive directory size.
pub fn calculate_dir_size(path: &Path) -> u64 {
    WalkDir::new(path)
        .into_iter()
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| entry.metadata().ok())
        .filter(|metadata| metadata.is_file())
        .map(|metadata| metadata.len())
        .sum()
}

pub mod node;
pub mod rust;
pub mod xcode;
pub mod cargo;
