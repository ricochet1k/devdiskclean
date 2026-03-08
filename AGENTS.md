# Agent Instructions

This document provides specialized guidance for AI agents working on the `devdiskclean` project.

## Agent Roles & Sub-documents

| Agent Area | Description | Link |
| :--- | :--- | :--- |
| **Architect** | High-level system structure, modularity, and trait definitions. | [docs/agents/architect.md](./docs/agents/architect.md) |
| **Implementation** | Guidelines for writing Cleaners, safety checks, and CLI logic. | [docs/agents/implementation.md](./docs/agents/implementation.md) |
| **Testing** | Strategy for mocking the filesystem and verifying deletions. | [docs/agents/testing.md](./docs/agents/testing.md) |

## Core Directives for All Agents
* **Safety:** Any code that performs a deletion MUST have a corresponding dry-run mode and a safety check (e.g., `is_git_clean`).
* **Performance:** Use efficient filesystem walking (e.g., `ignore` or `walkdir`). Avoid loading entire directory trees into memory if possible.
* **Consistency:** Follow the established Rust idiomatic patterns (Result-based error handling, clear ownership).
