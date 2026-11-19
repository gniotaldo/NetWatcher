# NetWatcher documentation

This directory is the tracked source of truth for the product plan and the instructions agents need to implement it. Read this index first, then follow the task-specific reading list.

## Current status

T-001 through T-008 are merged. T-004 approved M-Lab NDT7 as the Speed Test contract; T-005 implements bounded Download and Upload sessions with explicit consent. T-006 implements DNS record comparison through Windows-configured, public, and custom resolvers. T-007 implements Windows TCP/UDP endpoint snapshots with process metadata. T-008 deferred per-process byte attribution for this release because its required elevated ETW validation was unavailable. T-009 stabilization is in progress; Traffic Analyzer remains endpoint-only.

## Reading order

1. [`product/requirements.md`](product/requirements.md) — goals, full feature requirements, non-goals, and acceptance principles.
2. [`architecture/overview.md`](architecture/overview.md) — application boundaries, module layout, data flow, lifecycle, and platform responsibilities.
3. [`architecture/technology.md`](architecture/technology.md) — selected foundations, candidates to add only when needed, and decisions that require a discovery task.
4. [`plans/roadmap.md`](plans/roadmap.md) — phases, dependencies, milestones, and current sequencing.
5. [`plans/task-breakdown.md`](plans/task-breakdown.md) — step-by-step task scopes, deliverables, acceptance criteria, and validation.
6. [`standards/agent-workflow.md`](standards/agent-workflow.md), [`standards/engineering.md`](standards/engineering.md), and [`standards/ci-security.md`](standards/ci-security.md) — task intake, branches/PRs, code and commit rules, CI, and security.
7. [`templates/local-task.md`](templates/local-task.md) — template copied to the ignored active task file for a particular work branch.

## Documentation map

| Area | Source of truth | What belongs there |
| --- | --- | --- |
| Product behavior | `product/requirements.md` | User-facing capabilities, module scope, constraints, and non-goals |
| Technical boundaries | `architecture/overview.md` | Crate/module boundaries, ownership, events, cancellation, and platform APIs |
| Dependency choices | `architecture/technology.md` | Selected baseline, deferred candidates, compatibility and research gates |
| Project sequence | `plans/roadmap.md` | Milestones and dependency order |
| Executable work plan | `plans/task-breakdown.md` | Stable, tracked task specifications and acceptance criteria |
| Agent/team process | `standards/agent-workflow.md` | Local issues, branches, PR ownership, and task completion |
| Code and commits | `standards/engineering.md` | Language, style, tests, dependency policy, and commit prefixes |
| CI and secrets | `standards/ci-security.md` | GitHub Actions trigger/quality contract and secret handling |
| Active local work order | `.local/tasks/active.md` | Per-checkout execution instructions; intentionally not tracked |

## Keeping documentation current

- Tracked requirements, roadmap, architecture, and task specifications must not be replaced by local ignored task files.
- An implementation task that changes user-visible behavior, data flow, a dependency decision, or acceptance criteria updates the corresponding tracked document in the same PR.
- Record unresolved choices in `architecture/technology.md` or the relevant task as an explicit decision gate. Do not silently turn a candidate dependency or external service into a product commitment.
- English is the canonical language. Add Polish translations as separate `.pl.md` files only when requested; do not mix languages in a single source document.
