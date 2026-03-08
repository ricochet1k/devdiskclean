# Implementation Agent Guidance

## Writing a Cleaner
When implementing a new cleaner (e.g., `CPlusPlusCleaner`):
1. **Identify Anchor Files:** What file proves this is a C++ project? (e.g., `CMakeLists.txt`, `Makefile`).
2. **Identify Target Directories:** What directories are safe to delete? (e.g., `build/`, `bin/`, `.o` files).
3. **Calculate Size:** Use efficient methods to get recursive directory size.
4. **Staleness:** Report the `mtime` or `atime` of the most recently modified file in the target directory.

## Safety Checks
* **Git Status:** Before suggesting a deletion in a project folder, check if `git status --porcelain` is empty. If not, mark the risk level as "High".
* **Path Validation:** Ensure paths are absolute and resolved to prevent symbolic link loops.
