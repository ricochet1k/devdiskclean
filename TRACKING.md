# devdiskclean — Review Tracking

Tracking doc for the code review of 2026-02. Items are ordered by priority within
each section. IDs are stable — reference them in commit messages (`fix(C1): ...`).

**Legend:** `[ ]` todo · `[x]` done · `[~]` in progress · `[-]` won't fix (with reason)

---

## Status

**All implementation items closed except D8, React Native (partial), two Tier 1
leftovers and Tier 3.** Verified by:

- `cargo test` — 74 library tests + 9 integration tests
- `cargo clippy --all-targets -- -D warnings` — clean
- `cargo fmt --all --check` — clean
- `./docker/run.sh` — 37 end-to-end checks, and the full test suite executed on
  Linux inside the image (wired into CI)

Done: C1-C6, B1-B16, D1-D4, D6, D7, T1-T5, all Tier 1 cache targets, all Tier 2
project-local artifacts, `--json` output, and parallel sizing.

Scan cost after parallelising discovery and sizing (`rayon`, measured on a dev
Mac): global discovery 12.4s -> 5.1s, a `~/code` project scan 5.9s -> 0.8s warm,
full default run ~18s -> ~7.9s. Result order stays deterministic; only
`disk_free_bytes` varies between runs, which is inherent.

### Test architecture

| Layer | Location | Covers |
|---|---|---|
| Unit | `src/cleaners/*` | each cleaner against a tempdir fixture; risk tables; hardlink/symlink sizing |
| Engine | `src/scan.rs` | trigger + extension dispatch, dedupe, pruning, size/day filters, progress |
| Keys | `src/input.rs` | every binding per mode (normal / confirming / deleting), key-release filtering, Ctrl-C |
| UI state | `src/app.rs` | grouping, section toggles, **cursor movement**, scripted key sessions, failed-item retention |
| Integration | `tests/deletion.rs` | scan→delete through the public API, symlink safety, tracked-vs-ignored risk, error propagation |
| End-to-end | `docker/` | real binary against disposable fixtures, sparse Docker image, High-risk gating|
| Contract | `src/output.rs`, `tests/json.rs` | JSON schema stability, action states, exact byte assertions via `jq` |
| Terminal safety | `tests/no_terminal_leak.rs` | no subprocess may write to the terminal the TUI owns (stub `docker`, temp `HOME`) |

The lib/bin split is what made this possible: previously everything lived in
`src/main.rs` and nothing could be imported by a test.

### Still open

- **D8** — extra `Category` variants (`Docker`, `IdeCache`, `Logs`, `VmImage`).
- **React Native** (partial) — `ios/build` not yet handled.
- Tier 1 leftovers: iOS device backups, Trash + APFS snapshots, stale Android
  SDK `platforms/*` / `build-tools/*` (needs a keep-last-N policy).
- Tier 3 product features, plus the optional "mark gitignored findings" badge.

### Fixed after shipping

- **B17 — Down arrow never moved the cursor.** `App::next` clamped instead of
  incrementing, so the selection was stuck on the first row. Replaced by a pure
  key map (`src/input.rs`) plus cursor tests; `pressing_down_reaches_every_row`
  now guards it.
- **B18 — cleaner subprocess output sprayed over the TUI.** `docker rmi -f` and
  `docker builder prune -f` were run with stdout inherited, so Docker's
  `Untagged:`/`Deleted:` lines landed in the middle of the interface. All
  subprocesses now go through `utils::run_quiet` (both streams captured, stderr
  surfaced in the structured failure), and `tests/no_terminal_leak.rs` pins it.

**Behaviour change:** `--delete` / `--delete-globals` now require `--yes`;
without it they print the plan and exit without touching anything. High risk
items additionally require `--force-risk`.

---

## Note on build artifacts & gitignore

A design constraint that shapes C6: **build artifacts are normally gitignored, and
that is exactly what this tool is supposed to find.** So:

- "Is the artifact gitignored?" is **not** a reason for caution — it is the happy path.
- `git status --porcelain` excludes ignored paths by default, so a normal
  `node_modules`/`target` does **not** falsely mark a repo dirty. The current
  `is_git_dirty` is therefore less noisy than it first appears.
- The real risk signal is **tracked files inside the delete target** (someone
  committed `target/` or `Pods/`). That means data loss that git will not
  recover, because the working copy has the only copy of uncommitted edits to
  those files.
- Secondary signal: unrelated *unignored* changes elsewhere in the same repo
  (Medium, mtime-based freshness only — it does not mean the artifact is precious).

---

## 🔴 Critical — data loss / safety

- [x] **C1 — Symlink-safe deletion.**
      `delete_path_with_progress` (`src/utils.rs:35`) uses `Path::is_dir()`,
      which follows symlinks. A directory symlink (e.g. npm-workspace
      `node_modules/@org/ui -> ../../packages/ui`) causes the recursion to
      delete the *target's contents*, then fail `remove_dir`.
      Fix: `symlink_metadata()`, detect symlinks, `remove_file()` them, never recurse.

- [x] **C2 — Hardlink / inode-aware sizing.**
      `calculate_dir_size` sums `metadata.len()` per entry. pnpm workspaces and the
      pnpm global store hardlink, so sizes inflate ~5-10×. Cargo and ccache also
      hardlink. Fix: dedupe on `(dev, ino)` (unix) and/or use `st_blocks * 512`.

- [x] **C3 — `RiskLevel::High` is unreachable; risk table is wrong.**
      No cleaner ever emits `High`, so the whole "⚠️ HIGH RISK (Manual Selection
      Required)" UI section (`src/main.rs:115`) is dead code, and `--delete-globals`
      removes irreplaceable data with no confirmation:
      - `~/Library/Developer/Xcode/Archives` → **High** (irreplaceable App Store builds)
      - `~/Library/Developer/CoreSimulator/Devices` → **High** (wipes every simulator + app state)
      - `~/Library/Developer/Xcode/iOS DeviceSupport` → **Medium**
      - `~/Library/Application Support/MobileSync/Backup` (when added) → **High**

- [x] **C4 — Non-UTF-8 paths become silent no-op "successes".**
      `DiscoveryResult.id` is a `String` from `to_string_lossy()`. A non-UTF-8 path
      becomes `…/caf\u{FFFD}`, which does not exist → `delete_path_with_progress`
      returns `Ok(())` early → counted as reclaimed. Fix: store `PathBuf`; never
      treat "does not exist" as success.

- [x] **C5 — Failed deletions are hidden and reported as wins.**
      `perform_deletion_sync` (`main.rs:389`) ignores partial failures, the TUI
      unconditionally drops the row (`main.rs:453`), and `DockerCleaner::delete`
      always returns `Ok(())` even when `docker rmi` fails (and reports `bytes: 0`,
      so the reclaimed total is fiction for Docker). Fix: propagate per-item
      outcome, keep failed rows visible, show a failure count.

- [x] **C6 — Git safety check is too weak and fails open.**
      `is_git_dirty` returns `false` on any error → everything is "Low".
      Fix, per the note above:
      1. `git ls-files --error-unmatch -- <target>` (any output) → **High**: "tracked
         files inside this directory would be permanently deleted".
      2. Unignored changes elsewhere in the repo → **Medium**, unless the change is
         inside the target.
      3. `Unknown` (git missing / command failed) → **Medium**, never `Low`.
      Stop calling it once per candidate (see B15).

---

## 🟠 Correctness / behavior bugs

- [x] **B1 — `"/Library"` substring prune breaks legitimate scans.**
      `should_prune_subtree` (`main.rs:363`) prunes any path containing `/Library`.
      `devdiskclean --paths ~/Library/Developer` scans **nothing**. A project folder
      named `Library` is skipped. Fix: match on absolute path components, not substrings.

- [x] **B2 — Prune list contains legitimate source directory names.**
      `build`, `bin`, `obj`, `target` are pruned wholesale, so `src/bin/` (Rust),
      Gradle module `build/` source trees, and any folder named like an artifact is
      never walked — hiding real anchors (`package.json`, `Cargo.toml`) within.
      Fix: prune only directories *known to be artifacts* in context (anchor-verified),
      not by bare name.

- [x] **B3 — Pruning is slow and silently disables itself.**
      For the default relative root `.`, `canonicalize()` runs on **every** directory
      (one syscall per entry, the hot path), and on failure the fallback is a relative
      path whose `strip_prefix(root_abs)` fails → **no pruning at all** for that
      subtree. Fix: compute the relative path from the walk root once.

- [x] **B4 — Prune rules are macOS/Linux-only.** `/System`, `/Volumes`, `/proc` never
      match Windows paths, so the walker can descend `C:\Windows`. Fix: `cfg!(windows)`
      prefixes + drive-root guard.

- [x] **B5 — `PageDown` / `next` underflow panic.** `self.display_rows.len() - 1`
      (`main.rs:165`, `main.rs:183`) panics on an empty list. Use `saturating_sub`.

- [x] **B6 — Deletion thread disconnect leaves the UI stuck forever.**
      The drain loop (`main.rs:432`) ignores `TryRecvError::Disconnected`; a panicking
      worker leaves `app.deleting = Some(..)` permanently, input disabled.

- [x] **B7 — No terminal guard.** Any `?`/panic inside `run_tui` leaves raw mode +
      alternate screen enabled. Fix: RAII guard (`Drop`) + panic hook.

- [x] **B8 — No `KeyEventKind::Press` filter, no Ctrl-C.** Key repeat on Windows/kitty
      double-toggles; Ctrl-C escapes the raw-mode restore.

- [x] **B9 — Cleaner registry hardcoded twice** (`main.rs:257`, `main.rs:540`), and
      dispatch uses `.unwrap()` (`main.rs:341`) → panic on a mismatch. Fix: single
      `cleaners::all()` returning `Vec<Arc<dyn Cleaner>>`.

- [x] **B10 — `--delete` / `--delete-globals` are unguarded.** No confirmation, no
      `--dry-run`, no `--yes`, and no risk filtering (Medium dirty-git items included).
      AGENTS.md requires a dry-run path for every deletion. Fix: require `--yes`
      (or interactive confirm) and skip `High` unless `--force-risk`.

- [x] **B11 — "Stale" is measured against the wrong thing.** `last_accessed` is the
      *directory's* atime — relatime-suppressed/disabled on macOS and meaningless for
      a build dir. Fix: newest mtime inside the tree (bounded sample for huge dirs).
      `docs/agents/implementation.md` already specifies mtime; the code says atime.

- [x] **B12 — `--days` keeps items with no timestamp** (`filter_result`, `main.rs:378`),
      so all Docker items always appear fresh. Decide and document.

- [x] **B13 — O(n²) dedupe.** `all_results.iter().any(|r| r.id == result.id)` per
      candidate; with thousands of `__pycache__` results this dominates. Use a `HashSet`.

- [x] **B14 — `disk_free` captured once** and never refreshed in the footer.

- [x] **B15 — `is_git_dirty` spawns a subprocess per candidate.** Python calls it up to
      4× per project (`.venv`/`venv`/`env`/`.env`). Memoize per project root; run
      `git status` at most once per repo.

- [x] **B16 — Logical vs allocated size.** `metadata.len()` over-reports sparse files
      (`Docker.raw` is famously sparse). Report both, or use allocated size on unix.

---

## 🟡 Design / maintainability

- [x] **D1 — `id: String` is overloaded** as path, display string, and dispatch key
      (`docker.rs:100` does `id.contains("image/")`). Replace with
      `enum Target { Path(PathBuf), DockerImage(String), DockerBuildCache }`.
- [x] **D2 — ~40 lines of copy-paste per cleaner.** Extract
      `DiscoveryResult::from_dir(path, project_root, category, default_risk)` and a
      centralized risk table; each cleaner drops to ~10 lines.
- [x] **D3 — `find_root_indices` is wrong by construction.** `project_root_index =
      components.len() - 2` assumes the target is a direct child of the project root.
      Compute from the actual project root passed in.
- [x] **D4 — `description()` is never used** (`cargo check` warns). Surface it in the
      TUI detail pane or delete the method.
- [-] **D5 — `ignore` dependency is unused** while the README claims gitignore
      awareness. Use `ignore::WalkBuilder` (fixes B1/B2 and adds `.gitignore` support)
      or drop the dep.
      **WON'T FIX (decided):** do not prune gitignored paths — a project can live
      under an ignored directory. Keep the anchor-aware pruning. Remove the
      `ignore` dependency instead. **Done** — removed from `Cargo.toml`.
- [x] **D6 — `Cargo.lock` is gitignored.** Wrong for a binary crate; commit it.
- [x] **D7 — `test_scan/` fixture is untracked** in the repo root.
- [ ] **D8 — `Category` needs more variants** (`Docker`, `IdeCache`, `Logs`, `VmImage`);
      `android.rs:49` classifies via `contains("avd")`.

---

## 🧪 Testing

- [x] **T1** — Global-cleaner tests are `let _ = global_discovery();`: they touch the
      real `$HOME` and assert nothing.
      **Done:** each global cleaner exposes `discover(home)`; tests use a
      tempdir home and assert discovered paths, sizes and risk levels.
- [x] **T2** — No tests for `delete_path_with_progress`, `is_git_dirty`,
      `filter_result`, `find_root_indices`, `format_standard_path`,
      `perform_deletion_sync`, or the TUI state machine.
      **Done:** the crate is now lib+bin (`src/lib.rs`), so the scan engine
      (`src/scan.rs`) and the UI state machine (`src/app.rs`) are unit-tested,
      and `tests/deletion.rs` exercises scan+delete through the public API.
      Global cleaners take an injected home (`discover(home)`), so their
      discovery no longer needs to touch the real `$HOME` to be tested.
- [x] **T3** — No symlink test (would have caught C1) and no hardlink test (C2).
- [x] **T4** — CI lacks `cargo clippy -- -D warnings` and `cargo fmt --check`.
- [x] **T5 — Containerized fixture harness.** Dockerfile + fixture tree (symlink to a
      "precious" source dir, pnpm-style hardlinks, gitignored artifacts, a dirty repo,
      tracked files inside an artifact dir) so destructive paths are exercised without
      ever touching the host filesystem.

---

## 🌱 New cleaning targets

### Tier 1 — highest bytes reclaimed, currently missing

- [x] npm / pnpm / yarn / bun global caches — `~/.npm/_cacache`, `~/Library/pnpm/store`,
      `~/Library/Caches/Yarn`, `~/.bun/install/cache` (2–20 GB)
- [x] Go — `~/Library/Caches/go-build` / `$GOCACHE`, `~/go/pkg/mod` (2–15 GB)
- [x] uv / pip / conda — `~/.cache/uv`, `~/Library/Caches/pip`, `~/.conda/pkgs` (1–10 GB)
- [x] Gradle — `~/.gradle/wrapper/dists`, `~/.gradle/daemon` logs (1–8 GB)
- [x] Maven — `~/.m2/repository` (1–10 GB)
- [~] Android SDK — `system-images`, stale `platforms/*`, `build-tools/*` (5–30 GB)
- [x] Xcode extras — `~/Library/Caches/com.apple.dt.Xcode`,
      `~/Library/Developer/Xcode/UserData/Previews`, `DocumentationCache`,
      `~/Library/Developer/CoreSimulator/Caches` (1–10 GB)
- [x] clangd index — `~/.cache/clangd/index` (1–20 GB)
- [x] ccache / sccache — `~/.ccache`, `~/Library/Caches/Mozilla.sccache` (1–10 GB)
- [x] Browsers for testing — `~/Library/Caches/ms-playwright`, `~/.cache/puppeteer`,
      `~/Library/Caches/Cypress` (1–5 GB)
- [x] Docker raw disk / buildx / colima —
      `~/Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw`, `~/.docker/buildx`,
      `~/.colima` (10–100 GB, report *allocated* size — see B16)
- [ ] iOS device backups — `~/Library/Application Support/MobileSync/Backup` (High risk)
- [ ] Trash + APFS local snapshots — `~/.Trash`, `tmutil listlocalsnapshots`

### Tier 2 — project-local, fits the existing trigger model

- [x] JS tooling (`package.json`) — `.next`, `.nuxt`, `.turbo`, `.parcel-cache`,
      `.svelte-kit`, `.angular`, `.expo`, `dist`, `out`, `coverage`, `.nyc_output`,
      `storybook-static`, `.eslintcache`, `.vite`
- [x] C/C++ (`CMakeLists.txt` / `Makefile` / `meson.build`) — `build/`,
      `cmake-build-*/`, `CMakeFiles`, `.ninja_deps`
- [x] .NET (`*.csproj` / `*.sln`) — `bin/`, `obj/` (**already in the prune list with no
      cleaner, so it is pure cost today**)
- [x] SwiftPM (`Package.swift`) — `.build`, `~/Library/Caches/org.swift.swiftpm`
- [x] Terraform (`*.tf`) — `.terraform/`
- [x] Ruby (`Gemfile`) — `vendor/bundle`, `~/.bundle/cache`, `~/.gem`
- [x] PHP (`composer.json`) — `vendor/` (Medium), `~/.composer/cache`
- [x] Elixir (`mix.exs`) — `_build/`, `deps/`, `~/.hex`
- [x] Haskell (`*.cabal`) — `dist-newstyle`, `~/.stack`, `~/.cabal/packages`
- [x] Unity (`ProjectSettings/`) — `Library/`, `Temp/`, `Obj/`, `Logs/`
- [x] Unreal (`*.uproject`) — `Intermediate/`, `DerivedDataCache/`, `Saved/`
- [x] Godot (`project.godot`) — `.godot/imported/`
- [x] Bazel (`MODULE.bazel`) — `bazel-*` symlinks, `~/.cache/bazel`
- [x] Kotlin/Native — `~/.konan`
- [~] React Native — `android/.gradle`, `android/app/build`, `ios/Pods`, `ios/build`
- [x] Python extras (`pyproject.toml`) — `.mypy_cache`, `.pytest_cache`, `.ruff_cache`,
      `.tox`, `.nox`, `*.egg-info`, `dist/`
- [x] Rust extras — `~/.cargo/registry/src`, `~/.cargo/git/db`
- [ ] ML — `~/.cache/huggingface`, `~/Library/Caches/torch` (Medium: re-download)

- [ ] **Mark findings that are gitignored** (optional, nice-to-have): show an
      'ignored' badge from `git check-ignore -q <path>`. Purely informational —
      ignored is the expected state for a build artifact, so it must not raise risk.

### Tier 3 — product features

- [ ] Move to **Trash** by default (`trash` crate), `--permanent` to opt in
- [ ] Audit log + `undo` — `~/.local/share/devdiskclean/history-<ts>.json`
- [x] `--json` output (CSV still open) + `--dry-run --list` for scripting
- [ ] Config file `~/.config/devdiskclean/config.toml` — ignore globs, per-cleaner
      enable/disable, declarative `[[rule]]` (anchor + target + risk)
- [ ] `ignore::WalkBuilder` instead of the hand-rolled prune list (fixes B1/B2, adds
      `.gitignore` support)
- [ ] TUI sort/filter — sort by size/age/category, `/` search, `c` category filter
- [x] Parallel sizing (`rayon`); size cache still open
- [ ] Per-item drill-down — largest children before committing
- [ ] "Why is this stale?" — `git log -1 --format='%cr'`, newest mtime, largest child
- [ ] `--min-size`, `--top N`, keep-last-N-versions policies
- [ ] Cross-platform path table (Windows: `%LOCALAPPDATA%`, `%USERPROFILE%\.gradle`,
      `.nuget\packages`) so the Windows CI job means something

---

## Fix order (working plan)

1. ~~**C1** symlink-safe deletion + **C4** `PathBuf` ids + **T5** container harness~~
   — done; `delete_path_with_progress` unlinks symlinks, `Target` is a `PathBuf`.
2. ~~**C6** tri-state git check + tracked-file detection~~ — done; memoized per
   repo, `Unknown → Medium`, tracked files inside the target → `High`.
3. ~~**C3** real risk levels + **B10** deletion gate~~ — done; Archives and
   simulator devices are `High`, `--yes` / `--force-risk` gate the CLI.
4. ~~**B1/B2/B3/B4** pruning fixes~~ — done in place (component matching,
   anchor-aware `build`/`target`, no per-entry `canonicalize`). **D5** (adopt
   `ignore::WalkBuilder`) is now optional and needs a decision.
5. ~~**C2** inode-aware sizing~~ — done in `dir_stats`, verified in the harness.
6. ~~**B5-B9, B11-B15** TUI robustness, registry, dedupe, staleness~~ — done.
7. ~~**D1/D2/D3/D4** Target enum + centralized result builder~~ — done.
8. ~~Tier 1 cleaners~~ — global caches done, including the Docker disk image
   (allocated-size aware).
9. ~~Tier 2 project-local artifacts~~ — done via `src/cleaners/projects.rs`.
10. Next: Tier 3 product features (trash + audit log, JSON export, config file,
    TUI sort/filter, parallel sizing).
