# 🧹 devdiskclean

**The intelligent, context-aware janitor for your development machine.**

`devdiskclean` isn't just another dumb file scanner. It doesn't just tell you that your disk is full; it understands *why* those gigabytes exist and helps you reclaim them without nuking your source code.

---

### ⚠️ WARNING: USE WITH CAUTION ⚠️
**`devdiskclean` performs permanent deletions.** While it employs multiple safety heuristics (Git status checks, project anchors, recursion pruning), it is a powerful tool that modifies your filesystem. 
**ALWAYS review the selection list before confirming deletion.** Use at your own risk.

---

## 🚀 Why devdiskclean?

Typical disk usage tools (like `du` or `ncdu`) treat all data equally. `devdiskclean` is different. It's built by developers, for developers.

- **Contextual Intelligence:** It doesn't just find a `node_modules` folder; it checks for a `package.json` to ensure it's a safe build artifact, and checks your **Git Status** to warn you if you're cleaning a project with uncommitted changes.
- **Extreme Speed:** Using a high-performance `WalkDir` engine with **Aggressive Pruning**, it probes for project roots but instantly skips recursing into massive subtrees (like the inside of a `node_modules` folder or `~/.npm`).
- **Trigger-Based Discovery:** Instead of running 11 different scanners on every directory, it uses an efficient **O(1) Trigger Map** to dispatch discovery logic only when specific anchor files (like `Cargo.toml` or `Podfile`) are found.
- **Monorepo Friendly:** Sophisticated **Dual-Anchor Path Highlighting** visually emphasizes both your Repository Root and the specific Project Folder, making triage in monorepos a breeze.

## ✨ Features

- **12 core cleaners:**
  - **Docker:** Dangling images, unused build cache, and the (sparse-aware) disk image.
  - **Global Caches:** npm/pnpm/yarn/bun, Go build + module cache, Gradle and Maven,
    uv/pip/conda, Playwright/Cypress/Puppeteer browsers, ccache/sccache, clangd index,
    Ruby/Elixir/Haskell/Composer caches, Xcode extras.
  - **Project artifacts (13 declarative rules):** web build output (`.next`, `.nuxt`,
    `dist`, `coverage`, ...), CMake/Make/Meson, .NET `bin`/`obj`, SwiftPM, Terraform,
    Ruby, PHP, Elixir, Haskell, Unity, Unreal, Godot, Bazel.
  - **Rust:** `target` directories and global `~/.cargo` caches.
  - **Node.js:** `node_modules` folders.
  - **Python:** `venv`, `.venv`, and `__pycache__`.
  - **Xcode:** `DerivedData`, `iOS DeviceSupport`, `Archives`, and `iOS Simulators`.
  - **Android:** `AVDs` (Simulator images) and global `Gradle` caches.
  - **Java/Kotlin:** `build` (Gradle) and `target` (Maven) artifacts.
  - **Flutter/Dart:** `build` and `.dart_tool` data.
  - **Homebrew:** Global download cache.
  - **CocoaPods:** Local `Pods` and global spec repository.
- **Interactive TUI:** A polished `ratatui` interface with PageUp/Down support, category grouping (Big Wins, Stale, High Risk), and real-time disk free space reporting.
- **Safety Defaults:** **Nothing is selected by default.** You are always in control. High-risk items are isolated and require individual opt-in.
- **Smart Filtering:** Automatically ignores system-critical paths and hidden directories to keep the noise down and your machine safe.

## 📦 Installation

Install `devdiskclean` globally using Cargo:

```bash
cargo install --path .
```

*(Once published to crates.io, you can use `cargo install devdiskclean`)*

## 🛠 Usage

**Run a dry-run scan of your current directory:**
```bash
devdiskclean
```

**Include small files (< 1MB) in the scan:**
```bash
devdiskclean --all
```

**Filter for "Stale" items (not accessed in X days):**
```bash
devdiskclean --days 30
```

**Scan a specific directory:**
```bash
devdiskclean --paths /path/to/projects
```

**Scan multiple directories:**
```bash
devdiskclean --paths /work /personal /tmp
```

**Non-interactive dry run (prints what would be deleted, changes nothing):**
```bash
devdiskclean --delete
```

**Non-interactive mode (deletes project-specific clutter in scanned paths):**
```bash
devdiskclean --delete --yes
```

**Non-interactive mode (deletes global system-level clutter):**
```bash
devdiskclean --delete-globals --yes
```

**Combine both for a full system cleanup:**
```bash
devdiskclean --delete --delete-globals --yes
```

High-risk items (Xcode Archives, simulator devices) are **never** deleted
non-interactively unless you pass `--force-risk`.

**Machine-readable output (for scripts and CI):**
```bash
devdiskclean --json
devdiskclean --json --delete --yes
```

`--json` prints a single document to stdout and never starts the TUI:

```json
{
  "schema_version": 1,
  "tool": "devdiskclean",
  "tool_version": "0.1.0",
  "action": "scan | dry_run | delete",
  "scanned_paths": ["/Users/you/code"],
  "disk_free_bytes": 123456789,
  "summary": { "items": 3, "reclaimable_bytes": 4096 },
  "items": [
    {
      "target": { "kind": "path", "path": "/Users/you/code/app/node_modules" },
      "key": "/Users/you/code/app/node_modules",
      "cleaner": "node",
      "category": "build_artifact",
      "size_bytes": 4096,
      "size_basis": "logical",
      "last_modified": "2026-02-01T12:00:00+00:00",
      "risk": "low",
      "risk_reason": "...",
      "is_global": false
    }
  ],
  "selection": null,
  "held_back": null,
  "deletion": null
}
```

`selection`, `held_back` and `deletion` are always present (`null` when not
applicable) so the key set is stable. `size_basis` is `logical` for normal
directories and `allocated` for the sparse Docker disk image, matching what is
actually reclaimed on disk.

## 🔒 Safety model

- Deletion never follows symlinks: a workspace link such as
  `node_modules/@org/ui -> ../../packages/ui` is unlinked, not traversed.
- An artifact is escalated to **High risk** when git tracks files inside it,
  because regenerating the artifact cannot restore committed content.
  Being *gitignored* is the normal, expected case and is not treated as a warning.
- If git status cannot be determined, the item is treated as unverified (Medium),
  never as clean.
- Sizes count hardlinked files once, so pnpm/Bun/Cargo stores are not inflated.

The destructive paths are exercised end-to-end against disposable fixtures in a
container:

```bash
./docker/run.sh
```

## 🧪 Testing

```bash
cargo test                 # 68 unit + 7 integration tests
cargo clippy --all-targets -- -D warnings
./docker/run.sh            # 31 end-to-end safety checks, nothing outside the container
```

The crate is split into a library (`src/lib.rs`) and a thin binary, so the scan
engine (`src/scan.rs`) and the UI state machine (`src/app.rs`) are testable
without a terminal. Global cleaners expose `discover(home)` so their discovery
can be tested against a temporary home directory instead of the real one.

See [TRACKING.md](./TRACKING.md) for the review backlog and the test map.

## 🏗 Requirements
- **Rust** (Stable)
- **Docker CLI** (Optional, for Docker cleaner)
- **Git** (For safety checks)

## 🗺 Roadmap
- [ ] Export results to JSON/CSV
- [ ] Background scanning daemon
