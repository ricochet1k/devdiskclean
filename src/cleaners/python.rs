use std::path::Path;
use crate::models::{Category, DiscoveryResult, RiskLevel};
use crate::cleaners::{Cleaner, calculate_dir_size, find_root_indices};
use chrono::{DateTime, Utc};
use ratatui::text::Line;

pub struct PythonCleaner;

impl Cleaner for PythonCleaner {
    fn id(&self) -> &str { "python" }
    fn name(&self) -> &str { "Python Cleaner" }
    fn description(&self) -> &str { "Removes virtual environments and bytecode caches." }

    fn triggers(&self) -> &[&str] {
        &["requirements.txt", "pyproject.toml", "setup.py", "Pipfile", "venv", ".venv", "__pycache__"]
    }

    fn on_trigger(&self, parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        let mut results = Vec::new();
        
        let has_anchor = parent.join("requirements.txt").exists() || 
                         parent.join("pyproject.toml").exists() ||
                         parent.join("setup.py").exists() ||
                         parent.join("Pipfile").exists();

        if has_anchor {
            let venv_dirs = vec!["venv", ".venv", "env", ".env"];
            for dir_name in venv_dirs {
                let venv_path = parent.join(dir_name);
                if venv_path.exists() && venv_path.is_dir() && 
                   (venv_path.join("bin/python").exists() || venv_path.join("Scripts/python.exe").exists()) {
                    let size = calculate_dir_size(&venv_path);
                    let metadata = venv_path.metadata().ok();
                    let last_accessed = metadata.and_then(|m| m.accessed().ok())
                        .map(|t| DateTime::<Utc>::from(t));

                    let is_dirty = crate::utils::is_git_dirty(parent);
                    let (risk_level, risk_justification) = if is_dirty {
                        (RiskLevel::Medium, "Project has uncommitted git changes.".to_string())
                    } else {
                        (RiskLevel::Low, "Virtual env can be recreated via pip/poetry.".to_string())
                    };

                    let (repo_root_index, project_root_index) = find_root_indices(&venv_path, parent);

                    results.push(DiscoveryResult {
                        id: venv_path.to_string_lossy().to_string(),
                        size,
                        last_accessed,
                        category: Category::BuildArtifact,
                        risk_level,
                        risk_justification,
                        cleaner_id: self.id().to_string(),
                        repo_root_index,
                        project_root_index,
                    });
                }
            }
        }

        let pycache = parent.join("__pycache__");
        if pycache.exists() && pycache.is_dir() {
            let size = calculate_dir_size(&pycache);
            let metadata = pycache.metadata().ok();
            let last_accessed = metadata.and_then(|m| m.accessed().ok())
                .map(|t| DateTime::<Utc>::from(t));

            let (repo_root_index, project_root_index) = find_root_indices(&pycache, parent);

            results.push(DiscoveryResult {
                id: pycache.to_string_lossy().to_string(),
                size,
                last_accessed,
                category: Category::Temporary,
                risk_level: RiskLevel::Low,
                risk_justification: "Bytecode cache; Python will regenerate it.".to_string(),
                cleaner_id: self.id().to_string(),
                repo_root_index,
                project_root_index,
            });
        }
        results
    }

    fn format_location<'a>(&self, result: &'a DiscoveryResult) -> Line<'a> {
        crate::cleaners::format_standard_path(&result.id, result.repo_root_index, result.project_root_index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use std::fs;

    #[test]
    fn test_python_discovery_positive_venv() {
        let dir = tempdir().unwrap();
        let path = dir.path();
        
        fs::write(path.join("requirements.txt"), "").unwrap();
        let venv = path.join(".venv");
        fs::create_dir_all(venv.join("bin")).unwrap();
        fs::write(venv.join("bin/python"), "").unwrap();

        let cleaner = PythonCleaner;
        let results = cleaner.on_trigger(path, "requirements.txt");
        
        assert_eq!(results.len(), 1);
        assert!(results[0].id.contains(".venv"));
    }

    #[test]
    fn test_python_discovery_positive_pycache() {
        let dir = tempdir().unwrap();
        let path = dir.path();
        
        let pycache = path.join("__pycache__");
        fs::create_dir(&pycache).unwrap();
        fs::write(pycache.join("module.pyc"), "data").unwrap();

        let cleaner = PythonCleaner;
        let results = cleaner.on_trigger(path, "__pycache__");
        
        assert_eq!(results.len(), 1);
        assert!(results[0].id.contains("__pycache__"));
    }

    #[test]
    fn test_python_discovery_negative_venv_no_anchor() {
        let dir = tempdir().unwrap();
        let path = dir.path();
        
        // NO requirements.txt
        let venv = path.join(".venv");
        fs::create_dir_all(venv.join("bin")).unwrap();
        fs::write(venv.join("bin/python"), "").unwrap();

        let cleaner = PythonCleaner;
        let results = cleaner.on_trigger(path, ".venv");
        
        assert_eq!(results.len(), 0);
    }
}
