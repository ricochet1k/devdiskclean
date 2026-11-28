use std::path::Path;
use std::sync::mpsc::Sender;

use anyhow::{Result, bail};
use duct::cmd;
use home::home_dir;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use crate::cleaners::Cleaner;
use crate::models::{Category, DiscoveryResult, RiskLevel, SizeBasis, Target};
use crate::utils::DeletionMsg;

pub struct DockerCleaner;

impl Cleaner for DockerCleaner {
    fn id(&self) -> &str {
        "docker"
    }
    fn name(&self) -> &str {
        "Docker Cleaner"
    }
    fn description(&self) -> &str {
        "Identifies dangling images and unused build cache."
    }

    fn triggers(&self) -> &[&str] {
        &[]
    }

    fn on_trigger(&self, _parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        Vec::new()
    }

    fn global_discovery(&self) -> Vec<DiscoveryResult> {
        let mut results = Vec::new();

        // The disk image is usually the single largest reclaimable item on a dev
        // machine, and it is sparse -- report allocated bytes, not the logical
        // length (TRACKING.md B16).
        if let Some(home) = home_dir() {
            let disk_image =
                home.join("Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw");
            if disk_image.is_file() {
                let result = DiscoveryResult::global_allocated(
                    &disk_image,
                    Category::BuildArtifact,
                    self.id(),
                    RiskLevel::High,
                    "The disk image holds every local image, container and volume. Quit Docker before deleting; it recreates an empty image on next start.",
                );
                if result.size > 0 {
                    results.push(result);
                }
            }
        }

        let images = cmd!(
            "docker",
            "images",
            "-f",
            "dangling=true",
            "--format",
            "{{.ID}}|{{.Size}}"
        )
        .stderr_null()
        .read();

        if let Ok(stdout) = images {
            for line in stdout.lines() {
                let Some((id, size)) = line.split_once('|') else {
                    continue;
                };
                results.push(DiscoveryResult {
                    target: Target::DockerImage(id.trim().to_string()),
                    size: parse_docker_size(size),
                    size_basis: SizeBasis::Logical,
                    last_modified: None,
                    category: Category::BuildArtifact,
                    risk_level: RiskLevel::Low,
                    risk_justification:
                        "Dangling image; not tagged or referenced by any container.".to_string(),
                    cleaner_id: self.id().to_string(),
                    repo_root_index: None,
                    project_root_index: None,
                    is_global: true,
                });
            }
        }

        let df = cmd!(
            "docker",
            "system",
            "df",
            "--format",
            "{{.Type}}|{{.Reclaimable}}"
        )
        .stderr_null()
        .read();

        if let Ok(stdout) = df {
            for line in stdout.lines() {
                let Some((kind, reclaimable)) = line.split_once('|') else {
                    continue;
                };
                if kind.trim() != "Build Cache" {
                    continue;
                }
                let size = parse_docker_size(reclaimable);
                if size == 0 {
                    continue;
                }
                results.push(DiscoveryResult {
                    target: Target::DockerBuildCache,
                    size,
                    size_basis: SizeBasis::Logical,
                    last_modified: None,
                    category: Category::BuildArtifact,
                    risk_level: RiskLevel::Low,
                    risk_justification: "Unused build cache; rebuilt on the next build if needed."
                        .to_string(),
                    cleaner_id: self.id().to_string(),
                    repo_root_index: None,
                    project_root_index: None,
                    is_global: true,
                });
            }
        }

        results
    }

    fn format_location(&self, result: &DiscoveryResult) -> Line<'static> {
        match &result.target {
            Target::DockerImage(id) => Line::from(vec![
                Span::styled("docker://image/", Style::default().fg(Color::DarkGray)),
                Span::styled(
                    id.clone(),
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
            ]),
            Target::DockerBuildCache => Line::from(vec![
                Span::styled("docker://", Style::default().fg(Color::DarkGray)),
                Span::styled(
                    "build-cache",
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ),
            ]),
            other => Line::from(other.to_string()),
        }
    }

    /// Docker deletions must report failure: the previous implementation always
    /// returned Ok and reported zero bytes even when `docker rmi` failed
    /// (TRACKING.md C5).
    fn delete(&self, target: &Target, tx: &Sender<DeletionMsg>) -> Result<()> {
        match target {
            Target::DockerImage(id) => {
                cmd!("docker", "rmi", "-f", id)
                    .stderr_null()
                    .run()
                    .map_err(|e| anyhow::anyhow!("docker rmi {id} failed: {e}"))?;
            }
            Target::DockerBuildCache => {
                cmd!("docker", "builder", "prune", "-f")
                    .stderr_null()
                    .run()
                    .map_err(|e| anyhow::anyhow!("docker builder prune failed: {e}"))?;
            }
            other => bail!("docker cleaner cannot delete {other}"),
        }

        // Docker has no per-file accounting; byte totals come from discovery.
        let _ = tx.send(DeletionMsg::Progress { files: 1, bytes: 0 });
        Ok(())
    }
}

fn parse_docker_size(s: &str) -> u64 {
    let s = s.to_uppercase();
    // Take the numeric part before any unit or annotation ("1.2GB (72%)").
    let num_part: String = s
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let num: f64 = num_part.parse().unwrap_or(0.0);

    if s.contains("GB") {
        (num * 1_000_000_000.0) as u64
    } else if s.contains("MB") {
        (num * 1_000_000.0) as u64
    } else if s.contains("KB") {
        (num * 1_000.0) as u64
    } else {
        num as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_docker_size() {
        assert_eq!(parse_docker_size("1.2GB"), 1_200_000_000);
        assert_eq!(parse_docker_size("450MB"), 450_000_000);
        assert_eq!(parse_docker_size("10KB"), 10_000);
        assert_eq!(parse_docker_size("0B"), 0);
        // `docker system df` annotates reclaimable with a percentage.
        assert_eq!(parse_docker_size("1.2GB (72%)"), 1_200_000_000);
    }

    #[test]
    fn test_docker_discovery_does_not_crash() {
        let _ = DockerCleaner.global_discovery();
    }
}
