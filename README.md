# devdiskclean

`devdiskclean` is an intelligent, developer-focused disk cleanup tool written in Rust.

## Features
- **Smart Detection:** Understands project structures (Node.js, Rust, etc.) and targets build artifacts.
- **Safety First:** Dry-run by default. Checks for anchor files (like `package.json` or `Cargo.toml`) before suggesting deletion.
- **Efficient:** Uses fast filesystem walking and respects `.gitignore`.

## Usage
To run a dry-run scan of your current directory:
```bash
cargo run
```

To scan a specific path:
```bash
cargo run -- --path /path/to/projects
```

To actually delete the discovered clutter:
```bash
cargo run -- --delete
```

## Roadmap
- [x] Core Discovery Engine & Trait
- [x] Node.js `node_modules` Support
- [x] Rust `target` Support
- [ ] Global Caches (npm, cargo)
- [ ] iOS/Android Simulator Image Detection
- [ ] Git Status Integration (Safety Check)
- [ ] Interactive TUI
