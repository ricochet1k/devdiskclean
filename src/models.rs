use std::fmt;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use ratatui::style::Color;
/// What a cleaner is pointing at. Replaces the old `id: String`, which
/// conflated filesystem paths, display strings, and delete-dispatch keys
/// (see TRACKING.md C4 / D1).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Target {
    /// A filesystem path. Stored losslessly so non-UTF-8 names survive.
    Path(PathBuf),
    /// A dangling docker image.
    DockerImage(String),
    /// The docker build cache.
    DockerBuildCache,
}

impl Target {
    pub fn path(p: impl Into<PathBuf>) -> Self {
        Target::Path(p.into())
    }
    pub fn key(&self) -> String {
        match self {
            Target::Path(p) => p.to_string_lossy().into_owned(),
            Target::DockerImage(id) => format!("docker://image/{id}"),
            Target::DockerBuildCache => "docker://build-cache".to_string(),
        }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.key())
    }
}

/// How `size` was measured. Sparse files (notably `Docker.raw`) report very
/// different logical and allocated sizes, and a JSON consumer comparing against
/// `du` needs to know which one it is looking at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeBasis {
    /// Sum of file lengths, as reported by `ls -l`.
    Logical,
    /// Blocks actually allocated on disk.
    Allocated,
}

impl SizeBasis {
    pub fn as_str(self) -> &'static str {
        match self {
            SizeBasis::Logical => "logical",
            SizeBasis::Allocated => "allocated",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    BuildArtifact,
    PackageCache,
    SimulatorImage,
    Temporary,
}

impl std::fmt::Display for Category {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Category::BuildArtifact => write!(f, "Build Artifact"),
            Category::PackageCache => write!(f, "Package Cache"),
            Category::SimulatorImage => write!(f, "Simulator Image"),
            Category::Temporary => write!(f, "Temporary"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskLevel {
    Low,
    Medium,
    High,
}

impl RiskLevel {
    pub fn to_color(self) -> Color {
        match self {
            RiskLevel::Low => Color::Green,
            RiskLevel::Medium => Color::Yellow,
            RiskLevel::High => Color::Red,
        }
    }
}

impl std::fmt::Display for RiskLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RiskLevel::Low => write!(f, "Low"),
            RiskLevel::Medium => write!(f, "Medium"),
            RiskLevel::High => write!(f, "High"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DiscoveryResult {
    pub target: Target,
    pub size: u64,
    pub size_basis: SizeBasis,
    /// Newest modification time found inside the target (see TRACKING.md B11).
    /// Directory atime is not a useful staleness signal.
    pub last_modified: Option<DateTime<Utc>>,
    pub category: Category,
    pub risk_level: RiskLevel,
    pub risk_justification: String,
    pub cleaner_id: String,
    /// Index of the path component that is the repo root (contains .git)
    pub repo_root_index: Option<usize>,
    /// Index of the path component that is the project root (contains anchor file)
    pub project_root_index: Option<usize>,
    /// Whether this result is global (system-level) or local (scanned paths)
    pub is_global: bool,
}
