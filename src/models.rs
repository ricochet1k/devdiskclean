use chrono::{DateTime, Utc};
use ratatui::style::Color;

#[derive(Debug, Clone, PartialEq, Eq)]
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
    pub fn to_color(&self) -> Color {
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
    pub id: String,
    pub size: u64,
    pub last_accessed: Option<DateTime<Utc>>,
    pub category: Category,
    pub risk_level: RiskLevel,
    pub risk_justification: String,
    pub cleaner_id: String,
    /// Index of the path component that is the repo root (contains .git)
    pub repo_root_index: Option<usize>,
    /// Index of the path component that is the project root (contains anchor file)
    pub project_root_index: Option<usize>,
}
