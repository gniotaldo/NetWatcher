# Project roadmap

## 1. Roadmap outcome

Deliver the complete NetWatcher product in the POC: a native desktop dashboard, Ping Monitor, Speed Test, DNS Analyzer, Traffic Analyzer, then a stabilization/release pass. T-001 through T-008 are merged; T-008 deferred per-process byte counters for this release, so Traffic Analyzer remains endpoint-only. T-009 stabilization is in progress. Roadmap milestones describe the planned product sequence and are not claims that later features are implemented.

## 2. Milestones

| Milestone | Tasks | Outcome |
| --- | --- | --- |
| M0 — Repository foundation | T-001 | Reproducible Rust crate scaffold, agent documentation, local task workflow, GitHub CI and PR conventions; no user-facing functionality |
| M1 — Desktop foundation | T-002 | Native window, navigation, planned module views, shared page/status models; event transport arrives with T-003 |
| M2 — MVP: Ping Monitor | T-003 | Concurrent host monitoring, live RTT/statistics/loss, bounded graph, host add/remove |
| M3 — MVP: Speed Test | T-004, T-005 | Approved sustained-transfer contract, download/upload modes, rolling throughput, transferred bytes, latency measurements |
| M4 — DNS Analyzer | T-006 | Resolver comparison, selected record types, response/error/timeout display |
| M5 — Traffic Analyzer | T-007, T-008 | TCP/UDP connection/process views; per-process byte attribution deferred for this release |
| M6 — Stabilization | T-009 | Performance, resilience, UX/error-state, Windows compatibility, release documentation |

## 3. Dependency order

```mermaid
flowchart TD
    T001[T-001 Repository scaffold] --> T002[T-002 Desktop shell]
    T002 --> T003[T-003 Ping Monitor]
    T002 --> T004[T-004 Speed endpoint decision]
    T004 --> T005[T-005 Speed Test]
    T002 --> T006[T-006 DNS Analyzer]
    T002 --> T007[T-007 Traffic connections]
    T007 --> T008[T-008 Per-process counters decision]
    T003 --> T009[T-009 Stabilization]
    T005 --> T009
    T006 --> T009
    T007 --> T009
```

T-004 is a required decision gate for T-005. T-008 concluded that per-process transfer totals are deferred for this release; T-007 connection/process metadata remains available independently, and T-009 proceeds without counters. Reconsider the counters only through a future task that validates a data source and records a product decision. DNS and traffic work can proceed independently after the shared desktop foundation.

## 4. Scope guardrails

- T-001 is repository and crate setup only. It must not grow into a fake dashboard or placeholder network engine.
- T-002 is the UI/runtime foundation. It may show idle/ready states but no sample readings presented as live.
- Ping and Speed Test are both MVP features; neither is dropped to make the project appear complete sooner.
- Traffic Analyzer endpoint/process views are implemented; byte counters are deferred for this release. T-009 stabilization is underway and release readiness is not complete until its acceptance criteria are met.
- Stabilization is a real milestone after all accepted feature tasks, not a substitute for implementing those features.
- Wi-Fi Inspector, traceroute, persistent history/database, schedules, router integrations, and Gaming Monitor remain out of scope.

## 5. Release gates

1. A task is ready only when its active local task file is prepared from the tracked task specification and its dependencies are satisfied.
2. A task is complete only when its acceptance checks pass on the target platform, relevant documentation is current, and its PR is reviewed by the repository owner.
3. No feature should be labelled live/complete while it uses mock data, an unapproved transfer provider, or an unsupported Windows data source.
4. Final release readiness includes Windows 10/11 smoke testing, failure-path testing, bounded-memory review, and a clear disclosure of any capability deferred by platform/API constraints.
