# devdiskclean Design Document

`devdiskclean` is an intelligent, developer-focused disk cleanup tool. Unlike generic cleaners, it understands development environments (compilers, package managers, simulators) and categorizes "clutter" based on the cost of restoration.

## Core Philosophy
1. **Safety First:** Never delete source code or uncommitted changes.
2. **Contextual Intelligence:** Distinguish between a project active yesterday and one untouched for six months.
3. **Actionable Suggestions:** Group items by type (e.g., "iOS Simulators", "Rust Build Artifacts") so users can make informed decisions.
4. **Modularity:** Adding a new "Cleaner" (e.g., for a new language or tool) should be as simple as implementing a trait/interface.

## Architecture

### 1. Discovery Engine
* **Global Scanners:** Look for known system paths (e.g., `~/Library/Developer/Xcode/DerivedData`).
* **Project Scanners:** Recursively walk directories to find "Anchor Files" (e.g., `package.json`, `Cargo.toml`, `go.mod`) and their associated heavy directories (`node_modules`, `target`, `pkg`).
* **Metadata Provider:** Gathers size, last access time, and Git status for identified paths.

### 2. Cleaner Modules (The "Brains")
Each module identifies a specific type of data:
* `NodeCleaner`: Identifies `node_modules`.
* `RustCleaner`: Identifies `target/`.
* `XcodeCleaner`: Identifies `DerivedData`, `iOS DeviceSupport`.
* `DockerCleaner`: Identifies dangling images/volumes.
* `PythonCleaner`: Identifies `venv/`, `__pycache__`.

### 3. Triage & Decision Layer
* Filter items based on "staleness" (e.g., only suggest deleting `node_modules` if not touched in 30 days).
* Aggregate potential savings by category.

### 4. User Interface (TUI)
* An interactive list (using `ratatui` or similar) to toggle items for deletion.
* A "Dry Run" summary by default.

## Implementation Roadmap

### Phase 1: Foundation (Rust)
* Project scaffolding.
* Basic filesystem walking logic.
* Implementation of a generic `Cleaner` trait.
* First two cleaners: `Node` and `Rust`.

### Phase 2: Global Context
* System-level path discovery (macOS/Linux/Windows).
* iOS/Android simulator image detection.

### Phase 3: Intelligence
* Git integration (check for uncommitted changes before suggesting deletion).
* Access time (`atime`) analysis.

### Phase 4: Interactive TUI
* Build a rich terminal interface for selection and execution.
