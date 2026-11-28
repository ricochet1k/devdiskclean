//! Machine-readable output.
//!
//! The JSON schema is a public contract: scripts and CI consume it, so field
//! names are explicit here rather than derived from internal enums. Bumping
//! `SCHEMA_VERSION` is a breaking change for consumers.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::models::{Category, DiscoveryResult, RiskLevel, SizeBasis, Target};

pub const SCHEMA_VERSION: u32 = 1;

/// What the process actually did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Listed findings only.
    Scan,
    /// `--delete`/`--delete-globals` without `--yes`.
    DryRun,
    /// Deleted.
    Delete,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Scan => "scan",
            Action::DryRun => "dry_run",
            Action::Delete => "delete",
        }
    }
}

pub fn risk_str(risk: RiskLevel) -> &'static str {
    match risk {
        RiskLevel::Low => "low",
        RiskLevel::Medium => "medium",
        RiskLevel::High => "high",
    }
}

pub fn category_str(category: Category) -> &'static str {
    match category {
        Category::BuildArtifact => "build_artifact",
        Category::PackageCache => "package_cache",
        Category::SimulatorImage => "simulator_image",
        Category::Temporary => "temporary",
    }
}

fn target_value(target: &Target) -> Value {
    match target {
        // JSON is UTF-8 only; a non-UTF-8 path is lossily encoded here, but the
        // deletion path itself uses the exact `PathBuf`.
        Target::Path(path) => json!({
            "kind": "path",
            "path": path.to_string_lossy(),
        }),
        Target::DockerImage(id) => json!({
            "kind": "docker_image",
            "id": id,
        }),
        Target::DockerBuildCache => json!({
            "kind": "docker_build_cache",
        }),
    }
}

pub fn item_value(result: &DiscoveryResult) -> Value {
    json!({
        "target": target_value(&result.target),
        "key": result.target.key(),
        "cleaner": result.cleaner_id,
        "category": category_str(result.category),
        "size_bytes": result.size,
        "size_basis": result.size_basis.as_str(),
        "last_modified": result.last_modified.map(|t| t.to_rfc3339()),
        "risk": risk_str(result.risk_level),
        "risk_reason": result.risk_justification,
        "is_global": result.is_global,
    })
}

pub fn items_value(results: &[DiscoveryResult]) -> Value {
    Value::Array(results.iter().map(item_value).collect())
}

fn summary_value(results: &[DiscoveryResult]) -> Value {
    json!({
        "items": results.len(),
        "reclaimable_bytes": results.iter().map(|r| r.size).sum::<u64>(),
    })
}

/// The outcome of a deletion batch.
#[derive(Debug, Default, Clone)]
pub struct DeletionSummary {
    pub files_deleted: usize,
    pub reclaimed_bytes: u64,
    pub succeeded: Vec<String>,
    pub failures: Vec<(String, String)>,
}

impl DeletionSummary {
    pub fn value(&self) -> Value {
        json!({
            "deleted_items": self.succeeded.len(),
            "failed_items": self.failures.len(),
            "files_deleted": self.files_deleted,
            "reclaimed_bytes": self.reclaimed_bytes,
            "failures": self
                .failures
                .iter()
                .map(|(key, error)| json!({ "key": key, "error": error }))
                .collect::<Vec<_>>(),
        })
    }
}

pub struct Report<'a> {
    pub action: Action,
    pub results: &'a [DiscoveryResult],
    pub scanned_paths: &'a [PathBuf],
    pub disk_free_bytes: Option<u64>,
    /// Present for `Action::DryRun` (what would be deleted) and
    /// `Action::Delete` (what happened).
    pub selection: Option<&'a [DiscoveryResult]>,
    /// Items held back because they are High risk.
    pub held_back: &'a [DiscoveryResult],
    pub deletion: Option<&'a DeletionSummary>,
}

impl Report<'_> {
    pub fn to_value(&self) -> Value {
        let mut value = json!({
            "schema_version": SCHEMA_VERSION,
            "tool": "devdiskclean",
            "tool_version": env!("CARGO_PKG_VERSION"),
            "action": self.action.as_str(),
            "scanned_paths": self
                .scanned_paths
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            "disk_free_bytes": self.disk_free_bytes,
            "summary": summary_value(self.results),
            "items": items_value(self.results),
        });

        // Optional sections are always present as `null` so consumers can rely
        // on a stable set of keys.
        let selection = self
            .selection
            .map(|selection| {
                json!({
                    "items": selection.len(),
                    "reclaimable_bytes": selection.iter().map(|r| r.size).sum::<u64>(),
                    "targets": items_value(selection),
                })
            })
            .unwrap_or(Value::Null);

        let held_back = if self.held_back.is_empty() {
            Value::Null
        } else {
            json!({
                "reason": "high_risk",
                "items": items_value(self.held_back),
            })
        };

        let deletion = self
            .deletion
            .map(DeletionSummary::value)
            .unwrap_or(Value::Null);

        let map = value.as_object_mut().expect("object");
        map.insert("selection".to_string(), selection);
        map.insert("held_back".to_string(), held_back);
        map.insert("deletion".to_string(), deletion);

        value
    }

    pub fn to_string_pretty(&self) -> String {
        serde_json::to_string_pretty(&self.to_value()).unwrap_or_else(|_| "{}".to_string())
    }
}

/// Keeps `SizeBasis` part of the public vocabulary even though the item encoder
/// goes through `as_str`.
pub fn size_basis_str(basis: SizeBasis) -> &'static str {
    basis.as_str()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::SizeBasis;
    use chrono::{TimeZone, Utc};

    fn sample(risk: RiskLevel) -> DiscoveryResult {
        DiscoveryResult {
            target: Target::path("/tmp/project/node_modules"),
            size: 1234,
            size_basis: SizeBasis::Logical,
            last_modified: Some(Utc.with_ymd_and_hms(2024, 5, 1, 12, 0, 0).unwrap()),
            category: Category::BuildArtifact,
            risk_level: risk,
            risk_justification: "reason".to_string(),
            cleaner_id: "node".to_string(),
            repo_root_index: None,
            project_root_index: None,
            is_global: false,
        }
    }

    #[test]
    fn item_has_a_stable_schema() {
        let value = item_value(&sample(RiskLevel::Medium));

        assert_eq!(value["target"]["kind"], "path");
        assert_eq!(value["target"]["path"], "/tmp/project/node_modules");
        assert_eq!(value["cleaner"], "node");
        assert_eq!(value["category"], "build_artifact");
        assert_eq!(value["size_bytes"], 1234);
        assert_eq!(value["size_basis"], "logical");
        assert_eq!(value["risk"], "medium");
        assert_eq!(value["risk_reason"], "reason");
        assert_eq!(value["is_global"], false);
        assert_eq!(value["last_modified"], "2024-05-01T12:00:00+00:00");
    }

    #[test]
    fn report_carries_summary_and_selection() {
        let results = vec![sample(RiskLevel::Low), sample(RiskLevel::High)];
        let selection = [sample(RiskLevel::Low)];
        let held_back = [sample(RiskLevel::High)];

        let report = Report {
            action: Action::DryRun,
            results: &results,
            scanned_paths: &[PathBuf::from("/tmp")],
            disk_free_bytes: Some(42),
            selection: Some(&selection),
            held_back: &held_back,
            deletion: None,
        };
        let value = report.to_value();

        assert_eq!(value["schema_version"], SCHEMA_VERSION);
        assert_eq!(value["action"], "dry_run");
        assert_eq!(value["summary"]["items"], 2);
        assert_eq!(value["summary"]["reclaimable_bytes"], 2468);
        assert_eq!(value["selection"]["items"], 1);
        assert_eq!(value["selection"]["targets"][0]["risk"], "low");
        assert_eq!(value["held_back"]["reason"], "high_risk");
        assert_eq!(value["held_back"]["items"].as_array().unwrap().len(), 1);
        assert_eq!(value["disk_free_bytes"], 42);
        assert_eq!(value["scanned_paths"][0], "/tmp");
    }

    #[test]
    fn deletion_summary_is_serialized() {
        let summary = DeletionSummary {
            files_deleted: 3,
            reclaimed_bytes: 99,
            succeeded: vec!["/tmp/a".to_string()],
            failures: vec![("/tmp/b".to_string(), "denied".to_string())],
        };
        let value = summary.value();

        assert_eq!(value["deleted_items"], 1);
        assert_eq!(value["failed_items"], 1);
        assert_eq!(value["files_deleted"], 3);
        assert_eq!(value["reclaimed_bytes"], 99);
        assert_eq!(value["failures"][0]["key"], "/tmp/b");
        assert_eq!(value["failures"][0]["error"], "denied");
    }

    #[test]
    fn docker_targets_are_not_paths() {
        let mut result = sample(RiskLevel::Low);
        result.target = Target::DockerBuildCache;
        let value = item_value(&result);
        assert_eq!(value["target"]["kind"], "docker_build_cache");
        assert!(value["target"].get("path").is_none());
    }

    #[test]
    fn report_is_valid_json() {
        let results = vec![sample(RiskLevel::Low)];
        let report = Report {
            action: Action::Scan,
            results: &results,
            scanned_paths: &[],
            disk_free_bytes: None,
            selection: None,
            held_back: &[],
            deletion: None,
        };
        let parsed: Value = serde_json::from_str(&report.to_string_pretty()).unwrap();
        assert_eq!(parsed["action"], "scan");

        // Every optional section is present as null, so the key set is stable.
        for key in ["selection", "held_back", "deletion", "disk_free_bytes"] {
            assert!(
                parsed.get(key).is_some(),
                "schema key '{key}' must always be present"
            );
            assert!(parsed[key].is_null(), "'{key}' should be null here");
        }
    }
}
