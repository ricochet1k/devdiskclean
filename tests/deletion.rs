//! End-to-end safety tests through the public API: scan a fixture, then delete
//! through the registered cleaners. These are the tests that would catch a
//! regression in the parts of the code that can actually destroy data.

use std::fs;
use std::path::Path;
use std::sync::mpsc;

use devdiskclean::cleaners;
use devdiskclean::models::{RiskLevel, Target};
use devdiskclean::scan::{ScanOptions, scan};
use devdiskclean::utils::{DeletionMsg, delete_path_with_progress};
use tempfile::tempdir;

fn scan_all(root: &Path) -> Vec<devdiskclean::models::DiscoveryResult> {
    scan(
        &[root.to_path_buf()],
        &cleaners::all(),
        &ScanOptions {
            skip_global: true,
            days: None,
            all: true,
        },
        |_| {},
    )
}

fn cleaner_for(id: &str) -> std::sync::Arc<dyn cleaners::Cleaner> {
    cleaners::all()
        .into_iter()
        .find(|cleaner| cleaner.id() == id)
        .unwrap_or_else(|| panic!("no cleaner registered for '{id}'"))
}

/// C1: a directory symlink inside an artifact (the npm/pnpm workspace layout)
/// must be unlinked, never traversed.
#[cfg(unix)]
#[test]
fn deleting_a_workspace_artifact_does_not_follow_symlinks() {
    let dir = tempdir().unwrap();
    let project = dir.path().join("project");
    let precious = dir.path().join("packages/ui");

    fs::create_dir_all(&precious).unwrap();
    fs::write(precious.join("index.ts"), "export const shipit = true;").unwrap();

    fs::create_dir_all(project.join("node_modules/@org")).unwrap();
    fs::write(project.join("package.json"), "{}").unwrap();
    fs::write(
        project.join("node_modules/@org/lib.js"),
        "module.exports = 1;",
    )
    .unwrap();
    std::os::unix::fs::symlink(&precious, project.join("node_modules/@org/ui")).unwrap();

    let results = scan_all(&project);
    let artifact = results
        .iter()
        .find(|r| r.cleaner_id == "node" && r.target.key().ends_with("node_modules"))
        .expect("node_modules discovered");

    let (tx, _rx) = mpsc::channel();
    cleaner_for("node")
        .delete(&artifact.target, &tx)
        .expect("deletion succeeds");

    assert!(!project.join("node_modules").exists(), "artifact removed");
    assert!(
        precious.join("index.ts").is_file(),
        "symlink target must survive"
    );
}

/// C6: a committed artifact directory is High risk, because regenerating it
/// cannot restore the content that only exists in the working tree.
#[test]
fn committed_artifacts_are_high_risk() {
    let dir = tempdir().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(project.join("node_modules")).unwrap();
    fs::write(project.join("package.json"), "{}").unwrap();
    fs::write(project.join("node_modules/lib.js"), "committed").unwrap();

    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(&project)
            .output()
            .expect("git runs")
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "t@example.invalid"]);
    git(&["config", "user.name", "t"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "init"]);

    let results = scan_all(&project);
    let artifact = results
        .iter()
        .find(|r| r.target.key().ends_with("node_modules"))
        .expect("node_modules discovered");

    assert_eq!(
        artifact.risk_level,
        RiskLevel::High,
        "tracked files inside the target must escalate risk"
    );
    assert!(artifact.risk_justification.contains("Tracked files"));
}

/// A normal, gitignored artifact stays Low: being ignored is the expected state.
#[test]
fn gitignored_artifacts_stay_low_risk() {
    let dir = tempdir().unwrap();
    let project = dir.path().join("project");
    fs::create_dir_all(project.join("node_modules")).unwrap();
    fs::write(project.join("package.json"), "{}").unwrap();
    fs::write(project.join("node_modules/lib.js"), "generated").unwrap();
    fs::write(project.join(".gitignore"), "node_modules/\n").unwrap();

    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(&project)
            .output()
            .expect("git runs")
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "t@example.invalid"]);
    git(&["config", "user.name", "t"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "init"]);

    let results = scan_all(&project);
    let artifact = results
        .iter()
        .find(|r| r.target.key().ends_with("node_modules"))
        .expect("node_modules discovered");

    assert_eq!(artifact.risk_level, RiskLevel::Low);
}

/// C5: a cleaner refusing a target it does not own must surface an error rather
/// than silently "succeeding".
#[test]
fn mismatched_target_kind_is_an_error() {
    let (tx, _rx) = mpsc::channel::<DeletionMsg>();
    let outcome = cleaner_for("node").delete(&Target::DockerImage("abc123".to_string()), &tx);
    assert!(outcome.is_err());
}

/// C4: deleting a path that no longer exists is an error, not a silent success.
#[test]
fn deleting_a_missing_path_is_an_error() {
    let dir = tempdir().unwrap();
    let (tx, _rx) = mpsc::channel();
    let outcome = delete_path_with_progress(&dir.path().join("gone"), &tx);
    assert!(outcome.is_err());
}

/// A read-only directory must report failure instead of pretending to work.
/// Skipped when running as root, where permissions are not enforced.
#[cfg(unix)]
#[test]
fn unwritable_directories_report_failure() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempdir().unwrap();
    let locked = dir.path().join("locked");
    fs::create_dir(&locked).unwrap();
    fs::write(locked.join("file"), "x").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();

    // Root bypasses the permission bits; skip rather than assert the wrong thing.
    if fs::write(locked.join("probe"), "x").is_ok() {
        let _ = fs::set_permissions(&locked, fs::Permissions::from_mode(0o755));
        return;
    }

    let (tx, _rx) = mpsc::channel();
    let outcome = delete_path_with_progress(&locked, &tx);
    let _ = fs::set_permissions(&locked, fs::Permissions::from_mode(0o755));

    assert!(
        outcome.is_err(),
        "an undeletable tree must not report success"
    );
}

/// Scanning a project must never report its sources as artifacts.
#[test]
fn sources_are_never_reported_as_artifacts() {
    let dir = tempdir().unwrap();
    let project = dir.path().join("app");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::create_dir_all(project.join("build")).unwrap();
    fs::write(project.join("src/main.rs"), "fn main() {}").unwrap();
    fs::write(project.join("build/handwritten.txt"), "keep me").unwrap();

    let results = scan_all(&project);
    let keys: Vec<String> = results.iter().map(|r| r.target.key()).collect();

    // An unanchored `build/` is not an artifact.
    assert!(!keys.iter().any(|k| k.ends_with("/build")));
    assert!(!keys.iter().any(|k| k.ends_with("/src")));
}
