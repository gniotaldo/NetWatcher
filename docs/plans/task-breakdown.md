# Stable task specifications

These tracked task specifications are the durable project plan. For each task, create a local execution issue at `.local/tasks/active.md` from `docs/templates/local-task.md`; that active issue is ignored by Git. The local file identifies the task and can add session-specific notes, while this document remains the canonical scope and acceptance source.

Every task uses its own branch and pull request to `main`. Do not start a dependent task until its prerequisite is merged or the task owner explicitly changes the sequence.

---

## T-001 — Repository and Rust scaffold

**Milestone:** M0. **Branch:** `chore/project-scaffold`. **Depends on:** initial empty GitHub repository only.

### Goal

Create a clean, reproducible Rust binary project and repository workflow from the empty repo. This task is deliberately non-functional: no GUI window, networking, monitoring, or feature behavior.

### Steps

1. Add the Rust package manifest for `netwatcher`, select the Rust 2024 edition and stable toolchain policy, and generate/commit `Cargo.lock`.
2. Add a minimal binary entry point that compiles and exits without performing feature work.
3. Add the single-crate source skeleton described in `architecture/overview.md`. Keep feature files empty or limited to module declarations; do not create mock engines or speculative public APIs.
4. Add `.gitignore` rules for Cargo build output, environment secrets, and `.local/tasks/`. Preserve an explicit `.env.example` exception if an example is later needed.
5. Add root `AGENTS.md`, update `README.md`, and add the documentation index, product requirements, architecture/technology notes, roadmap, task breakdown, engineering rules, CI/security rules, and templates.
6. Create GitHub Actions CI for every branch push and PR targeting `main`. Run Gitleaks plus Windows stable Rust formatting/check/test commands. Use locked Cargo commands and full Git history for secret scanning.
7. Add a PR template and `CODEOWNERS` ownership for `@gniotaldo`. Document the GitHub `main` ruleset that requires a PR, passing checks, and review; request the owner manually on the first bootstrap PR because the base branch does not yet contain CODEOWNERS.
8. Verify the active local task file is ignored and never stage it.

### Acceptance criteria

- A fresh clone can run the documented Rust commands with the stable toolchain on Windows.
- `Cargo.toml` and `Cargo.lock` are tracked and `cargo check --locked` / `cargo test --locked` succeed.
- `cargo fmt --all -- --check` succeeds.
- The CI workflow triggers on pushes to any branch and PRs to `main`; both the secret scan and Rust job report status.
- `.local/tasks/active.md`, `.env`, and `target/` are ignored; no secret or local work order is tracked.
- The crate has no GUI or feature dependencies and no user-facing monitoring behavior.
- All tracked documentation and repository instructions are in English and link to one another from `docs/README.md`.

### Validation

Run `cargo fmt --all -- --check`, `cargo check --locked`, and `cargo test --locked` locally on Windows; verify the same checks in GitHub Actions on the PR. Inspect `git status` and `git check-ignore` for local-only paths.

---

## T-002 — Native desktop shell and shared runtime

**Milestone:** M1. **Branch:** `feat/gui-shell`. **Depends on:** T-001.

### Goal

Introduce the native application window, navigation, and shared feature identity/status models without implementing measurement behavior.

### Steps

1. Add `eframe`/`egui` with only the renderer/features needed for the Windows desktop target.
2. Create the app shell with the NetWatcher title, side navigation, and pages for Dashboard, Ping Monitor, Speed Test, DNS Analyzer, and Traffic Analyzer.
3. Show explicit `Planned` placeholders on unimplemented pages; reserve `Ready` for an implemented feature that is currently idle. Do not populate metric cards with fake live readings.
4. Define app navigation state and the shared feature identity/status representation used for `Planned`, `Ready`, `Running`, `Stopping`, and `Error` states.
5. Keep the shell free of idle workers and unused channels. T-003 defines the first timestamped measurement envelope and bounded event transport alongside the first real engine; later features reuse it.
6. Add a shared chart component only if its actual requirements are clear from the Ping/Speed tasks; otherwise defer it until T-003/T-005.
7. Update architecture docs with concrete event/channel and lifecycle decisions as they are implemented by the feature tasks.

### Acceptance criteria

- `cargo run` opens a native NetWatcher window on Windows 10/11.
- Navigation works and all not-yet-implemented modules are visibly idle/ready.
- There are no network calls, sample metrics, or measurement threads.
- UI code only renders and updates local navigation state; it starts no background work and makes no blocking calls.
- Shared status models distinguish planned, ready, running, stopping, and error states.
- Window startup errors are reported cleanly, not hidden behind a panic.

### Validation

Run formatting, locked build/check, and tests. Smoke-test navigation and window close/start behavior on Windows 10 and 11. Add deterministic tests for default page and feature navigation mapping; do not write brittle pixel-only tests for the initial shell.

---

## T-003 — Ping Monitor

**Milestone:** M2. **Branch:** `feat/ping-monitor`. **Depends on:** T-002.

### Goal

Implement concurrent host monitoring, correct rolling statistics, timeout visibility, and a bounded live RTT chart.

### Steps

1. Specify probe cadence (one second), reply timeout (one second), maximum target count (16), retained outcome count (60), jitter/loss formulas, and timeout/stale behavior in the product and technology docs before implementation.
2. Use `ping-async` 1.0.2 and a feature-owned Tokio runtime. Keep ICMP calls behind `platform/windows`; do not parse localized command-line output.
3. Implement one independently cancellable worker per target, a bounded timestamped event transport, and a one-outstanding-probe rule.
4. Add the default gateway, `1.1.1.1`, and `8.8.8.8`. Discover the gateway from the best IPv4 route to `1.1.1.1`; report lookup failure without substituting another target.
5. Add session-level target add/remove controls, ASCII IP/domain validation, case-insensitive hostname duplicate detection, and a clear 16-target limit.
6. Implement current/min/max/average RTT, jitter, packet loss, timeout, unreachable, error, and stale states from the documented outcome window.
7. Render a bounded live RTT chart and clear units/status for each target.
8. Add deterministic calculation/validation tests and adapter tests using controlled probe results; do not require public hosts in CI.

### Acceptance criteria

- Multiple targets probe independently; one timeout does not stop the others or freeze the UI.
- All requested metrics use the documented formulas/window and update consistently.
- A timeout is visually distinct from `0 ms`; stale readings are not presented as current.
- User-added targets can be removed and stop generating probes.
- Graph and rolling samples have explicit memory bounds; no database/history is introduced.
- Stop/close cancels outstanding work promptly.
- The initial gateway and public IP targets are explicit; gateway discovery failure does not silently substitute an unrelated address.
- Target count and retained samples/events are bounded.

### Validation

Unit-test formulas for empty, one-sample, stable, variable-latency, timeout/loss, and full-window cases. Test target validation, cancellation, and independent failures. Smoke-test Windows networking with reachable and unreachable targets; do not make public internet access a deterministic CI prerequisite.

---

## T-004 — Speed Test service/endpoint decision

**Milestone:** M3. **Branch:** `chore/speedtest-provider-research`. **Depends on:** T-002; must finish before T-005.

### Goal

Select a sustained-transfer contract that can support honest Download and Upload modes. This is a discovery task, not a fake speed-test implementation.

### Steps

1. Compare M-Lab NDT7, Cloudflare Speed Test, and self-hosted LibreSpeed for transfer model, both directions, endpoint discovery, duration, rate limits, terms, privacy/data collection, license, and operational availability.
2. Check whether each candidate matches the current no-forced-duration behavior; identify the product changes required by any bounded service.
3. Specify the proposed throughput/byte-counting contract, stop/error behavior, retry policy and result labels at the service boundary.
4. Define the T-005 provider interface so deterministic tests use a local fake and never contact a public endpoint.
5. Record the comparison, operational assumptions, fallback/error behavior, required consent and any product-scope proposal in `architecture/technology.md` and `product/requirements.md`.
6. Present the decision for owner review before T-005 begins. If approval is withheld or no suitable provider is approved, document the blocker and alternatives rather than silently choosing a service.

### Acceptance criteria

- The selected contract supports both required directions and sustained measurement, or the product scope is explicitly revised by the owner.
- Terms, privacy, endpoint availability, and service limits are recorded.
- The design does not claim a continuous test while repeatedly downloading small unrelated files.
- T-005 can test against a local deterministic provider/mock and does not require public internet in CI.
- Any departure from duration, resume, or privacy requirements must have explicit owner approval before T-005.

**Decision recorded 2026-11-19:** The owner approved M-Lab NDT7 for T-005, including server-bounded runs (normally up to about ten seconds per direction), Resume as a new bounded session, and informed consent for public IP publication. See D-02 in `architecture/technology.md`.

### Validation

Review the documented comparison and, if permitted by the selected provider, run a manual protocol spike. No production feature code is required for this task.

---

## T-005 — Speed Test

**Milestone:** M3. **Branch:** `feat/speedtest`. **Depends on:** accepted T-004 decision and T-002.

### Goal

Implement bounded Download/Upload sessions with a rolling rate, live graph, total bytes, stop/resume-as-new-session, and baseline/loaded latency.

### Steps

1. Implement the approved provider adapter behind a feature-owned transfer engine.
2. Implement Download mode and Upload mode as explicit states with start, stop, resume as a new bounded NDT7 session, provider completion, and error transitions.
3. Compute current throughput over a configurable rolling window, initially five seconds; avoid unbounded sample/body retention.
4. Count total transferred bytes and render the live throughput chart.
5. Measure baseline latency before transfer and loaded latency during each direction; label the values and distinguish failed latency probes from zero.
6. Ensure network transfer and latency work cannot block UI input or each other indefinitely.
7. Add bounded retry/backoff only where the selected service contract permits it; make current endpoint and failure state visible.
8. Add deterministic rate/window tests plus fake-provider tests for stop, resume, disconnect, short transfer, and error cases.

### Acceptance criteria

- Download and Upload use the approved sustained-transfer contract.
- User can start and manually stop the active test; Resume starts a new bounded session and resets its totals.
- Rate, transferred bytes, chart, and latency states update without freezing the UI.
- Rate calculations use a rolling window and bounded memory.
- Endpoint/provider failure is visible and does not corrupt the other feature modules.
- M-Lab ends a session (normally within about ten seconds); the client enforces a 13-second safety limit. No historical database or repeated-small-file loop is introduced.

### Validation

Test rate calculations with deterministic byte/time sequences; test fake provider state transitions and cancellation. Manually validate with the chosen service on Windows, recording network/service-dependent variability rather than asserting a fixed speed.


---

## T-006 — DNS Analyzer

**Milestone:** M4. **Branch:** `feat/dns-analyzer`. **Depends on:** T-002.

### Goal

Query selected DNS record types through the system/ISP resolver, Google, Cloudflare, Quad9, and a custom resolver, and compare results.

### Steps

1. Resolve T-006 technology choices for Windows system DNS, public resolver addresses/transports, and custom resolver validation.
2. Build resolver configuration as feature input; keep built-in resolver labels and endpoints separate from user-entered values.
3. Support A, AAAA, CNAME, MX, NS, and TXT query types.
4. Run resolver queries independently and report elapsed time, answer records, NXDOMAIN/other protocol errors, timeout, and transport failures distinctly.
5. Add domain and custom-resolver input validation and useful empty/error states.
6. Render side-by-side comparison, making the query name/type and resolver explicit.
7. Add unit tests for record conversion, error mapping, validation, and timing; isolate live resolver tests from required CI.

### Acceptance criteria

- Each selected resolver returns an independent result and timing/error state.
- All six requested record types are supported and displayed without dropping record data needed by the user.
- Timeout and DNS errors are not shown as successful empty results.
- Custom resolver and query input failures are explained without taking down the UI.
- No unsupported claim of encrypted DNS or system-resolver equivalence is made.

### Validation

Unit-test record mapping and failure cases using controlled responses. Manually compare known domains across resolvers on Windows. Public resolver tests are optional/manual and do not gate every CI run.

**T-006 implementation contract (D-03):** Windows configured DNS reads the configured server addresses and queries them directly; it does not claim Windows DNS Client policy behavior for NRPT, VPN split-DNS, or managed DoH. Google (`8.8.8.8`, `8.8.4.4`), Cloudflare (`1.1.1.1`, `1.0.0.1`), Quad9 (`9.9.9.9`, `149.112.112.112`), and a custom IPv4/IPv6 literal use plaintext UDP/TCP DNS on port 53. DoH/DoT are out of scope. Resolver timeout is four seconds with one retry, and results are independent. See D-03 in `architecture/technology.md` for sources and detail.

---

## T-007 — Traffic Analyzer: connections and processes

**Milestone:** M5. **Branch:** `feat/traffic-connections`. **Depends on:** T-002.

### Goal

Enumerate active TCP connections and UDP endpoints with local/remote addresses and ports, TCP state, PID, and process name where accessible.

### Steps

1. Inspect and document Windows IP Helper table APIs and required buffer/retry behavior.
2. Implement TCP and UDP enumeration behind Windows platform adapters; map OS rows into platform-neutral view models.
3. Resolve PID to process name separately and handle process exit/access denial between enumeration and lookup.
4. Add refresh/update lifecycle that does not block rendering and exposes stale or partial data.
5. Add filters for process name, IP, and port; add sorting by process and connection count.
6. Keep connection state only for TCP; display UDP as endpoint data without inventing a connection state.
7. Clearly label unavailable process metadata and partial API errors.
8. Add tests for row mapping, filtering, sorting, process lookup failures, and concurrent refresh/cancellation.

### Acceptance criteria

- TCP and UDP rows show the requested endpoint details and PID where Windows provides them.
- TCP state is shown only for TCP rows.
- Process name lookup failure does not remove otherwise useful connection data or crash the analyzer.
- Filters/sorting work on the displayed model; refresh keeps UI responsive.
- The module does not claim per-process byte totals based on IP Helper data.

### Validation

Unit-test conversion/filter/sort behavior. Run Windows integration checks with local TCP/UDP activity and processes that exit during refresh. Test access-denied behavior where reproducible.

**T-007 implementation contract:** Enumerate IPv4 and IPv6 with Windows IP Helper owner-PID tables. Retry changing/undersized buffers up to four times; each family/protocol table is limited to 10,000 rows and a rejected/partial table is explained in the UI. Process image lookup uses limited query rights and never removes its endpoint row on failure. Refresh is manual; results become stale after 30 seconds. No byte/bandwidth estimates are derived from these tables. API references and exact behavior are recorded in `architecture/technology.md`.

---

## T-008 — Traffic Analyzer: per-process transfer investigation and implementation

**Milestone:** M5. **Branch:** `feat/traffic-process-counters`. **Depends on:** T-007; discovery decision required before production implementation.

### Goal

Determine whether ETW or Windows Filtering Platform can provide reliable per-process upload/download byte accounting at acceptable privilege and performance cost. Implement only after that decision is documented and approved.

### Steps

1. Create a short ETW vs WFP comparison covering permissions/admin needs, event/filter lifecycle, process attribution, protocol coverage, loss/overhead, packaging, Windows-version behavior, and test feasibility.
2. Prototype one candidate with bounded collection and measure overhead; document permission and failure behavior.
3. Choose an approach only if it meets the product's accuracy and UX requirements. Otherwise mark per-process counters deferred and retain T-007 connection metadata.
4. If approved, implement a separately owned adapter and models for per-process upload/download, total application traffic, and top talkers.
5. Handle PID reuse, process start/exit, counter reset, dropped events, permission loss, and unavailable attribution explicitly.
6. Add tests for aggregation, counter resets, identity changes, and dropped/partial data; add manual Windows validation with controlled process traffic.

### Acceptance criteria

- Every byte total has a documented source, scope, and known limitations.
- Counters are never inferred from connection enumeration alone.
- Missing privileges/data loss is visible and does not appear as zero usage.
- If no reliable approach meets requirements, the task records a clear deferral and the UI does not expose a false capability.

### Validation

Validate aggregation with synthetic event fixtures and measure the selected adapter on Windows. Any performance/privilege requirement is recorded in user-facing docs before enabling the feature by default.

**T-008 investigation and decision (2026-11-19):** ETW TCP/IP and UDP/IP kernel events include PID and size fields, but the required NT Kernel Logger session is administrator-controlled; event loss and payload byte semantics remain unvalidated. WFP ALE exposes application/flow identity at connection setup; per-packet byte accounting at lower layers requires a kernel callout driver. The initial recommendation was a bounded ETW spike, not a production selection. It could not be run in the current medium-integrity session on Windows 11 IoT Enterprise LTSC build 26100: Windows Performance Recorder failed to enable system performance profiling (`0xC5585011`). No controlled traffic, attribution, loss, or overhead measurements were obtained. The owner chose to defer per-process byte counters for this release and proceed to T-009. No approach is selected; T-007 endpoint metadata remains and the UI makes no byte-total claim. Reconsider only in a future task with elevated controlled validation and an explicit product decision. See D-04 in `architecture/technology.md` for sources and the comparison.

---

## T-009 — Stabilization and release readiness

**Milestone:** M6. **Branch:** `chore/stabilization`. **Depends on:** accepted T-001 through T-007, plus T-008 only if its counters are included in the release.

### Goal

Improve performance, resilience, error handling, UX consistency, and Windows release readiness across the implemented modules.

### Steps

1. Profile idle and active resource use on representative Windows 10/11 systems; address measurable bottlenecks rather than speculative optimization.
2. Review task cancellation, app shutdown, channel back-pressure, bounded buffers, and error isolation across all modules.
3. Audit loading/idle/stale/timeout/permission/error states and units across dashboard and feature pages.
4. Test simultaneous Ping and Speed work with DNS/Traffic views, slow endpoints, resolver failures, unreachable hosts, and process churn.
5. Verify that default configuration does not create unbounded traffic, polling, or background activity.
6. Confirm build/release instructions and document any required permissions, service/provider disclosures, and deferred capabilities.
7. Review dependencies, licenses, Cargo.lock, secret scan, and complete Windows 10/11 smoke test checklist.

### Acceptance criteria

- All implemented features pass their unit/integration acceptance checks and CI.
- One feature's timeout/failure does not freeze the app or stop unrelated features.
- Memory buffers remain bounded under extended use; shutdown stops workers cleanly.
- No documented product capability is silently absent or represented by sample data.
- README and docs describe actual release behavior and limitations.

### Validation

Run the full Windows CI suite; complete a manual Windows 10/11 smoke matrix; run a sustained multi-module session; record observed resource use and known limitations. Do not add a CI threshold for unstable public-network latency or throughput.

**T-009 initial audit (2026-11-19):** The bounded capacities and user-initiated network behavior are recorded in `architecture/overview.md`. `cargo metadata --locked` confirms the graph is pinned and identifies crate license expressions; the product package has no license metadata or distribution license, and no installer is defined. The root README and roadmap were corrected to describe implemented features and the T-008 counter deferral. This session has no interactive Windows desktop or Windows 10 machine, so the manual Windows smoke matrix, sustained multi-module session, and idle/loaded resource observations remain outstanding. T-009 is not complete until those release checks are performed and any resulting issues are addressed.
