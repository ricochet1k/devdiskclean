use std::collections::HashMap;
#[cfg(unix)]
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::SystemTime;

use anyhow::{Result, bail};
use chrono::{DateTime, Utc};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use walkdir::WalkDir;

use crate::models::{Category, DiscoveryResult, RiskLevel, SizeBasis, Target};
use crate::utils::{DeletionMsg, delete_path_with_progress, find_git_root, project_risk};

pub trait Cleaner: Send + Sync {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    fn description(&self) -> &str;

    fn triggers(&self) -> &[&str];

    /// File extensions that identify this cleaner's projects, e.g. `csproj`.
    /// Cheaper than scanning for a list of exact names.
    fn trigger_extensions(&self) -> &[&str] {
        &[]
    }

    /// Directories this cleaner knows to be artifacts, together with the anchors
    /// that confirm it. Keeps prune knowledge next to the discovery logic instead
    /// of hard-coding it in the walker (TRACKING.md B2 / Tier 2).
    fn prunable(&self) -> Vec<PruneRule> {
        Vec::new()
    }

    fn on_trigger(&self, parent: &Path, trigger: &str) -> Vec<DiscoveryResult>;

    fn global_discovery(&self) -> Vec<DiscoveryResult> {
        Vec::new()
    }

    fn format_location(&self, result: &DiscoveryResult) -> Line<'static> {
        match &result.target {
            Target::Path(path) => {
                format_standard_path(path, result.repo_root_index, result.project_root_index)
            }
            other => Line::from(other.to_string()),
        }
    }

    fn delete(&self, target: &Target, tx: &Sender<DeletionMsg>) -> Result<()> {
        match target {
            Target::Path(path) => {
                delete_path_with_progress(path, tx)?;
                Ok(())
            }
            other => bail!("cleaner '{}' cannot delete {}", self.id(), other),
        }
    }
}

/// Every cleaner, in one place. Registration used to be duplicated in `main`
/// and in the deletion thread, which risked a dispatch panic (TRACKING.md B9).
pub fn all() -> Vec<Arc<dyn Cleaner>> {
    let mut cleaners: Vec<Arc<dyn Cleaner>> = vec![
        Arc::new(node::NodeCleaner),
        Arc::new(rust::RustCleaner),
        Arc::new(xcode::XcodeCleaner),
        Arc::new(cargo::CargoCacheCleaner),
        Arc::new(python::PythonCleaner),
        Arc::new(docker::DockerCleaner),
        Arc::new(java::JavaCleaner),
        Arc::new(flutter::FlutterCleaner),
        Arc::new(homebrew::HomebrewCleaner),
        Arc::new(android::AndroidCleaner),
        Arc::new(cocoapods::CocoaPodsCleaner),
        Arc::new(caches::CachesCleaner),
    ];
    cleaners.extend(projects::all());
    cleaners
}

/// A directory name that may be skipped during the walk, confirmed by an anchor
/// in its parent so that source directories are never pruned by bare name.
#[derive(Debug, Clone, Copy)]
pub struct PruneRule {
    /// Directory name; a trailing `*` makes it a prefix glob.
    pub dir: &'static str,
    /// Files (or relative paths) in the parent that confirm the directory.
    pub anchors: &'static [&'static str],
    /// File extensions in the parent that confirm the directory.
    pub anchor_exts: &'static [&'static str],
}

/// Anchor-confirmed prune rules collected from every cleaner.
#[derive(Default)]
pub struct PruneIndex {
    exact: HashMap<&'static str, Vec<PruneRule>>,
    prefix: Vec<(&'static str, PruneRule)>,
}

impl PruneIndex {
    pub fn new(cleaners: &[Arc<dyn Cleaner>]) -> Self {
        let mut index = PruneIndex::default();
        for cleaner in cleaners {
            for rule in cleaner.prunable() {
                if let Some(prefix) = rule.dir.strip_suffix('*') {
                    index.prefix.push((prefix, rule));
                } else {
                    index.exact.entry(rule.dir).or_default().push(rule);
                }
            }
        }
        index
    }

    pub fn should_prune(&self, path: &Path) -> bool {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        let parent = path.parent().unwrap_or(Path::new("."));

        let matches = self
            .exact
            .get(name)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .chain(
                self.prefix
                    .iter()
                    .filter(|(prefix, _)| name.starts_with(prefix))
                    .map(|(_, rule)| rule),
            );

        matches.into_iter().any(|rule| rule.confirms(parent))
    }
}

impl PruneRule {
    fn confirms(&self, parent: &Path) -> bool {
        if self
            .anchors
            .iter()
            .any(|anchor| parent.join(anchor).is_file())
        {
            return true;
        }
        if self.anchor_exts.is_empty() {
            return false;
        }
        let Ok(entries) = std::fs::read_dir(parent) else {
            return false;
        };
        entries.filter_map(|entry| entry.ok()).any(|entry| {
            entry
                .path()
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| self.anchor_exts.contains(&ext))
                .unwrap_or(false)
        })
    }
}

pub struct DirStats {
    pub size: u64,
    /// Space actually allocated on disk (block-rounded, sparse-aware).
    pub allocated: u64,
    pub newest_mtime: Option<DateTime<Utc>>,
}

/// Size and freshness of a directory tree.
///
/// - Hardlinks are counted once (TRACKING.md C2), so pnpm/Cargo stores that
///   hardlink into a shared global directory are not reported as 5-10x reality.
/// - Symlinks are never followed, mirroring the deletion behaviour.
/// - Freshness is the newest mtime *inside* the tree, not the directory's atime
///   (TRACKING.md B11).
pub fn dir_stats(path: &Path) -> DirStats {
    let mut size = 0u64;
    let mut allocated = 0u64;
    let mut newest: Option<SystemTime> = None;
    #[cfg(unix)]
    let mut seen: HashSet<(u64, u64)> = HashSet::new();

    for entry in WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_map(|entry| entry.ok())
    {
        let Ok(metadata) = entry.metadata() else {
            continue;
        };

        if metadata.is_file() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                if !seen.insert((metadata.dev(), metadata.ino())) {
                    continue;
                }
            }
            size += metadata.len();
            allocated += allocated_bytes(&metadata);
        }

        if let Ok(modified) = metadata.modified() {
            newest = Some(match newest {
                Some(previous) if previous >= modified => previous,
                _ => modified,
            });
        }
    }

    DirStats {
        size,
        allocated,
        newest_mtime: newest.map(DateTime::<Utc>::from),
    }
}

impl DiscoveryResult {
    /// A project-local artifact. Risk and justification are derived centrally so
    /// every cleaner applies the same safety policy (TRACKING.md C6 / D2).
    pub fn local(
        target: &Path,
        project_root: &Path,
        category: Category,
        cleaner_id: &str,
        restore_hint: &str,
    ) -> Self {
        let stats = dir_stats(target);
        let (risk_level, risk_justification) = project_risk(project_root, target, restore_hint);
        let (repo_root_index, project_root_index) = find_root_indices(target, project_root);

        Self {
            target: Target::path(target),
            size: stats.size,
            size_basis: SizeBasis::Logical,
            last_modified: stats.newest_mtime,
            category,
            risk_level,
            risk_justification,
            cleaner_id: cleaner_id.to_string(),
            repo_root_index,
            project_root_index,
            is_global: false,
        }
    }

    /// A system-level cache or artifact outside any project.
    pub fn global(
        target: &Path,
        category: Category,
        cleaner_id: &str,
        risk_level: RiskLevel,
        risk_justification: &str,
    ) -> Self {
        let stats = dir_stats(target);

        Self {
            target: Target::path(target),
            size: stats.size,
            size_basis: SizeBasis::Logical,
            last_modified: stats.newest_mtime,
            category,
            risk_level,
            risk_justification: risk_justification.to_string(),
            cleaner_id: cleaner_id.to_string(),
            repo_root_index: None,
            project_root_index: find_last_index(target),
            is_global: true,
        }
    }

    /// Like [`Self::global`], but reports allocated size instead of logical size.
    /// For sparse files such as `Docker.raw` the logical length is meaningless
    /// (see TRACKING.md B16).
    pub fn global_allocated(
        target: &Path,
        category: Category,
        cleaner_id: &str,
        risk_level: RiskLevel,
        risk_justification: &str,
    ) -> Self {
        let mut result = Self::global(target, category, cleaner_id, risk_level, risk_justification);
        result.size = dir_stats(target).allocated;
        result.size_basis = SizeBasis::Allocated;
        result
    }
}

#[cfg(unix)]
fn allocated_bytes(metadata: &std::fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    metadata.blocks() * 512
}

#[cfg(not(unix))]
fn allocated_bytes(metadata: &std::fs::Metadata) -> u64 {
    metadata.len()
}

/// Indices of the components to highlight in the TUI.
///
/// `project_root_index` is derived from the project root itself rather than
/// assuming the target is its direct child (TRACKING.md D3).
pub fn find_root_indices(target: &Path, project_root: &Path) -> (Option<usize>, Option<usize>) {
    let target_components = target.components().count();
    let project_components = project_root.components().count();

    let project_root_index = if project_components > 0 && project_components <= target_components {
        Some(project_components - 1)
    } else {
        None
    };

    let repo_root_index = find_git_root(project_root)
        .map(|repo| repo.components().count())
        .filter(|count| *count > 0 && *count <= target_components)
        .map(|count| count - 1);

    (repo_root_index, project_root_index)
}

pub fn find_last_index(path: &Path) -> Option<usize> {
    let count = path.components().count();
    if count > 0 { Some(count - 1) } else { None }
}

pub fn format_standard_path(
    path: &Path,
    repo_idx: Option<usize>,
    proj_idx: Option<usize>,
) -> Line<'static> {
    let components: Vec<_> = path.components().collect();
    let mut spans = Vec::new();

    for (i, comp) in components.iter().enumerate() {
        let s = comp.as_os_str().to_string_lossy();
        let is_highlight = Some(i) == repo_idx || Some(i) == proj_idx;
        if is_highlight {
            spans.push(Span::styled(
                s.to_string(),
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ));
        } else {
            spans.push(Span::styled(
                s.to_string(),
                Style::default().fg(Color::DarkGray),
            ));
        }
        // Separator, except after the root prefix (which already ends in a slash).
        if i < components.len() - 1 && !matches!(comp, std::path::Component::RootDir) {
            spans.push(Span::styled("/", Style::default().fg(Color::DarkGray)));
        }
    }
    Line::from(spans)
}

pub mod android;
pub mod caches;
pub mod cargo;
pub mod cocoapods;
pub mod docker;
pub mod flutter;
pub mod homebrew;
pub mod java;
pub mod node;
pub mod projects;
pub mod python;
pub mod rust;
pub mod xcode;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[cfg(unix)]
    #[test]
    fn counts_hardlinked_files_once() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        let file = root.join("blob.bin");
        fs::write(&file, vec![0u8; 1000]).unwrap();
        fs::hard_link(&file, root.join("blob-link.bin")).unwrap();

        // Two names, one inode: 1000 bytes of real disk usage.
        assert_eq!(dir_stats(root).size, 1000);
    }

    #[test]
    fn newest_mtime_comes_from_inside_the_tree() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("artifact");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.bin"), b"a").unwrap();

        let stats = dir_stats(&root);
        assert!(stats.newest_mtime.is_some());
        assert!(stats.size > 0);
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_symlinks_when_measuring() {
        let dir = tempdir().unwrap();
        let outside = dir.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("big.bin"), vec![0u8; 10_000]).unwrap();

        let artifact = dir.path().join("artifact");
        fs::create_dir_all(&artifact).unwrap();
        fs::write(artifact.join("small.bin"), vec![0u8; 10]).unwrap();
        std::os::unix::fs::symlink(&outside, artifact.join("link")).unwrap();

        assert_eq!(dir_stats(&artifact).size, 10);
    }

    #[test]
    fn root_indices_are_derived_from_the_project_root() {
        let target = Path::new("/work/repo/packages/app/target");
        let project_root = Path::new("/work/repo/packages/app");
        let (_, project_index) = find_root_indices(target, project_root);

        // "app" is component 4 of the target path.
        assert_eq!(project_index, Some(4));
    }
}
