use std::path::Path;
use duct::cmd;
use std::sync::mpsc::Sender;

pub enum DeletionMsg {
    Progress { files: usize, bytes: u64 },
    FinishedItem,
}

/// Checks if a directory (or its closest git parent) has uncommitted changes.
pub fn is_git_dirty(path: &Path) -> bool {
    let mut current = Some(path);
    let mut is_git = false;
    while let Some(p) = current {
        if p.join(".git").exists() {
            is_git = true;
            break;
        }
        current = p.parent();
    }

    if !is_git { return false; }

    let status = cmd!("git", "status", "--porcelain")
        .dir(path)
        .stderr_null()
        .read();

    match status {
        Ok(stdout) => !stdout.trim().is_empty(),
        Err(_) => false,
    }
}

/// Recursively deletes a path while reporting progress.
pub fn delete_path_with_progress(path: &Path, tx: &Sender<DeletionMsg>) -> std::io::Result<()> {
    if !path.exists() { return Ok(()); }

    if path.is_file() {
        let size = path.metadata()?.len();
        std::fs::remove_file(path)?;
        let _ = tx.send(DeletionMsg::Progress { files: 1, bytes: size });
    } else if path.is_dir() {
        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            delete_path_with_progress(&entry.path(), tx)?;
        }
        std::fs::remove_dir(path)?;
    }
    Ok(())
}
