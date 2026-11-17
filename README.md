# NetWatcher

NetWatcher is a planned native desktop application for Windows 10 and 11. It will provide live network diagnostics and traffic visibility, with a focus on responsiveness, low system overhead, and clear separation between the UI and measurement engines.

The repository is currently at the project-bootstrap stage. The first implementation task creates the Rust package and repository workflow; it deliberately does not implement monitoring features or a GUI. The complete product scope, architecture, task sequence, and agent workflow are documented in [`docs/README.md`](docs/README.md).

## Project status

- Language: Rust.
- Target: Windows 10/11 desktop.
- Planned UI: native Rust GUI based on `egui`/`eframe`.
- Initial crate: one Rust package with feature modules; no separate crate per feature.
- Current scope: documentation and the first scaffold task are defined; feature work follows the roadmap.

## Start here

1. Read [`AGENTS.md`](AGENTS.md) before making repository changes.
2. Read [`docs/README.md`](docs/README.md) for the documentation map and required reading order.
3. Read the active local task at `.local/tasks/active.md` when it exists. That file is intentionally ignored by Git; the tracked template is [`docs/templates/local-task.md`](docs/templates/local-task.md).

All repository documentation, source code, comments, issues, and commit messages are written in English. A future Polish translation belongs in separate `.pl.md` files.
