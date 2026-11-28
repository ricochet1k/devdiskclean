use std::path::{Path, PathBuf};

use home::home_dir;
use rayon::prelude::*;

use crate::cleaners::Cleaner;
use crate::models::{Category, DiscoveryResult, RiskLevel, Target};

/// Global caches that live outside any project. Declared as data so new targets
/// are a one-line addition (TRACKING.md Tier 1).
pub struct CachesCleaner;

#[derive(Clone, Copy)]
enum Base {
    /// `$HOME`
    Home,
    /// `$XDG_CACHE_HOME`, falling back to `$HOME/.cache`.
    Cache,
}

struct CacheTarget {
    base: Base,
    /// Relative path. Never absolute, never empty.
    path: &'static str,
    category: Category,
    risk: RiskLevel,
    why: &'static str,
}

use Base::{Cache, Home};
use Category::{PackageCache, SimulatorImage, Temporary};
use RiskLevel::{Low, Medium};

const ID: &str = "caches";

const TARGETS: &[CacheTarget] = &[
    // -- JavaScript ---------------------------------------------------------
    CacheTarget {
        base: Home,
        path: ".npm/_cacache",
        category: PackageCache,
        risk: Low,
        why: "npm re-downloads packages on the next install.",
    },
    CacheTarget {
        base: Home,
        path: "Library/Caches/Yarn",
        category: PackageCache,
        risk: Low,
        why: "Yarn re-downloads packages on the next install.",
    },
    CacheTarget {
        base: Cache,
        path: "yarn",
        category: PackageCache,
        risk: Low,
        why: "Yarn re-downloads packages on the next install.",
    },
    CacheTarget {
        base: Home,
        path: "Library/pnpm/store",
        category: PackageCache,
        risk: Low,
        why: "pnpm re-downloads packages on the next install.",
    },
    CacheTarget {
        base: Home,
        path: ".local/share/pnpm/store",
        category: PackageCache,
        risk: Low,
        why: "pnpm re-downloads packages on the next install.",
    },
    CacheTarget {
        base: Home,
        path: ".bun/install/cache",
        category: PackageCache,
        risk: Low,
        why: "Bun re-downloads packages on the next install.",
    },
    // -- Go -----------------------------------------------------------------
    CacheTarget {
        base: Home,
        path: "Library/Caches/go-build",
        category: PackageCache,
        risk: Low,
        why: "Go rebuilds its package cache; 'go clean -cache' does the same.",
    },
    CacheTarget {
        base: Cache,
        path: "go-build",
        category: PackageCache,
        risk: Low,
        why: "Go rebuilds its package cache; 'go clean -cache' does the same.",
    },
    CacheTarget {
        base: Home,
        path: "go/pkg/mod",
        category: PackageCache,
        risk: Medium,
        why: "Go re-downloads modules; offline builds fail until then.",
    },
    // -- JVM ----------------------------------------------------------------
    CacheTarget {
        base: Home,
        path: ".gradle/wrapper/dists",
        category: PackageCache,
        risk: Medium,
        why: "Gradle re-downloads its distributions; offline builds fail until then.",
    },
    CacheTarget {
        base: Home,
        path: ".gradle/daemon",
        category: Temporary,
        risk: Low,
        why: "Daemon logs and registry state; recreated on the next build.",
    },
    CacheTarget {
        base: Home,
        path: ".m2/repository",
        category: PackageCache,
        risk: Medium,
        why: "Maven re-downloads artifacts; offline builds fail until then.",
    },
    CacheTarget {
        base: Home,
        path: ".konan",
        category: PackageCache,
        risk: Medium,
        why: "Kotlin/Native re-downloads toolchains and dependencies.",
    },
    // -- Python -------------------------------------------------------------
    CacheTarget {
        base: Home,
        path: "Library/Caches/uv",
        category: PackageCache,
        risk: Low,
        why: "uv re-downloads wheels on the next sync.",
    },
    CacheTarget {
        base: Cache,
        path: "uv",
        category: PackageCache,
        risk: Low,
        why: "uv re-downloads wheels on the next sync.",
    },
    CacheTarget {
        base: Home,
        path: "Library/Caches/pip",
        category: PackageCache,
        risk: Low,
        why: "pip re-downloads wheels on the next install.",
    },
    CacheTarget {
        base: Cache,
        path: "pip",
        category: PackageCache,
        risk: Low,
        why: "pip re-downloads wheels on the next install.",
    },
    CacheTarget {
        base: Home,
        path: ".conda/pkgs",
        category: PackageCache,
        risk: Medium,
        why: "Conda hardlinks packages into envs; existing envs can break.",
    },
    CacheTarget {
        base: Home,
        path: "miniconda3/pkgs",
        category: PackageCache,
        risk: Medium,
        why: "Conda hardlinks packages into envs; existing envs can break.",
    },
    // -- Test browsers ------------------------------------------------------
    CacheTarget {
        base: Home,
        path: "Library/Caches/ms-playwright",
        category: PackageCache,
        risk: Low,
        why: "'npx playwright install' re-downloads the browsers.",
    },
    CacheTarget {
        base: Cache,
        path: "ms-playwright",
        category: PackageCache,
        risk: Low,
        why: "'npx playwright install' re-downloads the browsers.",
    },
    CacheTarget {
        base: Home,
        path: "Library/Caches/Cypress",
        category: PackageCache,
        risk: Low,
        why: "Cypress re-downloads its binary on install.",
    },
    CacheTarget {
        base: Home,
        path: "Library/Caches/puppeteer",
        category: PackageCache,
        risk: Low,
        why: "Puppeteer re-downloads Chromium on install.",
    },
    CacheTarget {
        base: Cache,
        path: "puppeteer",
        category: PackageCache,
        risk: Low,
        why: "Puppeteer re-downloads Chromium on install.",
    },
    // -- C / C++ ------------------------------------------------------------
    CacheTarget {
        base: Home,
        path: ".ccache",
        category: PackageCache,
        risk: Low,
        why: "ccache rebuilds; 'ccache -C' does the same.",
    },
    CacheTarget {
        base: Home,
        path: "Library/Caches/Mozilla.sccache",
        category: PackageCache,
        risk: Low,
        why: "sccache rebuilds on the next compile.",
    },
    CacheTarget {
        base: Cache,
        path: "sccache",
        category: PackageCache,
        risk: Low,
        why: "sccache rebuilds on the next compile.",
    },
    CacheTarget {
        base: Cache,
        path: "clangd/index",
        category: Temporary,
        risk: Low,
        why: "clangd rebuilds its index on demand.",
    },
    // -- Xcode extras -------------------------------------------------------
    CacheTarget {
        base: Home,
        path: "Library/Caches/com.apple.dt.Xcode",
        category: PackageCache,
        risk: Low,
        why: "Xcode recreates its caches as needed.",
    },
    CacheTarget {
        base: Home,
        path: "Library/Developer/Xcode/UserData/Previews",
        category: PackageCache,
        risk: Low,
        why: "SwiftUI previews are regenerated on demand.",
    },
    CacheTarget {
        base: Home,
        path: "Library/Developer/Xcode/DocumentationCache",
        category: PackageCache,
        risk: Low,
        why: "Xcode re-downloads documentation when opened.",
    },
    CacheTarget {
        base: Home,
        path: "Library/Developer/CoreSimulator/Caches",
        category: Temporary,
        risk: Low,
        why: "Simulator caches rebuild on the next boot.",
    },
    // -- Android SDK --------------------------------------------------------
    CacheTarget {
        base: Home,
        path: "Library/Android/sdk/system-images",
        category: SimulatorImage,
        risk: Medium,
        why: "Emulator system images are re-downloaded from the SDK manager.",
    },
    CacheTarget {
        base: Home,
        path: ".android/cache",
        category: Temporary,
        risk: Low,
        why: "Emulator cache; rebuilt on demand.",
    },
    // -- Rust toolchains ----------------------------------------------------
    CacheTarget {
        base: Home,
        path: ".rustup/downloads",
        category: Temporary,
        risk: Low,
        why: "Partially downloaded toolchains; rustup re-fetches them.",
    },
    CacheTarget {
        base: Home,
        path: ".rustup/tmp",
        category: Temporary,
        risk: Low,
        why: "rustup temporary files.",
    },
    // -- ML -----------------------------------------------------------------
    CacheTarget {
        base: Cache,
        path: "huggingface",
        category: PackageCache,
        risk: Medium,
        why: "Model weights are re-downloaded; large, so re-fetching costs time.",
    },
    CacheTarget {
        base: Home,
        path: "Library/Caches/torch",
        category: PackageCache,
        risk: Low,
        why: "Torch extension build cache; rebuilt on demand.",
    },
    // -- Other language tool caches ---------------------------------------
    CacheTarget {
        base: Home,
        path: ".gem",
        category: PackageCache,
        risk: Medium,
        why: "User-installed gems are re-fetched by 'gem install'.",
    },
    CacheTarget {
        base: Home,
        path: ".bundle/cache",
        category: PackageCache,
        risk: Low,
        why: "Bundler re-downloads gems on the next 'bundle install'.",
    },
    CacheTarget {
        base: Home,
        path: ".composer/cache",
        category: PackageCache,
        risk: Low,
        why: "Composer re-downloads packages on the next install.",
    },
    CacheTarget {
        base: Home,
        path: ".hex",
        category: PackageCache,
        risk: Low,
        why: "Hex re-fetches packages on 'mix deps.get'.",
    },
    CacheTarget {
        base: Home,
        path: ".stack",
        category: PackageCache,
        risk: Medium,
        why: "Stack re-downloads snapshots and GHC toolchains; offline builds break.",
    },
    CacheTarget {
        base: Home,
        path: ".cabal/packages",
        category: PackageCache,
        risk: Low,
        why: "Cabal re-downloads packages on the next build.",
    },
    CacheTarget {
        base: Cache,
        path: "bazel",
        category: PackageCache,
        risk: Medium,
        why: "Bazel rebuilds from scratch; the first build afterwards is slow.",
    },
];

fn cache_root(home: &Path) -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".cache"))
}

fn resolve(base: Base, relative: &str, home: &Path, cache_root: &Path) -> PathBuf {
    let root = match base {
        Base::Home => home,
        Base::Cache => cache_root,
    };
    root.join(relative)
}

/// Discovery against an explicit home directory, so it can be tested without
/// touching the real `$HOME`.
pub fn discover(home: &Path) -> Vec<DiscoveryResult> {
    discover_with(home, &cache_root(home))
}

/// Like [`discover`], with the `$XDG_CACHE_HOME` root supplied explicitly.
pub fn discover_with(home: &Path, cache_root: &Path) -> Vec<DiscoveryResult> {
    // Measuring these trees is syscall-bound, so walk them concurrently.
    // `par_iter` over a slice preserves order, keeping output deterministic.
    let measured: Vec<DiscoveryResult> = TARGETS
        .par_iter()
        .filter_map(|target| {
            let path = resolve(target.base, target.path, home, cache_root);
            path.is_dir().then_some((target, path))
        })
        .map(|(target, path)| {
            DiscoveryResult::global(&path, target.category, ID, target.risk, target.why)
        })
        .filter(|result| result.size > 0)
        .collect();

    let mut results = Vec::with_capacity(measured.len() + 2);
    let mut seen = std::collections::HashSet::new();
    for result in measured {
        if seen.insert(result.target.clone()) {
            results.push(result);
        }
    }

    for path in env_targets() {
        if !path.is_dir() || seen.contains(&Target::path(&path)) {
            continue;
        }
        let result = DiscoveryResult::global(
            &path,
            PackageCache,
            ID,
            Medium,
            "Cache location from the environment; your tool re-downloads it on demand.",
        );
        if result.size > 0 {
            results.push(result);
        }
    }

    results
}

/// Cache locations overridden by environment variables, which take precedence
/// over the platform defaults.
fn env_targets() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for var in ["GOCACHE", "GOMODCACHE"] {
        if let Some(value) = std::env::var_os(var) {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                paths.push(path);
            }
        }
    }
    paths
}

impl Cleaner for CachesCleaner {
    fn id(&self) -> &str {
        ID
    }
    fn name(&self) -> &str {
        "Global Caches"
    }
    fn description(&self) -> &str {
        "Package-manager and build caches outside any project (npm, Go, Gradle, Maven, pip, ...)."
    }

    fn triggers(&self) -> &[&str] {
        &[]
    }

    fn on_trigger(&self, _parent: &Path, _trigger: &str) -> Vec<DiscoveryResult> {
        Vec::new()
    }

    fn global_discovery(&self) -> Vec<DiscoveryResult> {
        match home_dir() {
            Some(home) => discover(&home),
            None => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_entries_are_relative_and_explained() {
        for target in TARGETS {
            assert!(!target.path.is_empty(), "empty path in cache table");
            assert!(
                !target.path.starts_with('/'),
                "cache table path must be relative: {}",
                target.path
            );
            assert!(!target.why.is_empty(), "missing rationale: {}", target.path);
        }
    }

    #[test]
    fn table_has_no_duplicates() {
        let mut seen = std::collections::HashSet::new();
        for target in TARGETS {
            let base = match target.base {
                Base::Home => "home",
                Base::Cache => "cache",
            };
            assert!(
                seen.insert((base, target.path)),
                "duplicate cache target: {}:{}",
                base,
                target.path
            );
        }
    }

    /// A blanket `~/Library/Caches` or `$HOME` entry would be catastrophic.
    #[test]
    fn never_targets_a_whole_home_or_cache_root() {
        let home = Path::new("/home/dev");
        for target in TARGETS {
            assert!(
                !target
                    .path
                    .split('/')
                    .any(|c| c.is_empty() || c == "." || c == ".."),
                "path must be a plain relative path: {}",
                target.path
            );

            let resolved = resolve(target.base, target.path, home, home);
            assert_ne!(resolved, home, "targets $HOME: {}", target.path);
            assert!(
                resolved.ends_with(target.path),
                "{} did not resolve below its base",
                target.path
            );
        }
    }

    #[test]
    fn resolves_against_the_right_root() {
        let home = Path::new("/home/dev");
        assert_eq!(
            resolve(Base::Home, ".npm/_cacache", home, home),
            PathBuf::from("/home/dev/.npm/_cacache")
        );
    }
}

#[cfg(test)]
mod discovery_tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn discovers_home_and_cache_root_targets() {
        let dir = tempdir().unwrap();
        let home = dir.path().join("home");
        let cache = dir.path().join("xdg-cache");

        fs::create_dir_all(home.join(".npm/_cacache/content")).unwrap();
        fs::write(home.join(".npm/_cacache/content/blob"), vec![0u8; 64]).unwrap();
        fs::create_dir_all(cache.join("pip/wheels")).unwrap();
        fs::write(cache.join("pip/wheels/w.whl"), vec![0u8; 64]).unwrap();

        let results = discover_with(&home, &cache);
        let keys: Vec<String> = results.iter().map(|r| r.target.key()).collect();

        assert!(keys.iter().any(|k| k.ends_with(".npm/_cacache")));
        assert!(keys.iter().any(|k| k.ends_with("xdg-cache/pip")));
        assert!(results.iter().all(|r| r.is_global));
        assert!(results.iter().all(|r| r.cleaner_id == ID));
    }

    #[test]
    fn empty_home_discovers_nothing() {
        let dir = tempdir().unwrap();
        let home = dir.path().join("empty-home");
        fs::create_dir_all(&home).unwrap();
        assert!(discover_with(&home, &home.join(".cache")).is_empty());
    }

    /// A cache directory that exists but is empty must not be reported.
    #[test]
    fn empty_cache_directories_are_skipped() {
        let dir = tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(home.join(".npm/_cacache")).unwrap();
        assert!(discover_with(&home, &home.join(".cache")).is_empty());
    }
}
