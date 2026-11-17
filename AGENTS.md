# Instructions for coding agents

These instructions apply to the whole repository.

## Required reading

Before planning or changing code, read:

1. [`docs/README.md`](docs/README.md).
2. The current task at `.local/tasks/active.md`, if present. It is a local-only, Git-ignored work order.
3. The documents linked from the task and the relevant sections of `docs/product/requirements.md`, `docs/architecture/overview.md`, `docs/architecture/technology.md`, `docs/plans/roadmap.md`, and `docs/plans/task-breakdown.md`.
4. [`docs/standards/agent-workflow.md`](docs/standards/agent-workflow.md), [`docs/standards/engineering.md`](docs/standards/engineering.md), and [`docs/standards/ci-security.md`](docs/standards/ci-security.md) when they apply.

If the active local task is missing or conflicts with the tracked roadmap, do not invent a replacement task. Report the conflict and use the tracked roadmap as the scope reference.

## Working rules

- Work only on the active task's scope. Do not pull later roadmap features into an earlier task.
- Preserve the product requirements and architecture decisions in `docs/`. If implementation discovers a necessary change, update the relevant document in the same task and explain the decision in the PR.
- Keep the UI independent from network and operating-system work. Long-running operations must not block the UI.
- Keep data in memory unless a future approved task explicitly introduces persistence. Do not add a database, measurement history, scheduler, or unrelated network utility.
- Write repository content in English. Polish translations, if added later, must be separate `.pl.md` files and must not replace the English source.
- Use one task branch and one pull request per task. Do not commit or push directly to `main`.
- Follow the commit format and validation requirements in `docs/standards/engineering.md` and `docs/standards/ci-security.md`.
- Do not report a task complete until its acceptance criteria and required checks pass. State any check that could not be run and why.

## Local task privacy

`.local/tasks/active.md` is intentionally ignored and must not be added to a commit. The tracked template is `docs/templates/local-task.md`. Durable project requirements and the complete task breakdown stay tracked under `docs/` so another checkout can recover the plan.
