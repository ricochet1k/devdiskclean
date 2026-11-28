//! Regression: nothing a cleaner runs may write to the terminal.
//!
//! The TUI owns the terminal. A subprocess that inherits stdout (this is how
//! `docker rmi` used to dump `Untagged:`/`Deleted:` lines into the middle of the
//! interface) corrupts the display and looks like garbage.
//!
//! The test spawns the real binary with a stub `docker` on PATH and `$HOME`
//! pointed at a temp dir, so nothing outside the temp dirs can be touched.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::tempdir;

fn write_stub_docker(bin_dir: &Path) -> PathBuf {
    let path = bin_dir.join("docker");
    fs::write(
        &path,
        r#"#!/bin/sh
case "$1" in
  images)  echo "deadbeefcafe|1.1GB" ;;
  system)  echo "Build Cache|1.1GB" ;;
  rmi)     echo "LEAKED-STDOUT-Untagged: deadbeefcafe"
           echo "LEAKED-STDERR-Deleted" >&2 ;;
  builder) echo "LEAKED-STDOUT-build-cache-pruned"
           echo "LEAKED-STDERR-cache" >&2 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn docker_output_never_reaches_the_terminal() {
    let home = tempdir().unwrap();
    let bin = tempdir().unwrap();
    let empty = tempdir().unwrap();
    write_stub_docker(bin.path());

    // Prepend the stub so `docker` resolves to it.
    let path = format!(
        "{}:{}",
        bin.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );

    let output = Command::new(env!("CARGO_BIN_EXE_devdiskclean"))
        .args([
            "--paths",
            empty.path().to_str().unwrap(),
            "--all",
            "--delete-globals",
            "--yes",
            "--json",
        ])
        // Scoped HOME: global discovery only ever sees this temp directory.
        .env("HOME", home.path())
        .env("XDG_CACHE_HOME", home.path().join(".cache"))
        .env("PATH", path)
        .output()
        .expect("binary runs");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        output.status.success(),
        "exit {:?}\nstdout: {stdout}\nstderr: {stderr}",
        output.status
    );

    // stdout must be pure JSON: no stray subprocess output interleaved.
    let value: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not JSON ({e}): {stdout}"));

    assert_eq!(value["action"], "delete");
    // The stub reports one dangling image and a build cache.
    assert_eq!(
        value["deletion"]["deleted_items"], 2,
        "stub targets should be deleted: {stdout}"
    );
    assert_eq!(value["deletion"]["failed_items"], 0);

    // Parsing succeeded already, so no subprocess bytes were interleaved; the
    // process's stderr must be clean as well.
    assert!(
        !stderr.contains("LEAKED-"),
        "subprocess output leaked to the terminal's stderr:\n{stderr}"
    );
}

/// A failing `docker` must not leak either, and must be reported as a failure.
#[test]
fn failing_subprocess_output_is_captured_not_printed() {
    let home = tempdir().unwrap();
    let bin = tempdir().unwrap();
    let empty = tempdir().unwrap();

    let docker = bin.path().join("docker");
    fs::write(
        &docker,
        r#"#!/bin/sh
case "$1" in
  images) echo "badc0ffee|1.1GB" ;;
  system) echo "Build Cache|0B" ;;
  rmi)    echo "LEAKED-STDOUT-would-be-verbose"; echo "LEAKED-STDERR-error" >&2; exit 1 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&docker, fs::Permissions::from_mode(0o755)).unwrap();

    let path = format!(
        "{}:{}",
        bin.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );

    let output = Command::new(env!("CARGO_BIN_EXE_devdiskclean"))
        .args([
            "--paths",
            empty.path().to_str().unwrap(),
            "--all",
            "--delete-globals",
            "--yes",
            "--json",
        ])
        .env("HOME", home.path())
        .env("XDG_CACHE_HOME", home.path().join(".cache"))
        .env("PATH", path)
        .output()
        .expect("binary runs");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let value: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("stdout is not JSON ({e}): {stdout}"));

    assert_eq!(
        value["deletion"]["failed_items"], 1,
        "a failing rmi must be reported: {stdout}"
    );

    // Captured stderr belongs in the structured failure, so it is useful rather
    // than scribbled on the screen.
    let error = value["deletion"]["failures"][0]["error"]
        .as_str()
        .expect("failure has an error message");
    assert!(
        error.contains("LEAKED-STDERR-error"),
        "captured stderr should be surfaced in the report: {error}"
    );

    // Captured stdout is not echoed anywhere, and the terminal stderr is clean.
    assert!(!stdout.contains("LEAKED-STDOUT"));
    assert!(
        !stderr.contains("LEAKED-"),
        "failed subprocess output leaked to the terminal:\n{stderr}"
    );
}
