use std::path::Path;

use crate::cleaners::{Cleaner, PruneRule};
use crate::models::{Category, DiscoveryResult, RiskLevel};

pub struct PythonCleaner;

const ANCHOR_FILES: &[&str] = &["requirements.txt", "pyproject.toml", "setup.py", "Pipfile"];
const VENV_DIRS: &[&str] = &["venv", ".venv", "env", ".env"];
/// Tool caches that live inside the project.
const CACHE_DIRS: &[&str] = &[
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    ".tox",
    ".nox",
    "htmlcov",
];
/// setuptools/hatch output.
const BUILD_DIRS: &[&str] = &["dist", "build"];

impl Cleaner for PythonCleaner {
    fn id(&self) -> &str {
        "python"
    }
    fn name(&self) -> &str {
        "Python Cleaner"
    }
    fn description(&self) -> &str {
        "Removes virtual environments and bytecode caches."
    }

    fn triggers(&self) -> &[&str] {
        &[
            "requirements.txt",
            "pyproject.toml",
            "setup.py",
            "Pipfile",
            "venv",
            ".venv",
            "__pycache__",
        ]
    }

    fn prunable(&self) -> Vec<PruneRule> {
        BUILD_DIRS
            .iter()
            .map(|dir| PruneRule {
                dir,
                anchors: &["pyproject.toml", "setup.py"],
                anchor_exts: &[],
            })
            .collect()
    }

    fn on_trigger(&self, parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        let mut results = Vec::new();

        // A virtualenv is only safe to identify when the project has an anchor,
        // otherwise any directory called "env" would be a candidate.
        let has_anchor = ANCHOR_FILES.iter().any(|f| parent.join(f).is_file());

        if has_anchor {
            for dir_name in VENV_DIRS {
                let venv = parent.join(dir_name);
                let looks_like_venv =
                    venv.join("bin/python").exists() || venv.join("Scripts/python.exe").exists();
                if venv.is_dir() && looks_like_venv {
                    results.push(DiscoveryResult::local(
                        &venv,
                        parent,
                        Category::BuildArtifact,
                        self.id(),
                        "Recreate it with your tool of choice (pip, poetry, uv).",
                    ));
                }
            }

            for dir_name in CACHE_DIRS {
                let cache = parent.join(dir_name);
                if cache.is_dir() {
                    let mut result = DiscoveryResult::local(
                        &cache,
                        parent,
                        Category::Temporary,
                        self.id(),
                        "Tool cache; regenerated on the next run.",
                    );
                    result.risk_level = RiskLevel::Low;
                    results.push(result);
                }
            }

            for dir_name in BUILD_DIRS {
                let build = parent.join(dir_name);
                if build.is_dir() {
                    results.push(DiscoveryResult::local(
                        &build,
                        parent,
                        Category::BuildArtifact,
                        self.id(),
                        "'python -m build' regenerates it.",
                    ));
                }
            }

            // *.egg-info directories, matched by suffix.
            if let Ok(entries) = std::fs::read_dir(parent) {
                for entry in entries.filter_map(|entry| entry.ok()) {
                    let path = entry.path();
                    let is_egg_info = path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .map(|name| name.ends_with(".egg-info"))
                        .unwrap_or(false);
                    if is_egg_info && path.is_dir() {
                        results.push(DiscoveryResult::local(
                            &path,
                            parent,
                            Category::BuildArtifact,
                            self.id(),
                            "Recreated by the next editable install.",
                        ));
                    }
                }
            }
        }

        let pycache = parent.join("__pycache__");
        if pycache.is_dir() {
            let mut result = DiscoveryResult::local(
                &pycache,
                parent,
                Category::Temporary,
                self.id(),
                "Bytecode cache; Python regenerates it.",
            );
            // A bytecode cache is never interesting enough to warrant risk
            // escalation from unrelated repository state.
            result.risk_level = RiskLevel::Low;
            results.push(result);
        }

        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_python_discovery_positive_venv() {
        let dir = tempdir().unwrap();
        let path = dir.path();

        fs::write(path.join("requirements.txt"), "").unwrap();
        let venv = path.join(".venv");
        fs::create_dir_all(venv.join("bin")).unwrap();
        fs::write(venv.join("bin/python"), "").unwrap();

        let results = PythonCleaner.on_trigger(path, "requirements.txt");

        assert_eq!(results.len(), 1);
        assert!(results[0].target.key().contains(".venv"));
    }

    #[test]
    fn test_python_discovery_positive_pycache() {
        let dir = tempdir().unwrap();
        let path = dir.path();

        let pycache = path.join("__pycache__");
        fs::create_dir(&pycache).unwrap();
        fs::write(pycache.join("module.pyc"), "data").unwrap();

        let results = PythonCleaner.on_trigger(path, "__pycache__");

        assert_eq!(results.len(), 1);
        assert!(results[0].target.key().contains("__pycache__"));
        assert_eq!(results[0].risk_level, RiskLevel::Low);
    }

    #[test]
    fn test_python_discovery_negative_venv_no_anchor() {
        let dir = tempdir().unwrap();
        let path = dir.path();

        // NO requirements.txt
        let venv = path.join(".venv");
        fs::create_dir_all(venv.join("bin")).unwrap();
        fs::write(venv.join("bin/python"), "").unwrap();

        assert_eq!(PythonCleaner.on_trigger(path, ".venv").len(), 0);
    }
}
