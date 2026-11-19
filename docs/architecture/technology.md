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
| `reqwest` 0.13.5 | M-Lab Locate HTTPS discovery and URL parsing, using rustls | Added in T-005 with JSON and rustls support; no system OpenSSL dependency |
| `tokio-tungstenite` 0.30.0 | NDT7 WebSocket/TLS transfer using Windows Schannel through `native-tls` | Added in T-005 with connect/handshake; keeps certificate validation and supports the Windows TLS behavior required by the M-Lab endpoint |
| `futures-util` 0.3.31 | Split WebSocket stream/sink and async send/receive | Added in T-005 for the duplex WebSocket API |
| `serde` / `serde_json` | Deserialize Locate v2 endpoint responses | Added in T-005; no local config or persistence format is introduced |
| `bytes` 1.11.0 | Share the fixed upload payload buffer across WebSocket frames without per-frame copies | Added in T-005; payload is generated once per session and not retained after it ends |
| `hickory-resolver` 0.26.3 | Async DNS queries; Windows registry system resolver config; UDP/TCP transport | Added in T-006 with only `system-config` and `tokio`; DoH/DoT and their TLS dependencies stay disabled |
| `windows` crate 0.62.2 | Windows IP Helper TCP/UDP owner-PID tables and limited-information process image lookup | IP Helper was added in T-003; `Win32_System_Threading` is added in T-007; `ping-async` enables additional APIs it requires |
| `serde` | Serialization/deserialization | Only when a real config/protocol needs it; no settings file is planned yet |
| `tracing` | Structured diagnostics | When the app has background engines and a defined log policy |

Do not add every candidate in T-001. Keep optional dependencies and `eframe` feature flags minimal; Windows build size and startup behavior should be considered when the UI task selects renderer features.

## 3. Decisions to resolve in implementation tasks

### D-01: Ping measurement semantics (T-003) — resolved

T-003 sets a one-second nominal probe interval and a one-second reply timeout, with one outstanding probe per target and missed intervals skipped. Each target retains the last 60 completed outcomes. Current RTT is available only for the latest successful outcome; minimum, maximum, and arithmetic mean use successful RTTs in the window. Jitter is the arithmetic mean absolute difference of adjacent successful outcomes; failures break adjacency. Packet loss counts timeout and unreachable outcomes over all success, timeout, and unreachable outcomes; local setup/send errors are excluded. A successful reading becomes stale if no newer outcome arrives for three probe intervals. After a failed probe, an earlier successful RTT is not shown as current, though it can remain in the rolling summary and graph. Hostnames use the first address returned by the Windows system resolver for the session. The default gateway is the next hop from the best IPv4 route to `1.1.1.1`; failed lookup is shown as unavailable without substituting a host. Session target count is capped at 16.

Use `ping-async` 1.0.2 (MIT) for platform ICMP calls, Tokio 1.49 for concurrent feature-owned workers, and `egui_plot` 0.38.0 (MIT OR Apache-2.0) for the bounded RTT graph. The crate documents Windows IPv4/IPv6 support through `IcmpSendEcho2Ex`/`Icmp6SendEcho2`; the router adapter uses `GetBestRoute`. See the [ping-async crate documentation](https://docs.rs/ping-async/1.0.2/ping_async/), [Microsoft ICMP API reference](https://learn.microsoft.com/en-us/windows/win32/api/icmpapi/), [Microsoft GetBestRoute reference](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getbestroute), and [egui_plot 0.38.0 package manifest](https://docs.rs/crate/egui_plot/0.38.0/source/Cargo.toml). Add deterministic calculation and validation tests, with network behavior isolated behind an adapter.

### D-02: Sustained speed-test endpoint (T-004, before T-005) — resolved

On 2026-11-19 the owner approved M-Lab NDT7 and the product changes needed to use it: each direction is a server-terminated test of up to about ten seconds; Resume starts a new bounded test rather than continuing a previous stream; and the UI obtains informed consent before testing because M-Lab publishes measurements with the user's public IP address. M-Lab NDT7 is the production protocol for T-005. Do not fall back silently to another public provider if M-Lab is unavailable.

| Candidate | Transfer and modes | Service/data/operational constraints | Assessment |
| --- | --- | --- | --- |
| M-Lab NDT7 | Open WebSocket/TLS protocol; each direction is a single TCP stream carrying binary transfer data, with download and upload endpoints. The server normally ends each direction within about ten seconds and may end earlier. | Nearest-server discovery uses M-Lab Locate; integrations must handle redirects, no-capacity responses and server changes. Interactive use is limited to 40 tests/day; software integrations are recommended to stay at 4/device/day. M-Lab publishes measurement results with public client IP and timestamp; informed user consent is required. Locate offers higher-priority access to registered integrations. M-Lab documents a best-effort business-hours SLO, not a 24/7 SLA. Official JS and Go clients use Apache-2.0; a Rust client and its dependencies would need separate license review. | Selected for T-005, with bounded runs and informed consent. |
| Cloudflare Speed Test | Cloudflare publishes an MIT-licensed JavaScript measurement engine and `/__down` and `/__up` endpoints. Its default methodology ramps through repeated, fixed-size HTTP request sets and finishes after configured request sets; it is not one indefinite transfer stream. | Cloudflare's page says a test can consume up to 200 MB. It receives the connecting IP, estimates city/country and ISP ASN, truncates the IP for this test, and shares anonymized measurements with partners. Public documentation describes the browser tool, not an SLA or quota contract for a native third-party client. | Viable finite browser-style benchmark, but does not meet the current unbounded test contract; using its endpoints directly would require explicit service approval and a native methodology review. |
| Self-hosted LibreSpeed | Provides download and upload tests with configurable test behavior; the maintained project describes its browser client and supports multiple backend choices. | The project is LGPL-3.0-or-later. NetWatcher would own deployment, bandwidth and server costs, geographic placement, maintenance, abuse controls, privacy terms and availability. It is software to host, not a ready public provider. | Gives control over data and policy, but creates a service-operations scope absent from this POC. |

T-005 contract: run one user-initiated direction at a time; use the Locate-selected NDT7 endpoint and one WebSocket/TLS stream; count only application-level binary payload bytes (excluding protocol overhead); calculate live throughput over the existing five-second rolling window; close the socket on Stop; and label Resume as a new bounded run rather than continuation of the old stream. Baseline and loaded latency remain separate ICMP measurements and must be labelled as such. Baseline is the mean of three successful probes before connection; loaded is the mean of successful probes at approximately one-second cadence during transfer, with failures omitted and no successes represented as unavailable. Each direction ends when M-Lab closes the stream, normally within about ten seconds, or the user stops it. The app must handle Locate no-capacity/redirect responses and server rejection without tight retries, and fail gracefully when the best-effort service is unavailable. The test starts only on explicit user action; do not add scheduling or unattended runs.

The provider decision is resolved. T-005 uses a narrow mockable provider interface, application-level byte counts, bounded samples, and stop/error handling without retaining transfer payloads. Its selected dependency versions and features are recorded in section 2. HTTP Locate uses rustls with the Windows platform verifier; NDT7 WebSockets use Schannel via `native-tls` because the selected M-Lab endpoint requests TLS renegotiation.

Research checked 2026-11-19. Primary references: [NDT7 protocol](https://github.com/m-lab/ndt-server/blob/main/spec/ndt7-protocol.md), [M-Lab rate limits](https://www.measurementlab.net/kb/test-rate-limits/), [M-Lab developer guidance and availability SLO](https://www.measurementlab.net/develop/), [M-Lab AUP](https://www.measurementlab.net/aup/), [M-Lab privacy policy](https://www.measurementlab.net/privacy/), [M-Lab NDT dataset](https://www.measurementlab.net/data/ndt/), [official M-Lab Go client and Apache-2.0 license](https://github.com/m-lab/ndt7-client-go), [Cloudflare speed-test engine and methodology](https://github.com/cloudflare/speedtest), [Cloudflare MIT license](https://github.com/cloudflare/speedtest/blob/main/LICENSE), [Cloudflare speed-test privacy disclosure](https://speed.cloudflare.com/), [Cloudflare test overview](https://speed.cloudflare.com/about), and [LibreSpeed source and LGPL-3.0-or-later license](https://github.com/librespeed/speedtest).

### D-03: DNS transport and system resolver behavior (T-006) — resolved

T-006 uses Hickory Resolver 0.26.3 with the `system-config` and `tokio` features. The system/ISP row reads the configured server list from the Windows registry and sends DNS queries directly to those addresses. It does not call the Windows DNS Client API and therefore does not promise to reproduce NRPT, VPN split-DNS, or Windows-managed DoH policies. The UI labels it `Windows configured DNS` and discloses this limitation.

Google Public DNS uses `8.8.8.8` and `8.8.4.4`; Cloudflare uses `1.1.1.1` and `1.0.0.1`; Quad9 uses `9.9.9.9` and `149.112.112.112`. Each named resolver is configured for plaintext DNS over UDP/TCP on port 53. Hickory handles standard DNS UDP response truncation by retrying over TCP; no silent switch to DoH/DoT or another provider is performed. The UI says queries are unencrypted and may be blocked by the local network.

The custom resolver accepts one IPv4 or IPv6 literal only, uses port 53, and rejects unspecified/multicast addresses. It does not resolve a user-supplied resolver hostname, preventing recursive dependency on the feature being tested. Each resolver is queried independently with a four-second resolver timeout and one retry; cancellation stops all in-flight queries. Response timing includes resolver work and local scheduling, and a newly built resolver per request avoids stale cache results.

This choice favors comparable direct plaintext queries and a small dependency feature set. It does not claim equivalent behavior to the Windows DNS Client for policy-routed or encrypted system queries. Primary references: [Hickory system resolver configuration](https://docs.rs/hickory-resolver/0.26.3/hickory_resolver/struct.TokioResolver.html), [Google Public DNS addresses](https://developers.google.com/speed/public-dns/docs/using), [Cloudflare resolver addresses](https://developers.cloudflare.com/1.1.1.1/infrastructure/network-operators/), and [Quad9 service addresses](https://docs.quad9.net/services/).

### D-04: Per-process traffic accounting (T-008)

Compare ETW and Windows Filtering Platform for byte attribution, permissions/admin requirements, lifecycle behavior, packaging, and testability. Select one only after a small documented spike. If reliable per-process attribution is not feasible for the first release, ship connection metadata as a separately labelled capability and do not fabricate byte totals.

T-007 uses `GetExtendedTcpTable` with owner-PID tables for IPv4 and IPv6, and `GetExtendedUdpTable` with owner-PID tables for both families. It retries up to four times when the API reports `ERROR_INSUFFICIENT_BUFFER` or table growth, parses network-order ports and IPv6 scope IDs, and limits each returned table to 10,000 rows. Process names are looked up separately with `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` and `QueryFullProcessImageNameW`; failure keeps the PID and endpoint row with an unavailable-name label. Refresh is user initiated, runs on a blocking worker, and reports the snapshot stale after 30 seconds. IP Helper connection enumeration supplies no byte counters. See Microsoft's [GetExtendedTcpTable](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getextendedtcptable), [GetExtendedUdpTable](https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getextendedudptable), [TCP IPv6 owner-PID row](https://learn.microsoft.com/en-us/windows/win32/api/tcpmib/ns-tcpmib-mib_tcp6row_owner_pid), [process access rights](https://learn.microsoft.com/en-us/windows/win32/procthread/process-security-and-access-rights), and [QueryFullProcessImageNameW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-queryfullprocessimagenamew) references.

### D-05: User settings persistence

Default for the first release: target lists and simple view state are session-only. Revisit only if users need settings to survive restart; do not introduce a database as a shortcut.

## 4. Dependency policy

- Commit `Cargo.lock` for the desktop application so local builds and CI resolve the same dependency graph.
- Add dependencies with the smallest required feature set and a clear owning module.
- Check Windows 10/11 compatibility, maintenance state, licensing, transitive build tools, and binary/runtime impact before adding a dependency.
- Prefer existing Rust/platform APIs when they are clear and maintainable; do not wrap a large dependency in a home-grown abstraction without a concrete reason.
- Document a dependency that materially changes startup, permissions, data handling, or the CI runner requirements.
