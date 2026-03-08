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

- **11+ Specialized Cleaners:**
  - **Docker:** Dangling images and unused build cache.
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
devdiskclean --path .
```

**Include small files (< 1MB) in the scan:**
```bash
devdiskclean --path . --all
```

**Filter for "Stale" items (not accessed in X days):**
```bash
devdiskclean --path . --days 30
```

**Non-interactive mode (Dangerous! Deletes all discovered clutter):**
```bash
devdiskclean --path . --delete
```

## 🏗 Requirements
- **Rust** (Stable)
- **Docker CLI** (Optional, for Docker cleaner)
- **Git** (For safety checks)

## 🗺 Roadmap
- [x] Trigger-based discovery engine
- [x] Dual-anchor path highlighting
- [x] 11+ specialized developer cleaners
- [x] Recursive pruning for maximum speed
- [ ] Custom user-defined prune lists
- [ ] Export results to JSON/CSV
- [ ] Background scanning daemon
