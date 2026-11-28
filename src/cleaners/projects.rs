//! Project-local artifacts for the "everything else" ecosystems.
//!
//! Every rule is data: anchor file(s) or extension(s) that prove the project
//! type, the directories that are safe to rebuild, and a restore hint. Adding a
//! stack is a table entry, not a new module.

use std::path::{Path, PathBuf};

use crate::cleaners::{Cleaner, PruneRule};
use crate::models::{Category, DiscoveryResult};

pub struct ProjectRule {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    /// Exact file names that identify the project.
    pub triggers: &'static [&'static str],
    /// File extensions that identify the project.
    pub trigger_exts: &'static [&'static str],
    /// How many levels above the trigger file the project root sits.
    pub depth: usize,
    /// Artifact directories relative to the project root; a trailing `*` is a
    /// prefix glob.
    pub targets: &'static [&'static str],
    pub category: Category,
    pub hint: &'static str,
    /// Anchor paths (relative to the project root) that confirm a top-level
    /// target may be pruned. Empty means "do not prune".
    pub prune_anchors: &'static [&'static str],
    pub prune_anchor_exts: &'static [&'static str],
}

use Category::{BuildArtifact, PackageCache};

const RULES: &[ProjectRule] = &[
    ProjectRule {
        id: "web",
        label: "Web tooling",
        description: "Removes JS/TS framework build output (.next, .nuxt, dist, coverage, ...).",
        triggers: &["package.json"],
        trigger_exts: &[],
        depth: 0,
        targets: &[
            ".next",
            ".nuxt",
            ".svelte-kit",
            ".angular",
            ".expo",
            ".astro",
            ".turbo",
            ".parcel-cache",
            ".vite",
            "dist",
            "out",
            "coverage",
            ".nyc_output",
            "storybook-static",
        ],
        category: BuildArtifact,
        hint: "Your package manager and build script regenerate it.",
        prune_anchors: &["package.json"],
        prune_anchor_exts: &[],
    },
    ProjectRule {
        id: "cmake",
        label: "C/C++ builds",
        description: "Removes CMake/Make/Meson build trees.",
        triggers: &["CMakeLists.txt", "Makefile", "meson.build"],
        trigger_exts: &[],
        depth: 0,
        targets: &["build", "cmake-build-*", "CMakeFiles", "_build", "out"],
        category: BuildArtifact,
        hint: "Re-run cmake/make/meson to rebuild.",
        prune_anchors: &["CMakeLists.txt", "Makefile", "meson.build"],
        prune_anchor_exts: &[],
    },
    ProjectRule {
        id: "dotnet",
        label: ".NET builds",
        description: "Removes .NET bin/ and obj/ output.",
        triggers: &["global.json", "Directory.Build.props"],
        trigger_exts: &["csproj", "fsproj", "vbproj", "sln"],
        depth: 0,
        targets: &["bin", "obj"],
        category: BuildArtifact,
        hint: "'dotnet build' regenerates it.",
        prune_anchors: &[],
        prune_anchor_exts: &["csproj", "fsproj", "vbproj", "sln"],
    },
    ProjectRule {
        id: "swiftpm",
        label: "Swift Package builds",
        description: "Removes SwiftPM .build directories.",
        triggers: &["Package.swift"],
        trigger_exts: &[],
        depth: 0,
        targets: &[".build"],
        category: BuildArtifact,
        hint: "'swift build' regenerates it.",
        prune_anchors: &["Package.swift"],
        prune_anchor_exts: &[],
    },
    ProjectRule {
        id: "terraform",
        label: "Terraform",
        description: "Removes downloaded provider/module caches.",
        triggers: &[],
        trigger_exts: &["tf"],
        depth: 0,
        targets: &[".terraform"],
        category: PackageCache,
        hint: "'terraform init' re-downloads providers and modules.",
        prune_anchors: &[],
        prune_anchor_exts: &["tf"],
    },
    ProjectRule {
        id: "ruby",
        label: "Ruby bundles",
        description: "Removes vendored gems and bundler state.",
        triggers: &["Gemfile"],
        trigger_exts: &[],
        depth: 0,
        targets: &["vendor/bundle", ".bundle"],
        category: PackageCache,
        hint: "'bundle install' regenerates it.",
        prune_anchors: &[],
        prune_anchor_exts: &[],
    },
    ProjectRule {
        id: "php",
        label: "PHP dependencies",
        description: "Removes Composer vendor directories.",
        triggers: &["composer.json"],
        trigger_exts: &[],
        depth: 0,
        targets: &["vendor"],
        category: PackageCache,
        hint: "'composer install' regenerates it.",
        prune_anchors: &["composer.json"],
        prune_anchor_exts: &[],
    },
    ProjectRule {
        id: "elixir",
        label: "Elixir builds",
        description: "Removes Mix build output and fetched dependencies.",
        triggers: &["mix.exs"],
        trigger_exts: &[],
        depth: 0,
        targets: &["_build", "deps"],
        category: PackageCache,
        hint: "'mix deps.get && mix compile' regenerates it.",
        prune_anchors: &["mix.exs"],
        prune_anchor_exts: &[],
    },
    ProjectRule {
        id: "haskell",
        label: "Haskell builds",
        description: "Removes cabal/stack build directories.",
        triggers: &["stack.yaml", "cabal.project"],
        trigger_exts: &["cabal"],
        depth: 0,
        targets: &["dist-newstyle", ".stack-work"],
        category: BuildArtifact,
        hint: "'cabal build' or 'stack build' regenerates it.",
        prune_anchors: &["stack.yaml", "cabal.project"],
        prune_anchor_exts: &["cabal"],
    },
    ProjectRule {
        id: "unity",
        label: "Unity",
        description: "Removes Unity import caches and logs.",
        // The anchor lives one level down, in ProjectSettings/.
        triggers: &["ProjectVersion.txt"],
        trigger_exts: &[],
        depth: 1,
        targets: &["Library", "Temp", "Obj", "Logs"],
        category: BuildArtifact,
        hint: "Unity reimports all assets on the next open (slow but automatic).",
        prune_anchors: &["ProjectSettings/ProjectVersion.txt"],
        prune_anchor_exts: &[],
    },
    ProjectRule {
        id: "unreal",
        label: "Unreal Engine",
        description: "Removes Unreal intermediate and derived data caches.",
        triggers: &[],
        trigger_exts: &["uproject"],
        depth: 0,
        targets: &["Intermediate", "DerivedDataCache", "Saved", "Binaries"],
        category: BuildArtifact,
        hint: "Rebuild from the editor or RunUAT.",
        prune_anchors: &[],
        prune_anchor_exts: &["uproject"],
    },
    ProjectRule {
        id: "godot",
        label: "Godot",
        description: "Removes the Godot import cache.",
        triggers: &["project.godot"],
        trigger_exts: &[],
        depth: 0,
        targets: &[".godot"],
        category: BuildArtifact,
        hint: "Godot reimports assets on the next open.",
        prune_anchors: &["project.godot"],
        prune_anchor_exts: &[],
    },
    ProjectRule {
        id: "bazel",
        label: "Bazel",
        description: "Removes Bazel convenience symlinks and local output trees.",
        triggers: &["MODULE.bazel", "WORKSPACE", "WORKSPACE.bazel"],
        trigger_exts: &[],
        depth: 0,
        targets: &["bazel-bin", "bazel-out", "bazel-testlogs"],
        category: BuildArtifact,
        // These are symlinks into the shared bazel cache; removing them reclaims
        // the entry, not the payload.
        hint: "Bazel recreates the symlinks; the shared cache is separate.",
        prune_anchors: &[],
        prune_anchor_exts: &[],
    },
];

pub struct ProjectsCleaner(pub &'static ProjectRule);

impl ProjectsCleaner {
    fn project_root<'a>(&self, parent: &'a Path) -> Option<&'a Path> {
        let mut root = parent;
        for _ in 0..self.0.depth {
            root = root.parent()?;
        }
        Some(root)
    }
}

impl Cleaner for ProjectsCleaner {
    fn id(&self) -> &str {
        self.0.id
    }
    fn name(&self) -> &str {
        self.0.label
    }
    fn description(&self) -> &str {
        self.0.description
    }

    fn triggers(&self) -> &[&str] {
        self.0.triggers
    }

    fn trigger_extensions(&self) -> &[&str] {
        self.0.trigger_exts
    }

    fn prunable(&self) -> Vec<PruneRule> {
        if self.0.prune_anchors.is_empty() && self.0.prune_anchor_exts.is_empty() {
            return Vec::new();
        }
        self.0
            .targets
            .iter()
            .filter(|target| !target.contains('/'))
            .map(|target| PruneRule {
                dir: target,
                anchors: self.0.prune_anchors,
                anchor_exts: self.0.prune_anchor_exts,
            })
            .collect()
    }

    fn on_trigger(&self, parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        let Some(root) = self.project_root(parent) else {
            return Vec::new();
        };

        let mut results = Vec::new();
        for target in self.0.targets {
            for path in target_dirs(root, target) {
                results.push(DiscoveryResult::local(
                    &path,
                    root,
                    self.0.category,
                    self.0.id,
                    self.0.hint,
                ));
            }
        }
        results
    }
}

/// Expands one table entry into the directories that exist, supporting a
/// trailing `*` as a prefix glob (`cmake-build-*`).
fn target_dirs(root: &Path, target: &str) -> Vec<PathBuf> {
    if let Some(prefix) = target.strip_suffix('*') {
        let Ok(entries) = std::fs::read_dir(root) else {
            return Vec::new();
        };
        return entries
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .map(|name| name.starts_with(prefix))
                    .unwrap_or(false)
            })
            .collect();
    }

    let path = root.join(target);
    if path.is_dir() {
        vec![path]
    } else {
        Vec::new()
    }
}

pub fn all() -> Vec<std::sync::Arc<dyn Cleaner>> {
    RULES
        .iter()
        .map(|rule| std::sync::Arc::new(ProjectsCleaner(rule)) as std::sync::Arc<dyn Cleaner>)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn cleaner(id: &str) -> ProjectsCleaner {
        ProjectsCleaner(
            RULES
                .iter()
                .find(|rule| rule.id == id)
                .unwrap_or_else(|| panic!("missing rule {id}")),
        )
    }

    #[test]
    fn ids_and_targets_are_sane() {
        let mut seen = std::collections::HashSet::new();
        for rule in RULES {
            assert!(seen.insert(rule.id), "duplicate cleaner id: {}", rule.id);
            assert!(
                !rule.triggers.is_empty() || !rule.trigger_exts.is_empty(),
                "{} has no anchors",
                rule.id
            );
            assert!(!rule.targets.is_empty(), "{} has no targets", rule.id);
            for target in rule.targets {
                assert!(
                    !target.starts_with('/') && !target.contains(".."),
                    "{}: unsafe target {target}",
                    rule.id
                );
            }
        }
    }

    #[test]
    fn web_project_finds_build_output_but_not_sources() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("package.json"), "{}").unwrap();
        fs::create_dir_all(root.join("dist")).unwrap();
        fs::write(root.join("dist/bundle.js"), "x").unwrap();
        fs::create_dir_all(root.join(".next/cache")).unwrap();
        fs::create_dir_all(root.join("src")).unwrap();

        let results = cleaner("web").on_trigger(root, "package.json");
        let paths: Vec<_> = results.iter().map(|r| r.target.key()).collect();

        assert!(paths.iter().any(|p| p.ends_with("/dist")));
        assert!(paths.iter().any(|p| p.ends_with(".next")));
        assert!(!paths.iter().any(|p| p.ends_with("/src")));
    }

    #[test]
    fn dotnet_is_driven_by_extension() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("app.csproj"), "<Project/>").unwrap();
        fs::create_dir_all(root.join("bin/Debug")).unwrap();
        fs::create_dir_all(root.join("obj")).unwrap();
        fs::create_dir_all(root.join("src")).unwrap();

        assert_eq!(
            cleaner("dotnet").trigger_extensions(),
            &["csproj", "fsproj", "vbproj", "sln"]
        );

        let results = cleaner("dotnet").on_trigger(root, "app.csproj");
        let paths: Vec<_> = results.iter().map(|r| r.target.key()).collect();
        assert_eq!(paths.len(), 2);
        assert!(paths.iter().any(|p| p.ends_with("/bin")));
        assert!(paths.iter().any(|p| p.ends_with("/obj")));
    }

    /// Unity anchors live one level below the project root.
    #[test]
    fn unity_resolves_the_project_root_above_project_settings() {
        let dir = tempdir().unwrap();
        let project = dir.path().join("game");
        fs::create_dir_all(project.join("ProjectSettings")).unwrap();
        fs::write(
            project.join("ProjectSettings/ProjectVersion.txt"),
            "m_EditorVersion",
        )
        .unwrap();
        fs::create_dir_all(project.join("Library/PackageCache")).unwrap();
        fs::create_dir_all(project.join("Assets")).unwrap();

        let results =
            cleaner("unity").on_trigger(&project.join("ProjectSettings"), "ProjectVersion.txt");
        let paths: Vec<_> = results.iter().map(|r| r.target.key()).collect();

        assert!(paths.iter().any(|p| p.ends_with("/Library")));
        assert!(!paths.iter().any(|p| p.ends_with("/Assets")));
        assert!(results[0].project_root_index.is_some());
    }

    #[test]
    fn cmake_globs_build_directories() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("CMakeLists.txt"), "").unwrap();
        fs::create_dir_all(root.join("cmake-build-debug")).unwrap();
        fs::create_dir_all(root.join("cmake-build-release")).unwrap();
        fs::create_dir_all(root.join("build")).unwrap();

        let results = cleaner("cmake").on_trigger(root, "CMakeLists.txt");
        assert_eq!(results.len(), 3);
    }

    #[test]
    fn prune_rules_require_an_anchor() {
        let rules = cleaner("web").prunable();
        let rule = rules.iter().find(|r| r.dir == "dist").expect("dist rule");
        assert_eq!(rule.anchors, &["package.json"]);

        // A directory called `dist` without package.json is not confirmed.
        let dir = tempdir().unwrap();
        let plain = dir.path().join("dist");
        fs::create_dir_all(&plain).unwrap();
        assert!(!rule.confirms(dir.path()));
    }
}
