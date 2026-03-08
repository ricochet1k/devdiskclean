use std::path::Path;
use crate::models::{Category, DiscoveryResult, RiskLevel};
use crate::cleaners::Cleaner;
use duct::cmd;
use anyhow::Result;
use ratatui::text::{Line, Span};
use ratatui::style::{Style, Color, Modifier};
use std::sync::mpsc::Sender;
use crate::utils::DeletionMsg;

pub struct DockerCleaner;

impl Cleaner for DockerCleaner {
    fn id(&self) -> &str { "docker" }
    fn name(&self) -> &str { "Docker Cleaner" }
    fn description(&self) -> &str { "Identifies dangling images and unused build cache." }

    fn triggers(&self) -> &[&str] {
        &[]
    }

    fn on_trigger(&self, _parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        Vec::new()
    }

    fn global_discovery(&self) -> Vec<DiscoveryResult> {
        let mut results = Vec::new();
        let images_out = cmd!("docker", "images", "-f", "dangling=true", "--format", "{{.ID}}|{{.Size}}")
            .stderr_null()
            .read();

        if let Ok(stdout) = images_out {
            for line in stdout.lines() {
                let parts: Vec<&str> = line.split('|').collect();
                if parts.len() == 2 {
                    let id = parts[0];
                    let size = parse_docker_size(parts[1]);
                    results.push(DiscoveryResult {
                        id: format!("docker://image/{}", id),
                        size,
                        last_accessed: None,
                        category: Category::BuildArtifact,
                        risk_level: RiskLevel::Low,
                        risk_justification: "Dangling image; not tagged or used by any container.".to_string(),
                        cleaner_id: self.id().to_string(),
                        repo_root_index: None,
                        project_root_index: None,
                    });
                }
            }
        }

        let df_out = cmd!("docker", "system", "df", "--format", "{{.Type}}|{{.Reclaimable}}")
            .stderr_null()
            .read();

        if let Ok(stdout) = df_out {
            for line in stdout.lines() {
                let parts: Vec<&str> = line.split('|').collect();
                if parts.len() == 2 && parts[0] == "Build Cache" {
                    let size = parse_docker_size(parts[1]);
                    if size > 0 {
                        results.push(DiscoveryResult {
                            id: "docker://build-cache".to_string(),
                            size,
                            last_accessed: None,
                            category: Category::BuildArtifact,
                            risk_level: RiskLevel::Low,
                            risk_justification: "Unused build cache; will be rebuilt on next build if needed.".to_string(),
                            cleaner_id: self.id().to_string(),
                            repo_root_index: None,
                            project_root_index: None,
                        });
                    }
                }
            }
        }
        results
    }

    fn format_location<'a>(&self, result: &'a DiscoveryResult) -> Line<'a> {
        if result.id.contains("image/") {
            let id = result.id.replace("docker://image/", "");
            Line::from(vec![
                Span::styled("docker://", Style::default().fg(Color::DarkGray)),
                Span::styled("image/", Style::default().fg(Color::DarkGray)),
                Span::styled(id, Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
            ])
        } else {
            Line::from(vec![
                Span::styled("docker://", Style::default().fg(Color::DarkGray)),
                Span::styled("build-cache", Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
            ])
        }
    }

    fn delete(&self, id: &str, tx: &Sender<DeletionMsg>) -> Result<()> {
        if id.contains("image/") {
            let image_id = id.replace("docker://image/", "");
            let _ = cmd!("docker", "rmi", "-f", image_id).stderr_null().run();
            // We don't have individual file counts for docker, so we just send one progress msg.
            let _ = tx.send(DeletionMsg::Progress { files: 1, bytes: 0 }); 
        } else if id.contains("build-cache") {
            let _ = cmd!("docker", "builder", "prune", "-f").stderr_null().run();
            let _ = tx.send(DeletionMsg::Progress { files: 1, bytes: 0 });
        }
        Ok(())
    }
}

fn parse_docker_size(s: &str) -> u64 {
    let s = s.to_uppercase();
    let num_part: String = s.chars().filter(|c| c.is_digit(10) || *c == '.').collect();
    let num: f64 = num_part.parse().unwrap_or(0.0);
    if s.contains("GB") { (num * 1_000_000_000.0) as u64 }
    else if s.contains("MB") { (num * 1_000_000.0) as u64 }
    else if s.contains("KB") { (num * 1_000.0) as u64 }
    else { num as u64 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_docker_discovery() {
        let cleaner = DockerCleaner;
        let _ = cleaner.global_discovery();
    }

    #[test]
    fn test_parse_docker_size() {
        assert_eq!(parse_docker_size("1.2GB"), 1_200_000_000);
        assert_eq!(parse_docker_size("450MB"), 450_000_000);
        assert_eq!(parse_docker_size("10KB"), 10_000);
    }
}
