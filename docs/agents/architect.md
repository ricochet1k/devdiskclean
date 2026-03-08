# Architect Agent Guidance

## System Modularization
The core of `devdiskclean` is the `Cleaner` trait. Every new language or tool support must implement this.

### The `Cleaner` Trait
```rust
pub trait Cleaner {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn probe(&self, path: &Path) -> Vec<DiscoveryResult>;
}
```

## Data Structures
* `DiscoveryResult`: Contains the path, estimated size, category, and "risk level" (1-10).
* `Category`: Enum (e.g., `BuildArtifact`, `PackageCache`, `SimulatorImage`).

## Extension Strategy
New cleaners should be added as separate modules in `src/cleaners/`. The main engine should dynamically or statically register these modules.
