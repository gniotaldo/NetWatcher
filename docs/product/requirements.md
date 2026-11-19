# Product requirements

## 1. Product goal

NetWatcher is a fast, responsive native desktop application for inspecting network quality and activity on Windows 10 and Windows 11. It is written in Rust and has no browser-based interface or Electron runtime.

The product should show current information with low system overhead. Its functional modules are independent from one another but share a small application core. A failure in one analyzer must not take down the others or freeze the interface.

## 2. Product principles

- Prefer current measurements over long-term historical reporting.
- Keep charts and rolling measurement data in bounded memory. Do not introduce a database for the planned first release.
- Keep configuration small. Do not add scheduling or background automation unless a later product decision explicitly approves it.
- Do not show sample or synthetic values as live measurements. Mock data may appear only in an explicitly labelled design/demo context.
- A stopped or failed analyzer must have a visible state; do not leave stale values looking current.
- Show timeouts and errors as states, not as zero latency or zero traffic.
- Do not claim capabilities that the selected Windows API cannot provide. In particular, connection tables are not per-process byte counters.

## 3. Target and interface

- OS: Windows 10/11 desktop.
- Implementation language: Rust.
- UI: native desktop UI. The POC proposes `egui` with `eframe`; see the technology document and T-002.
- Navigation: one main window with a side navigation area and a dashboard/overview.
- Until a feature is implemented, the dashboard and its page must show it as `Planned`; after implementation, an idle engine may show `Ready`.
- The supplied dashboard mock is visual guidance only. Its example readings must not be presented as measured data.

## 4. Planned modules

### 4.1 Ping Monitor — MVP

Monitor several IP addresses or domain names at the same time.

Required behavior:

- Include initial targets for the local router, Cloudflare `1.1.1.1`, and Google `8.8.8.8`. Router discovery and failure behavior must be specified by T-003; do not silently substitute an unrelated host.
- Allow a user to add and remove monitored targets during a session.
- Show current RTT, minimum RTT, maximum RTT, average RTT, jitter, and packet loss.
- Maintain a live RTT graph with a bounded in-memory sample window.
- Show timeouts distinctly and keep unavailable values unavailable rather than converting them to zero.
- Support concurrent targets without making the UI wait for probes.
- Keep the initial configuration and sample window in memory. There is no measurement database in the planned scope.

T-003 must define and test the calculation window and jitter formula before presenting the metrics as authoritative. These calculations must be consistent across the cards and chart.

T-003 measurement semantics:

- Start probes at a nominal one-second interval per target. Allow at most one outstanding probe per target; skip a missed interval instead of queuing probes.
- Use a one-second ICMP reply timeout.
- Retain the last 60 completed probe outcomes per target (approximately one minute at the nominal cadence). This fixed sample count bounds metric and chart memory.
- Calculate current RTT from the latest outcome only when it succeeded. Calculate minimum, maximum, and arithmetic mean from successful RTTs in the retained window. If there are no successful RTTs, show these values as unavailable.
- Calculate jitter as the arithmetic mean of absolute RTT differences for adjacent outcomes in the retained window when both outcomes succeeded. A timeout, unreachable result, or error breaks the pair; fewer than two adjacent successes means jitter is unavailable.
- Calculate packet loss as `(timeouts + unreachable outcomes) / (successes + timeouts + unreachable outcomes)` in the retained window. Exclude local send/setup errors from the denominator and show them as errors.
- Show a timeout or unreachable result in place of current RTT after a failed probe; never carry an earlier successful RTT forward as current. Rolling summaries and the graph may retain earlier successes until they leave the outcome window. Mark a successful result stale if no newer outcome arrives within three nominal intervals.
- Probe a hostname's first address returned by the Windows system resolver for the session. Do not silently switch to another address after a failure.
- Include a `Default gateway` target discovered from the best IPv4 route to `1.1.1.1`. If route lookup fails or yields no next hop, show that target as unavailable and continue with the other targets; never substitute another host.
- Limit the session to 16 targets. Keep target definitions and the last 60 outcomes in memory only.

### 4.2 Speed Test — MVP

Provide Download and Upload modes. Each user-initiated direction remains active until the user stops it, an error occurs, or the provider ends the bounded measurement (normally within about ten seconds).

Required behavior:

- Continuously transfer data and show current throughput calculated over a configurable rolling window. The initial window default is five seconds.
- Display a live throughput graph and the total number of bytes transferred.
- Allow the user to stop a test. Resume starts a new bounded test session; it does not continue the previous provider stream. Provide clear start/stop behavior for both directions.
- Measure baseline latency before transfer and latency while transfer is active, labelled separately for download and upload.
- Keep only the rolling data required for the graph and rate calculation; no historical database.
- Use an endpoint/protocol designed for sustained transfers. Repeatedly fetching small files must not be described as a continuous speed test.

M-Lab NDT7 is the approved service contract for T-005. The owner approved bounded tests (normally up to ten seconds per direction), treating Resume as a new test session, and an informed-consent step before connecting because M-Lab publishes measurement data with the user's public IP. Tests are explicitly user-initiated; no scheduled or unattended measurements are allowed. M-Lab may return no capacity or end a test early; the UI must show these states and must not silently switch providers. See D-02 in `architecture/technology.md` for the comparison, service limits, and source links.

T-005 measurement details: throughput uses application-level binary payload bytes only, excluding WebSocket/TLS overhead, over the latest five-second sample window; the displayed total counts all application payload bytes transferred in the current session. Baseline latency is the arithmetic mean of successful ICMP replies from three probes to the selected test server before opening the transfer. Loaded latency is the arithmetic mean of successful ICMP replies sent approximately once per second during transfer. Failed probes are omitted; if none succeed, latency is unavailable rather than zero. The graph and latency sample buffers are bounded in memory, and transfer payloads are not retained after counting.

### 4.3 DNS Analyzer

Query a user-specified domain through multiple DNS resolvers and compare the results.

Required behavior:

- Offer system/ISP DNS, Google DNS, Cloudflare DNS, Quad9, and a user-supplied resolver.
- Support queries for A, AAAA, CNAME, MX, NS, and TXT records.
- Display returned records, resolver response time, and a clear success, error, or timeout state.
- Compare whether the requested domain resolves through each selected resolver.
- Keep queries independent so a timeout from one resolver does not block other results.

T-006 defines how the system resolver is represented on Windows and how DNS-over-UDP/TCP or encrypted resolver transports are handled. Do not imply encrypted DNS support unless implemented and tested.

T-006 uses Windows-configured DNS server addresses read from the system configuration. Queries to Windows-configured, public, and custom servers use plaintext DNS over UDP/TCP port 53; TCP is used for DNS responses that require it. DNS-over-HTTPS and DNS-over-TLS are not implemented. The system row does not claim to apply Windows NRPT, VPN split-DNS, or Windows-managed encrypted DNS policies.

### 4.4 Traffic Analyzer

Show active TCP connections and UDP endpoints with process attribution where Windows exposes it.

Required behavior:

- Display local and remote addresses and ports; show TCP connection state where applicable.
- Display owning process PID and process name when available. Handle inaccessible/exited processes without failing the whole view.
- Filter by process name, IP address, and port. Support sorting by process and connection count.
- Refresh data without blocking the UI and make refresh/stale/error states visible.
- Treat per-process upload/download byte counters as a separate capability from connection enumeration.

Windows IP Helper connection tables can provide connection information but do not provide reliable per-process byte totals. Per-process transfer accounting requires a separately designed ETW or Windows Filtering Platform integration. T-008 deferred that capability for this release because elevated validation was unavailable; do not infer byte counts from connection rows. Any future attempt requires controlled Windows validation and a separate product decision.

T-007 presents a point-in-time snapshot from Windows IP Helper, with manual refresh. Data becomes visibly stale after 30 seconds without another refresh. Process names come from limited-information process image queries and may be unavailable when a process exits or access is denied. Partial table failures are shown alongside rows from tables that were read successfully.

## 5. Explicit non-goals for the planned release

- Wi-Fi Inspector.
- Traceroute.
- Long-term measurement history or a local database.
- Automatic schedules or unattended recurring tests.
- Router integrations.
- A separate Gaming Monitor.
- A web application or Electron shell.
- Per-process bandwidth claims based only on IP Helper connection tables.

## 6. Product acceptance principles

- Values must identify their units and their measurement state.
- Rolling metrics must use bounded memory and have documented calculation semantics.
- A blocked endpoint, DNS resolver, host, or Windows API must not freeze unrelated modules or the UI.
- Failure, permission denial, timeout, unsupported capability, and idle states must be distinguishable.
- Feature acceptance tests are defined in the task breakdown and refined in each implementation task before code is written.
