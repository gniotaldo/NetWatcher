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
| Ping engine | `ping-async` 1.0.2 with Tokio 1.x | Windows ICMP API support, concurrent async probes, and cancellable feature workers; no command-line parsing |

The Rust 2024 edition is stable. `eframe` 0.37 requires Rust 1.95 and supports native Windows apps. Its default renderer is `wgpu`; this project enables only the `glow` renderer for the Windows desktop shell and defers renderer performance review to stabilization. See [eframe 0.37 release notes](https://github.com/emilk/egui/blob/0.37.0/crates/eframe/CHANGELOG.md), [eframe 0.37 manifest](https://github.com/emilk/egui/blob/0.37.0/crates/eframe/Cargo.toml), and [native usage](https://github.com/emilk/egui/blob/0.37.0/crates/eframe/README.md).

## 2. POC dependency candidates

| Candidate | Intended use | Add when |
| --- | --- | --- |
| `eframe` / `egui` 0.37 | Native window and UI; `glow` renderer, accessibility, clipboard, links, and bundled default fonts | Added in T-002; defer charts and persistence dependencies |
| `ping-async` 1.0.2 | IPv4/IPv6 ICMP probes through platform APIs | Added in T-003; Windows uses the ICMP API, while Unix builds use ICMP sockets |
| `egui_plot` 0.38.0 | RTT chart widget compatible with `egui` 0.37 | Added in T-003 for the required bounded Ping Monitor chart; defer shared chart abstractions until another feature needs one |
| `tokio` | Feature-owned async task runtime and bounded channels for Ping workers | Added in T-003 with only the runtime, time, synchronization, and macro features needed by the engine |
| `reqwest` | HTTP transfer client | T-005, if selected speed-test protocol uses HTTP |
| `hickory-resolver` | DNS queries and resolver configuration | T-006, after Windows resolver and transport behavior is specified |
| `windows` crate | Windows API bindings, including best-route lookup for the default gateway | Added in T-003 with narrow application IP Helper features; `ping-async` enables the additional Windows APIs it requires |
| `serde` | Serialization/deserialization | Only when a real config/protocol needs it; no settings file is planned yet |
| `tracing` | Structured diagnostics | When the app has background engines and a defined log policy |

Do not add every candidate in T-001. Keep optional dependencies and `eframe` feature flags minimal; Windows build size and startup behavior should be considered when the UI task selects renderer features.

## 3. Decisions to resolve in implementation tasks

### D-01: Ping measurement semantics (T-003) — resolved

T-003 sets a one-second nominal probe interval and a one-second reply timeout, with one outstanding probe per target and missed intervals skipped. Each target retains the last 60 completed outcomes. Current RTT is available only for the latest successful outcome; minimum, maximum, and arithmetic mean use successful RTTs in the window. Jitter is the arithmetic mean absolute difference of adjacent successful outcomes; failures break adjacency. Packet loss counts timeout and unreachable outcomes over all success, timeout, and unreachable outcomes; local setup/send errors are excluded. A successful reading becomes stale if no newer outcome arrives for three probe intervals. After a failed probe, an earlier successful RTT is not shown as current, though it can remain in the rolling summary and graph. Hostnames use the first address returned by the Windows system resolver for the session. The default gateway is the next hop from the best IPv4 route to `1.1.1.1`; failed lookup is shown as unavailable without substituting a host. Session target count is capped at 16.

Use `ping-async` 1.0.2 (MIT) for platform ICMP calls, Tokio 1.49 for concurrent feature-owned workers, and `egui_plot` 0.38.0 (MIT OR Apache-2.0) for the bounded RTT graph. The crate documents Windows IPv4/IPv6 support through `IcmpSendEcho2Ex`/`Icmp6SendEcho2`; the router adapter uses `GetBestRoute`. See the [ping-async crate documentation](https://docs.rs/ping-async/1.0.2/ping_async/), [Microsoft ICMP API reference](https://learn.microsoft.com/en-us/windows/win32/api/icmpapi/), [Microsoft GetBestRoute reference](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getbestroute), and [egui_plot 0.38.0 package manifest](https://docs.rs/crate/egui_plot/0.38.0/source/Cargo.toml). Add deterministic calculation and validation tests, with network behavior isolated behind an adapter.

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
