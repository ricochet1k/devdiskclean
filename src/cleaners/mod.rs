use std::path::Path;
use crate::models::DiscoveryResult;
use walkdir::WalkDir;
use anyhow::Result;
use ratatui::text::{Line, Span};
use ratatui::style::{Style, Color, Modifier};

pub trait Cleaner {
    fn id(&self) -> &str;
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    
    /// Returns a list of file or directory names that should trigger this cleaner.
    fn triggers(&self) -> &[&str];

    /// Called when one of the triggers is found in a directory.
    /// `parent` is the directory containing the trigger.
    /// `trigger` is the specific name that matched.
    fn on_trigger(&self, parent: &Path, trigger: &str) -> Vec<DiscoveryResult>;

    fn global_discovery(&self) -> Vec<DiscoveryResult> {
        Vec::new()
    }
    
    fn format_location<'a>(&self, result: &'a DiscoveryResult) -> Line<'a> {
        format_standard_path(&result.id, result.repo_root_index, result.project_root_index)
    }

    fn delete(&self, id: &str) -> Result<()> {
        let path = Path::new(id);
        if path.exists() {
            if path.is_dir() { std::fs::remove_dir_all(path)?; }
            else { std::fs::remove_file(path)?; }
        }
        Ok(())
    }
}

/// Helper to find repo root index and project root index for a given path.
pub fn find_root_indices(clutter_path: &Path, project_root: &Path) -> (Option<usize>, Option<usize>) {
    let components: Vec<_> = clutter_path.components().collect();
    
    let project_root_idx = if components.len() >= 2 { Some(components.len() - 2) } else { None };
    
    let mut repo_root_idx = None;
    let mut current = Some(project_root);
    while let Some(p) = current {
        if p.join(".git").exists() {
            let repo_path = p.to_path_buf();
            let repo_comp_count = repo_path.components().count();
            if repo_comp_count > 0 {
                repo_root_idx = Some(repo_comp_count - 1);
            }
            break;
        }
        current = p.parent();
    }

    (repo_root_idx, project_root_idx)
}

/// Helper for global cleaners to highlight the last descriptive folder.
pub fn find_last_index(path: &Path) -> Option<usize> {
    let count = path.components().count();
    if count > 0 { Some(count - 1) } else { None }
}

pub fn format_standard_path<'a>(path_str: &'a str, repo_idx: Option<usize>, proj_idx: Option<usize>) -> Line<'a> {
    let path = Path::new(path_str);
    let components: Vec<_> = path.components().collect();
    let mut spans = Vec::new();

    for (i, comp) in components.iter().enumerate() {
        let s = comp.as_os_str().to_string_lossy();
        
        let is_highlight = Some(i) == repo_idx || Some(i) == proj_idx;
        
        if is_highlight {
            spans.push(Span::styled(s.to_string(), Style::default().fg(Color::White).add_modifier(Modifier::BOLD)));
        } else {
            spans.push(Span::styled(s.to_string(), Style::default().fg(Color::DarkGray)));
        }

        if i < components.len() - 1 {
            spans.push(Span::styled("/", Style::default().fg(Color::DarkGray)));
        }
    }
    Line::from(spans)
}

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
pub mod python;
pub mod docker;
pub mod java;
pub mod flutter;
pub mod homebrew;
pub mod android;
pub mod cocoapods;
