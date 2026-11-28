//! The discovery engine: walking paths, dispatching cleaners, pruning.
//!
//! Lives in the library (rather than in `main`) so it can be tested without a
//! terminal, a container, or the real `$HOME`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::Utc;
use home::home_dir;
use rayon::prelude::*;
use walkdir::WalkDir;

use crate::cleaners::{Cleaner, PruneIndex};
use crate::models::{DiscoveryResult, Target};

pub const MIN_SIZE_THRESHOLD: u64 = 1_000_000; // 1MB

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanOptions {
    /// Skip global (system-level) discovery.
    pub skip_global: bool,
    /// Only suggest items whose newest file is at least this many days old.
    pub days: Option<u64>,
    /// Include items below [`MIN_SIZE_THRESHOLD`].
    pub all: bool,
}

/// Walks `paths` and runs global discovery, returning deduplicated results.
///
/// `on_progress` receives human-readable status updates; pass a no-op closure in
/// tests.
pub fn scan(
    paths: &[PathBuf],
    cleaners: &[Arc<dyn Cleaner>],
    options: &ScanOptions,
    mut on_progress: impl FnMut(&str),
) -> Vec<DiscoveryResult> {
    let mut seen: HashSet<Target> = HashSet::new();
    let mut results: Vec<DiscoveryResult> = Vec::new();

    if !options.skip_global {
        // Each cleaner's global discovery is dominated by walking large caches,
        // which is syscall-bound and parallelises well. `par_iter` over a slice
        // preserves order, so output stays deterministic.
        on_progress("Checking global caches...");
        let global: Vec<DiscoveryResult> = cleaners
            .par_iter()
            .flat_map(|cleaner| cleaner.global_discovery())
            .collect();

        for result in global {
            if filter_result(&result, options) && seen.insert(result.target.clone()) {
                results.push(result);
            }
        }
    }

    let prune_index = PruneIndex::new(cleaners);
    let triggers = TriggerMaps::new(cleaners);

    // (cleaner index, project parent, trigger) -- measured in parallel below so
    // the sequential walk only does cheap path checks.
    let mut work: Vec<(usize, PathBuf, String)> = Vec::new();
    let mut queued: HashSet<(usize, PathBuf)> = HashSet::new();

    for root in paths {
        on_progress(&format!("Walking {}...", root.display()));

        let mut walker = WalkDir::new(root).into_iter();
        let mut dir_count = 0usize;

        while let Some(entry) = walker.next() {
            let Ok(entry) = entry else {
                // Permission denied and friends: keep walking.
                continue;
            };

            let file_name = entry.file_name().to_string_lossy();
            let parent = entry.path().parent().unwrap_or(Path::new("."));

            if let Some(indices) = triggers.by_name.get(file_name.as_ref()) {
                queue(&mut work, &mut queued, indices, parent, &file_name);
            }

            // Extension triggers (*.csproj, *.tf, *.uproject, ...).
            if entry.file_type().is_file()
                && let Some(extension) = entry.path().extension().and_then(|ext| ext.to_str())
                && let Some(indices) = triggers.by_extension.get(extension)
            {
                queue(&mut work, &mut queued, indices, parent, &file_name);
            }

            if entry.file_type().is_dir() {
                dir_count += 1;
                if dir_count.is_multiple_of(100) {
                    on_progress(&format!(
                        "Scanning {}: {}",
                        root.display(),
                        entry.path().display()
                    ));
                }
                if should_prune_subtree(entry.path(), root, &prune_index) {
                    walker.skip_current_dir();
                }
            }
        }
    }

    if !work.is_empty() {
        on_progress(&format!("Measuring {} candidate(s)...", work.len()));
    }

    // `par_iter` over a slice is indexed, so `collect` preserves work order and
    // the result is deterministic.
    let discovered: Vec<DiscoveryResult> = work
        .par_iter()
        .flat_map(|(index, parent, trigger)| cleaners[*index].on_trigger(parent, trigger))
        .collect();

    for result in discovered {
        if filter_result(&result, options) && seen.insert(result.target.clone()) {
            results.push(result);
        }
    }

    results
}

fn queue(
    work: &mut Vec<(usize, PathBuf, String)>,
    queued: &mut HashSet<(usize, PathBuf)>,
    indices: &[usize],
    parent: &Path,
    trigger: &str,
) {
    for &index in indices {
        if queued.insert((index, parent.to_path_buf())) {
            work.push((index, parent.to_path_buf(), trigger.to_string()));
        }
    }
}

/// Trigger lookups built once per scan.
struct TriggerMaps {
    by_name: HashMap<String, Vec<usize>>,
    by_extension: HashMap<String, Vec<usize>>,
}

impl TriggerMaps {
    fn new(cleaners: &[Arc<dyn Cleaner>]) -> Self {
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_extension: HashMap<String, Vec<usize>> = HashMap::new();

        for (index, cleaner) in cleaners.iter().enumerate() {
            for trigger in cleaner.triggers() {
                by_name.entry(trigger.to_string()).or_default().push(index);
            }
            for extension in cleaner.trigger_extensions() {
                by_extension
                    .entry(extension.to_string())
                    .or_default()
                    .push(index);
            }
        }

        Self {
            by_name,
            by_extension,
        }
    }
}

pub fn filter_result(result: &DiscoveryResult, options: &ScanOptions) -> bool {
    if !options.all && result.size < MIN_SIZE_THRESHOLD {
        return false;
    }

    if let Some(days) = options.days {
        let Some(modified) = result.last_modified else {
            // No timestamp: cannot prove staleness, so do not suggest it.
            return false;
        };
        if Utc::now().signed_duration_since(modified).num_days() < days as i64 {
            return false;
        }
    }

    true
}

/// Directory names that are never, under any project, a source tree.
const ALWAYS_PRUNED: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".DS_Store",
    "node_modules",
    ".dart_tool",
    "venv",
    ".venv",
    ".tox",
    ".nox",
];

/// Prunes subtrees that can never contain a project root, or that are huge and
/// already accounted for by a cleaner.
///
/// Notes (TRACKING.md B1-B4):
/// - Path matching is component-based; `/Library` used to be a substring match
///   that silently disabled scanning of `~/Library/...`.
/// - Artifact directories come from `PruneIndex`, so they stay anchor-confirmed
///   and never prune a source directory by bare name.
/// - The walk root is never pruned, and no per-entry `canonicalize()` is done.
pub fn should_prune_subtree(path: &Path, root: &Path, prunes: &PruneIndex) -> bool {
    if path == root {
        return false;
    }

    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };

    if ALWAYS_PRUNED.contains(&name) {
        return true;
    }

    // Defense in depth: anything already inside a pruned tree is pruned too.
    if has_pruned_ancestor(path, root) {
        return true;
    }

    if prunes.should_prune(path) {
        return true;
    }

    // Hidden directories are tool state or caches.
    if name.starts_with('.') {
        return true;
    }

    if is_system_path(path) {
        return true;
    }

    // `$HOME/Library` is enormous; a nested directory that happens to be named
    // "Library" is a normal project folder and must be walked.
    if let Some(home) = home_dir()
        && path == home.join("Library")
    {
        return true;
    }

    false
}

fn has_pruned_ancestor(path: &Path, root: &Path) -> bool {
    for ancestor in path.ancestors().skip(1) {
        if ancestor == root {
            break;
        }
        let Some(name) = ancestor.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if ALWAYS_PRUNED.contains(&name) {
            return true;
        }
    }
    false
}

/// B4: system locations. Windows has no `/System`, so match its root separately.
#[cfg(windows)]
fn is_system_path(path: &Path) -> bool {
    let Some(system_root) = std::env::var_os("SystemRoot") else {
        return false;
    };
    path.starts_with(PathBuf::from(system_root))
}

/// B4: system locations, matched by component rather than substring.
#[cfg(not(windows))]
fn is_system_path(path: &Path) -> bool {
    let mut components = path.components();
    if components.next() != Some(std::path::Component::RootDir) {
        return false;
    }
    matches!(
        components.next().and_then(|c| c.as_os_str().to_str()),
        Some("System") | Some("proc") | Some("sys") | Some("dev")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn prunes() -> PruneIndex {
        PruneIndex::new(&crate::cleaners::all())
    }

    fn scan_fixture(paths: &[PathBuf]) -> Vec<DiscoveryResult> {
        scan(
            paths,
            &crate::cleaners::all(),
            &ScanOptions {
                skip_global: true,
                days: None,
                all: true,
            },
            |_| {},
        )
    }

    #[cfg(not(windows))]
    #[test]
    fn prunes_system_and_vcs_directories() {
        let root = Path::new("/home/user");
        let prunes = prunes();
        assert!(should_prune_subtree(
            Path::new("/System/Library"),
            root,
            &prunes
        ));
        assert!(should_prune_subtree(Path::new("/proc/1234"), root, &prunes));
        assert!(should_prune_subtree(
            Path::new("/home/user/project/.git"),
            root,
            &prunes
        ));
        assert!(should_prune_subtree(
            Path::new("/home/user/project/node_modules"),
            root,
            &prunes
        ));
        assert!(should_prune_subtree(
            Path::new("/home/user/project/.venv"),
            root,
            &prunes
        ));
    }

    /// B1: a nested directory named `Library` is a normal project folder.
    #[test]
    fn does_not_prune_nested_library_directories() {
        let root = Path::new("/");
        let prunes = prunes();
        assert!(!should_prune_subtree(
            Path::new("/opt/projects/Library"),
            root,
            &prunes
        ));
        assert!(!should_prune_subtree(
            Path::new("/opt/projects/Library/src"),
            root,
            &prunes
        ));
    }

    /// B2: `bin` and `obj` may be source directories and are not pruned by name.
    #[test]
    fn does_not_prune_potential_source_directories() {
        let dir = tempdir().unwrap();
        let app = dir.path().join("app");
        fs::create_dir_all(app.join("src/bin")).unwrap();
        fs::create_dir_all(app.join("obj")).unwrap();
        let prunes = prunes();

        assert!(!should_prune_subtree(
            &app.join("src/bin"),
            dir.path(),
            &prunes
        ));
        assert!(!should_prune_subtree(&app.join("obj"), dir.path(), &prunes));

        fs::write(app.join("app.csproj"), "<Project/>").unwrap();
        assert!(should_prune_subtree(&app.join("obj"), dir.path(), &prunes));
    }

    /// B2: `build`/`target` are only pruned when the parent is that kind of project.
    #[test]
    fn prunes_build_directories_only_with_an_anchor() {
        let dir = tempdir().unwrap();
        let project = dir.path().join("plain");
        fs::create_dir_all(project.join("build")).unwrap();
        fs::create_dir_all(project.join("target")).unwrap();
        let prunes = prunes();

        assert!(!should_prune_subtree(
            &project.join("build"),
            dir.path(),
            &prunes
        ));
        assert!(!should_prune_subtree(
            &project.join("target"),
            dir.path(),
            &prunes
        ));

        let gradle = dir.path().join("gradle");
        fs::create_dir_all(gradle.join("build")).unwrap();
        fs::write(gradle.join("build.gradle"), "").unwrap();
        assert!(should_prune_subtree(
            &gradle.join("build"),
            dir.path(),
            &prunes
        ));

        let cargo = dir.path().join("cargo");
        fs::create_dir_all(cargo.join("target")).unwrap();
        fs::write(cargo.join("Cargo.toml"), "").unwrap();
        assert!(should_prune_subtree(
            &cargo.join("target"),
            dir.path(),
            &prunes
        ));

        let cmake = dir.path().join("c");
        fs::create_dir_all(cmake.join("cmake-build-debug")).unwrap();
        fs::write(cmake.join("CMakeLists.txt"), "").unwrap();
        assert!(should_prune_subtree(
            &cmake.join("cmake-build-debug"),
            dir.path(),
            &prunes
        ));

        let web = dir.path().join("web");
        fs::create_dir_all(web.join("dist")).unwrap();
        fs::write(web.join("package.json"), "{}").unwrap();
        assert!(should_prune_subtree(&web.join("dist"), dir.path(), &prunes));
    }

    #[test]
    fn never_prunes_the_walk_root() {
        let root = Path::new("/home/user/.config/projects");
        assert!(!should_prune_subtree(root, root, &prunes()));
    }

    #[test]
    fn recursion_boundaries() {
        let dir = tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let project = root.join("project");
        let deep = project.join("node_modules/deep_dependency");
        fs::create_dir_all(&deep).unwrap();
        fs::write(project.join("package.json"), "{}").unwrap();
        let prunes = prunes();

        assert!(should_prune_subtree(
            &project.join("node_modules"),
            &root,
            &prunes
        ));
        assert!(should_prune_subtree(&deep, &root, &prunes));
    }

    #[test]
    fn filters_small_items_and_unknown_timestamps() {
        use crate::models::{Category, RiskLevel};

        let mut small = DiscoveryResult {
            target: Target::path("/tmp/x"),
            size: 10,
            size_basis: crate::models::SizeBasis::Logical,
            last_modified: Some(Utc::now()),
            category: Category::Temporary,
            risk_level: RiskLevel::Low,
            risk_justification: String::new(),
            cleaner_id: "test".to_string(),
            repo_root_index: None,
            project_root_index: None,
            is_global: false,
        };

        let options = ScanOptions::default();
        assert!(!filter_result(&small, &options));

        small.size = 5_000_000;
        assert!(filter_result(&small, &options));

        // B12: with --days, items without a timestamp are excluded.
        let days_options = ScanOptions {
            days: Some(30),
            ..options
        };
        small.last_modified = None;
        assert!(!filter_result(&small, &days_options));

        small.last_modified = Some(Utc::now());
        assert!(!filter_result(&small, &days_options));

        small.last_modified = Some(Utc::now() - chrono::Duration::days(31));
        assert!(filter_result(&small, &days_options));
    }

    // -- end-to-end scan ------------------------------------------------------

    #[test]
    fn scan_finds_anchored_artifacts_and_dedupes() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("package.json"), "{}").unwrap();
        fs::create_dir_all(root.join("node_modules/dep")).unwrap();
        fs::write(root.join("node_modules/dep/index.js"), vec![b'x'; 100]).unwrap();

        let results = scan_fixture(&[root.to_path_buf()]);

        // package.json and the node_modules entry both trigger the cleaner.
        let node_modules: Vec<_> = results
            .iter()
            .filter(|r| r.target.key().ends_with("node_modules"))
            .collect();
        assert_eq!(node_modules.len(), 1, "deduplicated by target");
        assert_eq!(node_modules[0].cleaner_id, "node");
    }

    #[test]
    fn scan_dispatches_on_file_extension() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("app.csproj"), "<Project/>").unwrap();
        fs::create_dir_all(root.join("obj")).unwrap();
        fs::write(root.join("obj/app.o"), vec![b'x'; 100]).unwrap();

        let results = scan_fixture(&[root.to_path_buf()]);
        assert!(
            results
                .iter()
                .any(|r| r.cleaner_id == "dotnet" && r.target.key().ends_with("obj"))
        );
    }

    #[test]
    fn scan_does_not_enter_pruned_subtrees() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("package.json"), "{}").unwrap();
        // A nested project inside node_modules must never be discovered.
        let nested = root.join("node_modules/embedded/web");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("package.json"), "{}").unwrap();
        fs::create_dir_all(nested.join("dist")).unwrap();

        let results = scan_fixture(&[root.to_path_buf()]);
        assert!(!results.iter().any(|r| r.target.key().contains("embedded")));
    }

    #[test]
    fn scan_respects_the_size_threshold() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("package.json"), "{}").unwrap();
        fs::create_dir_all(root.join("node_modules/dep")).unwrap();
        fs::write(root.join("node_modules/dep/index.js"), "tiny").unwrap();

        let results = scan(
            &[root.to_path_buf()],
            &crate::cleaners::all(),
            &ScanOptions {
                skip_global: true,
                days: None,
                all: false,
            },
            |_| {},
        );

        assert!(results.is_empty());
    }

    #[test]
    fn scan_reports_progress() {
        let dir = tempdir().unwrap();
        let mut messages = Vec::new();
        scan(
            &[dir.path().to_path_buf()],
            &crate::cleaners::all(),
            &ScanOptions {
                skip_global: true,
                ..ScanOptions::default()
            },
            |message| messages.push(message.to_string()),
        );
        assert!(messages.iter().any(|m| m.starts_with("Walking")));
    }
}
