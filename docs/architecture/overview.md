# Application architecture

## 1. Architectural goals

Use one Rust crate with clear internal modules. Avoid a separate Cargo crate for each feature until a concrete reuse or build-boundary need appears. Keep the application responsive, isolate feature failures, and make operating-system integration replaceable/testable behind narrow interfaces.

The first repository task is only a compilable scaffold. T-002 adds the application shell and shared feature identity/status models. The timestamped measurement envelope and bounded event transport are introduced with the first real engine in T-003, avoiding unused workers/channels in an otherwise idle app.

## 2. Target module layout

The layout below is the intended direction, not a requirement to create empty files prematurely. T-001 establishes a minimal skeleton; each task adds modules when it owns them.

```text
src/
  main.rs
  app.rs
  ui/
    mod.rs
    navigation.rs
    dashboard.rs
    feature_page.rs
    components/
      mod.rs
      charts.rs
  features/
    mod.rs
    ping/
      mod.rs
      engine.rs
      models.rs
      view.rs
    speedtest/
      mod.rs
      engine.rs
      download.rs
      upload.rs
      models.rs
      view.rs
    dns/
      mod.rs
      resolver.rs
      records.rs
      view.rs
    traffic/
      mod.rs
      connections.rs
      processes.rs
      counters.rs
      view.rs
  platform/
    mod.rs
    windows/
      mod.rs
      network.rs
      processes.rs
      traffic.rs
  shared/
    mod.rs
    events.rs
    models.rs
    errors.rs
```

Responsibilities:

- `main.rs`: process entry point and runtime startup only.
- `app.rs`: owns application state and composes navigation, feature views, and shared event delivery.
- `ui/`: rendering, input, navigation, and display formatting. It does not issue network probes, perform HTTP transfers, query DNS, or call blocking Windows APIs directly.
- `features/<name>/`: one feature's models, engine orchestration, and presentation adapter. Feature modules do not reach into another feature's private state.
- `platform/windows/`: Windows-specific API calls and conversions. Keep raw OS handles/types out of UI-facing models where practical.
- `shared/`: small cross-feature message, error, and presentation-safe model types. Do not turn it into a catch-all business-logic module.

## 3. Runtime and data flow

```mermaid
flowchart LR
    UI[UI and App State] -->|commands / configuration| Feature[Feature Controller]
    Feature -->|start, stop, update| Engine[Feature Engine]
    Engine -->|OS-specific operation| Platform[Windows Adapter]
    Platform --> Engine
    Engine -->|timestamped results / state / errors| Events[Shared Event Channel]
    Events --> UI
```

- Each feature owns its measurement engine and lifecycle. The UI sends commands and renders received state; it never waits synchronously for a measurement.
- Use asynchronous tasks or dedicated workers only where the operation warrants them. Do not introduce a global async runtime merely to support empty scaffold modules.
- Deliver measurements, status changes, and errors through bounded or otherwise back-pressured channels. A producer must not accumulate unlimited UI events when rendering is slow.
- Attach timestamps and an explicit state to samples. The UI can then mark a result stale instead of presenting old data as live.
- A feature must provide an explicit stop/cancel path. Closing a view or stopping a test must not block the UI while work is being joined.
- Errors are scoped to the owning feature/target. One failed host or resolver must not terminate another target's work.

T-003 implements this contract with a feature-owned Tokio runtime created when monitoring starts, one async worker per target, and a bounded event channel of 256 items. Workers await channel capacity and select cancellation while waiting for the next probe, resolving a target, or publishing an event, so a slow UI applies back-pressure without an unbounded queue. Each target has at most one outstanding probe; an in-flight ICMP request is allowed to finish within its one-second timeout before its worker stops. Events carry wall-clock occurrence time and a monotonic instant; the former supports display and the latter supports stale checks. Hostname resolution runs on Tokio's blocking pool and may complete independently after its monitoring worker is cancelled. The UI drains available events without waiting.

## 4. State and memory

- Persist no measurement history in the first planned release.
- Store graph samples and rolling statistics in bounded in-memory buffers. Define limits per feature when its task fixes sample cadence and display window.
- Keep target lists and simple view state in memory for the initial release unless a later approved task defines settings persistence.
- T-003 limits Ping Monitor to 16 session targets and retains at most 60 outcomes per target.
- T-005 gives Speed Test a feature-owned Tokio runtime, a bounded 64-event channel, one cancellable session at a time, and a mockable provider interface. The M-Lab adapter performs Locate and a single NDT7 WebSocket/TLS stream off the UI thread. It retains at most 64 throughput and loaded-latency samples, counts binary application payload without keeping transfer buffers, and stops the loaded ICMP worker when the stream ends or is cancelled.
- T-005 samples aggregate binary byte totals every 200 ms and calculates throughput from the five-second rolling window. It measures baseline latency with three ICMP probes to the selected server and loaded latency at approximately one-second intervals. Consent is required before the engine can make a Locate request.
- T-006 runs one bounded asynchronous request per selected DNS resolver over a feature-owned Tokio runtime and bounded event channel. Hickory reads Windows-configured DNS server addresses from the registry for the system row; named and custom resolvers have separate server configurations. Each completed result carries elapsed time, record data, and an explicit success/no-data/NXDOMAIN/timeout/error state. Stop cancels in-flight queries; no result history is persisted.
- T-007 runs a user-requested Windows IP Helper snapshot and PID image-name lookup on Tokio's blocking pool, outside the UI thread. The runtime publishes one bounded snapshot event; cancellation stops publication while an already-running Windows API call may finish in the background. Each family/protocol table is capped at 10,000 entries, partial table failures are exposed, and snapshots become stale after 30 seconds. No connection history or byte totals are retained.
- Do not retain response bodies or transferred test payloads beyond what is needed to count bytes and update the rolling rate.

T-009's source review confirms the current explicit bounds: Ping has at most 16 targets with 60 outcomes each and a 256-event channel; Speed Test allows one session of at most 13 seconds, retains at most 64 rate and latency samples, and uses a 64-event channel; DNS queries at most the five available resolvers with a 16-event channel; Traffic Analyzer performs one user-requested refresh at a time with a two-event channel and 10,000 rows per IP Helper table. The app polls each module and requests a 100 ms repaint while work is active. No feature starts recurring network activity on its own. These are code-level bounds, not measured idle/loaded resource results; a sustained GUI session is still required for release validation.

## 5. Windows integration

- Windows is the product target; Windows-specific behavior belongs behind `platform/windows/` adapters.
- T-003 uses the `ping-async` adapter for IPv4/IPv6 ICMP requests and Windows IP Helper route lookup for the default gateway. Hostname resolution and route discovery run off the UI thread.
- Document API limitations, permissions, and failure mappings at the adapter boundary.
- Process names can be unavailable because a process exits during enumeration or access is denied. Preserve the PID/connection row where possible and expose an unavailable-name state.
- Traffic enumeration and per-process byte accounting are separate adapters and separate acceptance criteria.
- Avoid shelling out to `ping`, `netstat`, or other command-line utilities as the primary engine unless a task records a specific compatibility reason and tests the parsing/failure behavior.

## 6. UI behavior

- Keep the main window responsive while every engine is idle, running, stopping, timing out, or failing.
- Show module-level status (`Ready`, `Running`, `Stopping`, `Error`, as appropriate) and per-target result state.
- Do not use example values in production views. A preview/mock view must be visibly labelled as sample data.
- Use a shared chart presentation component only after at least one real feature needs it; do not introduce abstraction for hypothetical future chart types.

## 7. Failure boundaries

Each feature should convert OS/network/library failures into a feature-owned error state with enough context for the UI and logs. Avoid panics for expected conditions such as timeouts, missing interfaces, inaccessible process metadata, malformed user input, or remote-service errors. A fatal application startup error may stop the process; an analyzer error should not.
