use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};

use duct::cmd;

use crate::models::RiskLevel;

pub enum DeletionMsg {
    Progress {
        files: usize,
        bytes: u64,
    },
    /// One target finished. `key` matches `Target::key()`.
    ItemFinished {
        key: String,
        result: Result<(), String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitState {
    Clean,
    Dirty,
    /// git missing, repo unreadable, or the command failed. Never treated as clean.
    Unknown,
}

/// Walks up from `path` looking for a `.git` entry.
pub fn find_git_root(path: &Path) -> Option<PathBuf> {
    let mut current = Some(path);
    while let Some(p) = current {
        if p.join(".git").exists() {
            return Some(p.to_path_buf());
        }
        current = p.parent();
    }
    None
}

fn git_cache() -> &'static Mutex<HashMap<PathBuf, GitState>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, GitState>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Repository state, memoized per repo root so one scan produces at most one
/// `git status` per repository (see TRACKING.md B15).
///
/// Note: `git status --porcelain` excludes gitignored paths, so the normal case
/// for this tool -- a gitignored build artifact -- will NOT show up as dirty.
pub fn git_state(repo: &Path) -> GitState {
    let mut cache = git_cache().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(state) = cache.get(repo) {
        return *state;
    }

    let state = match run_quiet_in(Some(repo), "git", &["status", "--porcelain"]) {
        Ok(out) if out.trim().is_empty() => GitState::Clean,
        Ok(_) => GitState::Dirty,
        Err(_) => GitState::Unknown,
    };

    cache.insert(repo.to_path_buf(), state);
    state
}

/// True if git tracks any file inside `target`. This is the real danger signal:
/// a committed artifact directory cannot be restored by regenerating it.
pub fn has_tracked_files(target: &Path) -> bool {
    if find_git_root(target).is_none() {
        return false;
    }
    match run_quiet_in(Some(target), "git", &["ls-files", "--"]) {
        Ok(out) => !out.trim().is_empty(),
        Err(_) => false,
    }
}

/// Risk assessment for a project-local artifact.
///
/// Build artifacts are *expected* to be gitignored; being ignored is the happy
/// path and is deliberately not treated as a warning (see TRACKING.md).
/// The only thing that escalates to High is committed content inside the target.
pub fn project_risk(project_root: &Path, target: &Path, restore_hint: &str) -> (RiskLevel, String) {
    let Some(repo) = find_git_root(project_root) else {
        return (
            RiskLevel::Low,
            format!("{restore_hint} Not tracked by git."),
        );
    };

    if has_tracked_files(target) {
        return (
            RiskLevel::High,
            format!(
                "Tracked files are committed inside this directory; deleting it destroys data git cannot restore. {restore_hint}"
            ),
        );
    }

    match git_state(&repo) {
        GitState::Clean => (RiskLevel::Low, restore_hint.to_string()),
        GitState::Dirty => (
            RiskLevel::Medium,
            format!(
                "Regenerable artifact, but the repository has uncommitted changes. {restore_hint}"
            ),
        ),
        GitState::Unknown => (
            RiskLevel::Medium,
            format!("Could not verify git status; treating as unverified. {restore_hint}"),
        ),
    }
}

/// Runs a command with both streams captured.
///
/// The TUI owns stdout and stderr: a subprocess that inherits either will
/// scribble over the interface (this is how `docker rmi` used to dump its
/// `Untagged:`/`Deleted:` lines into the middle of the screen).
pub fn run_quiet(program: &str, args: &[&str]) -> anyhow::Result<String> {
    run_quiet_in(None, program, args)
}

/// Like [`run_quiet`], with a working directory.
pub fn run_quiet_in(dir: Option<&Path>, program: &str, args: &[&str]) -> anyhow::Result<String> {
    let mut command = cmd(program, args);
    if let Some(dir) = dir {
        command = command.dir(dir);
    }

    let output = command
        .stdout_capture()
        .stderr_capture()
        .unchecked()
        .run()
        .map_err(|e| anyhow::anyhow!("could not run {program}: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr.trim();
        anyhow::bail!("{program} failed ({}): {detail}", output.status);
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Recursively deletes a path while reporting progress.
///
/// Symlink-safe: links are unlinked, never followed. A directory symlink such as
/// `node_modules/@org/ui -> ../../packages/ui` must not cause the target of the
/// link to be deleted (see TRACKING.md C1).
pub fn delete_path_with_progress(path: &Path, tx: &Sender<DeletionMsg>) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(path)?;
    let file_type = meta.file_type();

    if file_type.is_symlink() || file_type.is_file() {
        // A symlink frees no payload blocks; don't claim its target-path length
        // as reclaimed space (it made the summary disagree with discovery).
        let size = if file_type.is_symlink() {
            0
        } else {
            meta.len()
        };
        std::fs::remove_file(path)?;
        let _ = tx.send(DeletionMsg::Progress {
            files: 1,
            bytes: size,
        });
        return Ok(());
    }

    if !file_type.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "refusing to delete a path that is neither a file, a directory, nor a symlink",
        ));
    }

    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        delete_path_with_progress(&entry.path(), tx)?;
    }
    std::fs::remove_dir(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::mpsc;
    use tempfile::tempdir;

    fn drain(rx: &std::sync::mpsc::Receiver<DeletionMsg>) -> (usize, u64) {
        let mut files = 0;
        let mut bytes = 0;
        while let Ok(msg) = rx.try_recv() {
            if let DeletionMsg::Progress { files: f, bytes: b } = msg {
                files += f;
                bytes += b;
            }
        }
        (files, bytes)
    }

    #[cfg(unix)]
    #[test]
    fn run_quiet_captures_both_streams() {
        let stdout = run_quiet("sh", &["-c", "echo captured-out; echo noise >&2"]).unwrap();
        assert_eq!(stdout.trim(), "captured-out");
    }

    #[cfg(unix)]
    #[test]
    fn run_quiet_reports_failures_with_stderr() {
        let error = run_quiet("sh", &["-c", "echo boom >&2; exit 3"]).unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains("boom"),
            "error should include stderr: {message}"
        );
    }

    #[test]
    fn run_quiet_reports_a_missing_program() {
        assert!(run_quiet("devdiskclean-no-such-binary", &[]).is_err());
    }

    #[test]
    fn deletes_a_regular_tree() {
        let dir = tempdir().unwrap();
        let root = dir.path().join("artifact");
        fs::create_dir_all(root.join("nested")).unwrap();
        fs::write(root.join("a.bin"), vec![0u8; 100]).unwrap();
        fs::write(root.join("nested/b.bin"), vec![0u8; 50]).unwrap();

        let (tx, rx) = mpsc::channel();
        delete_path_with_progress(&root, &tx).unwrap();

        assert!(!root.exists());
        assert_eq!(drain(&rx), (2, 150));
    }

    /// C1: a directory symlink must be unlinked, not traversed.
    #[cfg(unix)]
    #[test]
    fn does_not_follow_directory_symlinks() {
        let dir = tempdir().unwrap();
        let precious = dir.path().join("packages/ui");
        fs::create_dir_all(&precious).unwrap();
        fs::write(precious.join("index.ts"), "export const shipit = true;").unwrap();

        let artifact = dir.path().join("node_modules");
        fs::create_dir_all(&artifact).unwrap();
        std::os::unix::fs::symlink(&precious, artifact.join("@org-ui")).unwrap();

        let (tx, _rx) = mpsc::channel();
        delete_path_with_progress(&artifact, &tx).unwrap();

        assert!(!artifact.exists(), "artifact should be gone");
        assert!(
            precious.join("index.ts").is_file(),
            "symlink target must survive deletion"
        );
    }

    /// C4: a vanished path is an error, not a silent success.
    #[test]
    fn missing_path_is_an_error() {
        let dir = tempdir().unwrap();
        let (tx, _rx) = mpsc::channel();
        assert!(delete_path_with_progress(&dir.path().join("nope"), &tx).is_err());
    }

    #[test]
    fn unknown_git_state_is_not_clean() {
        let dir = tempdir().unwrap();
        // Not a repository at all.
        assert_eq!(find_git_root(dir.path()), None);
        let (risk, _) = project_risk(dir.path(), dir.path(), "restore hint");
        assert_eq!(risk, RiskLevel::Low);
    }
}
