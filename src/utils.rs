use std::path::Path;
use duct::cmd;

/// Checks if a directory (or its closest git parent) has uncommitted changes.
/// Returns true if the project is "dirty", false otherwise.
pub fn is_git_dirty(path: &Path) -> bool {
    // Optimization: Check if .git exists in the current path or parent before calling git
    let mut current = Some(path);
    let mut is_git = false;
    while let Some(p) = current {
        if p.join(".git").exists() {
            is_git = true;
            break;
        }
        current = p.parent();
    }

    if !is_git {
        return false;
    }

    // Call git but redirect stderr to null to avoid "not a git repository" noise
    let status = cmd!("git", "status", "--porcelain")
        .dir(path)
        .stderr_null() // Silence "not a git repository" errors
        .read();

    match status {
        Ok(stdout) => !stdout.trim().is_empty(),
        Err(_) => false,
    }
}
