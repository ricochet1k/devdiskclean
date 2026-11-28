//! The JSON document is a public contract: scripts and CI parse it.

use std::fs;
use std::path::PathBuf;

use devdiskclean::cleaners;
use devdiskclean::output::{Action, Report, SCHEMA_VERSION};
use devdiskclean::scan::{ScanOptions, scan};
use serde_json::Value;
use tempfile::tempdir;

#[test]
fn scan_report_is_parseable_and_matches_the_findings() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("app");
    fs::create_dir_all(root.join("dist")).unwrap();
    fs::write(root.join("package.json"), "{}").unwrap();
    fs::write(root.join("dist/bundle.js"), vec![b'x'; 6]).unwrap();

    let cleaners = cleaners::all();
    let results = scan(
        std::slice::from_ref(&root),
        &cleaners,
        &ScanOptions {
            skip_global: true,
            days: None,
            all: true,
        },
        |_| {},
    );

    let report = Report {
        action: Action::Scan,
        results: &results,
        scanned_paths: std::slice::from_ref(&root),
        disk_free_bytes: None,
        selection: None,
        held_back: &[],
        deletion: None,
    };
    let value: Value = serde_json::from_str(&report.to_string_pretty()).unwrap();

    assert_eq!(value["schema_version"], SCHEMA_VERSION);
    assert_eq!(value["action"], "scan");
    assert_eq!(value["summary"]["items"], 1);
    assert_eq!(value["items"][0]["cleaner"], "web");
    assert_eq!(value["items"][0]["size_bytes"], 6);
    assert_eq!(value["items"][0]["target"]["kind"], "path");
    assert_eq!(
        value["scanned_paths"][0],
        Value::String(root.to_string_lossy().into_owned())
    );

    for key in ["selection", "held_back", "deletion"] {
        assert!(value.get(key).is_some(), "missing key {key}");
        assert!(value[key].is_null());
    }
}

#[test]
fn empty_scan_still_produces_a_valid_document() {
    let dir = tempdir().unwrap();
    let report = Report {
        action: Action::Scan,
        results: &[],
        scanned_paths: &[PathBuf::from("/nowhere")],
        disk_free_bytes: None,
        selection: None,
        held_back: &[],
        deletion: None,
    };
    let value: Value = serde_json::from_str(&report.to_string_pretty()).unwrap();

    assert_eq!(value["summary"]["items"], 0);
    assert_eq!(value["items"], serde_json::json!([]));
    assert_eq!(value["summary"]["reclaimable_bytes"], 0);
    let _ = dir;
}
