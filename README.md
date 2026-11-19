# NetWatcher

NetWatcher is a native desktop application for Windows 10 and 11 that provides live network diagnostics and traffic visibility, with a focus on responsiveness, bounded measurements, and clear separation between the UI and measurement engines.

The repository contains a native desktop shell, Ping Monitor, an M-Lab NDT7 Speed Test, a DNS Analyzer, and a Traffic Analyzer for Windows TCP/UDP endpoints. Measurement and connection snapshots are held in bounded session memory; per-process byte attribution is deferred for this release, and stabilization is in progress. The complete product scope, architecture, task sequence, and agent workflow are documented in [`docs/README.md`](docs/README.md).

## Project status

- Language: Rust.
- Target: Windows 10/11 desktop.
- UI: native Rust GUI based on `egui`/`eframe`.
- Architecture: one Rust package with feature modules; no separate crate per feature.
- Current scope: native desktop shell, Ping Monitor, consent-gated M-Lab Speed Test, DNS comparison across configured and public resolvers, and Windows TCP/UDP connection snapshots with process metadata.
- Traffic limitation: per-process upload/download byte totals are deferred for this release; IP Helper endpoint rows do not provide byte measurements.
- Distribution status: this private repository has no product license or installer assigned. Choose a license and packaging method before redistribution. `Cargo.lock` pins the tested dependency graph; third-party license metadata is reviewed in `docs/architecture/technology.md`.

## Build and run

Prerequisites: Rust 1.95 or later on the stable channel, plus the Visual C++ build tools and Windows SDK for the `x86_64-pc-windows-msvc` target.

```powershell
cargo run --locked
```

To build without launching, run `cargo build --locked`; the executable is `target\\debug\\netwatcher.exe`. For an optimized build and launch, use `cargo run --release --locked` (the executable is `target\\release\\netwatcher.exe`).

## Start here

1. Read [`AGENTS.md`](AGENTS.md) before making repository changes.
2. Read [`docs/README.md`](docs/README.md) for the documentation map and required reading order.
3. Read the active local task at `.local/tasks/active.md` when it exists. That file is intentionally ignored by Git; the tracked template is [`docs/templates/local-task.md`](docs/templates/local-task.md).

All repository documentation, source code, comments, issues, and commit messages are written in English. A future Polish translation belongs in separate `.pl.md` files.
