# Technology and decision register

This document separates product decisions from library candidates. A library appearing in the candidate list is not automatically part of `Cargo.toml`; add dependencies only in the task that first needs and validates them.

## 1. Baseline decisions

| Topic | Decision | Reason / constraint |
| --- | --- | --- |
| Language | Rust stable | Windows desktop target and low-overhead requirement |
| Edition | Rust 2024 | Use a current stable edition; record the concrete compiler via the repository toolchain policy |
| Package shape | One Cargo package/crate initially | Features are separate Rust modules, not separate crates |
| OS target | Windows 10 and 11 | POC target; Windows APIs are isolated behind adapters |
| UI direction | Native `egui` with `eframe` 0.37 | Introduced in T-002; only Windows desktop features are enabled |
| Minimum Rust | 1.95 | Required by `eframe` 0.37; CI follows stable |
| Persistence | None for measurement history | Charts and rolling calculations use bounded memory |
| UI language | English first | Add a separate Polish translation file only when requested |

The Rust 2024 edition is stable. `eframe` 0.37 requires Rust 1.95 and supports native Windows apps. Its default renderer is `wgpu`; this project enables only the `glow` renderer for the Windows desktop shell and defers renderer performance review to stabilization. See [eframe 0.37 release notes](https://github.com/emilk/egui/blob/0.37.0/crates/eframe/CHANGELOG.md), [eframe 0.37 manifest](https://github.com/emilk/egui/blob/0.37.0/crates/eframe/Cargo.toml), and [native usage](https://github.com/emilk/egui/blob/0.37.0/crates/eframe/README.md).

## 2. POC dependency candidates

| Candidate | Intended use | Add when |
| --- | --- | --- |
| `eframe` / `egui` 0.37 | Native window and UI; `glow` renderer, accessibility, clipboard, links, and bundled default fonts | Added in T-002; defer charts and persistence dependencies |
| `egui_plot` | Live chart widgets | First chart task that validates it meets interaction/performance needs |
| `tokio` | Async task runtime, if the selected engine requires it | A feature task demonstrates the need; do not add for scaffold alone |
| `reqwest` | HTTP transfer client | T-005, if selected speed-test protocol uses HTTP |
| `hickory-resolver` | DNS queries and resolver configuration | T-006, after Windows resolver and transport behavior is specified |
| `windows` crate | Windows API bindings | A feature task needs concrete Windows APIs |
| `serde` | Serialization/deserialization | Only when a real config/protocol needs it; no settings file is planned yet |
| `tracing` | Structured diagnostics | When the app has background engines and a defined log policy |

Do not add every candidate in T-001. Keep optional dependencies and `eframe` feature flags minimal; Windows build size and startup behavior should be considered when the UI task selects renderer features.

## 3. Decisions to resolve in implementation tasks

### D-01: Ping measurement semantics (T-003)

Before presenting statistics, specify probe interval, timeout, rolling sample count/time window, jitter formula, packet-loss denominator, and how a failed/expired target appears. Keep the initial choice simple and bounded. Add deterministic tests for every formula and edge condition.

### D-02: Sustained speed-test endpoint (T-004, before T-005)

No service is approved by the POC. Compare endpoint/service ownership, protocol, duration limits, upload support, rate limits, privacy/telemetry, licensing/terms, availability, and whether it permits one continuous transfer. Record the selected contract and fallback behavior before implementing T-005. The transfer engine must be mockable for tests.

### D-03: DNS transport and system resolver behavior (T-006)

Specify how Windows' configured resolver is queried, which transports are supported for named public resolvers, how custom resolver addresses are validated, and what the UI says when a selected transport is unavailable. Do not silently switch transports.

### D-04: Per-process traffic accounting (T-008)

Compare ETW and Windows Filtering Platform for byte attribution, permissions/admin requirements, lifecycle behavior, packaging, and testability. Select one only after a small documented spike. If reliable per-process attribution is not feasible for the first release, ship connection metadata as a separately labelled capability and do not fabricate byte totals.

### D-05: User settings persistence

Default for the first release: target lists and simple view state are session-only. Revisit only if users need settings to survive restart; do not introduce a database as a shortcut.

## 4. Dependency policy

- Commit `Cargo.lock` for the desktop application so local builds and CI resolve the same dependency graph.
- Add dependencies with the smallest required feature set and a clear owning module.
- Check Windows 10/11 compatibility, maintenance state, licensing, transitive build tools, and binary/runtime impact before adding a dependency.
- Prefer existing Rust/platform APIs when they are clear and maintainable; do not wrap a large dependency in a home-grown abstraction without a concrete reason.
- Document a dependency that materially changes startup, permissions, data handling, or the CI runner requirements.
