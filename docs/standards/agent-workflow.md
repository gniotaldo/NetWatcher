# Agent and task workflow

## 1. Source of truth

The tracked requirements, architecture, roadmap, and task breakdown under `docs/` define the project. `.local/tasks/active.md` is a per-checkout work order that selects one tracked task and may contain notes specific to the current run. It is intentionally ignored and must not become the only copy of requirements or a project decision.

### Starting work

1. Read root `AGENTS.md` and `docs/README.md`.
2. Read `.local/tasks/active.md`. If it is absent, prepare it from `docs/templates/local-task.md` and the relevant entry in `docs/plans/task-breakdown.md`; do not invent work that is not in the roadmap.
3. Confirm the task ID, acceptance criteria, dependencies, branch name, and base branch (`main`). If a local instruction conflicts with the tracked specification, stop and report the conflict to the owner.
4. Read the linked product/architecture/standards sections before editing.
5. Make changes only for the active task. Keep unrelated cleanup out of the branch.

### Local work order rules

- One active task per working checkout at `.local/tasks/active.md`.
- Keep the file local and ignored. Never force-add it, include it in a commit, or paste secrets into it.
- The task file should identify the tracked task ID (for example `T-003`); detailed durable requirements stay in `docs/plans/task-breakdown.md`.
- If work is paused, leave its local task file and branch intact. When switching tasks, update the file from the next tracked specification after saving any non-sensitive local notes elsewhere.
- Do not create GitHub Issues for this workflow unless the owner later requests an external issue tracker. The local task file is the execution issue; the tracked task breakdown is the shared plan.

## 2. Branch and pull request flow

- Create exactly one branch per task from the latest `origin/main`.
- Use a descriptive type prefix: `chore/project-scaffold`, `feat/ping-monitor`, `fix/gui-refresh`, `docs/architecture`, `ci/github-actions`.
- Do not work directly on `main`, push task work to `main`, or combine unrelated tasks in one branch.
- Open one GitHub Pull Request targeting `main` when acceptance checks are ready. Request review from `@gniotaldo` (the repository owner). The first PR must request the reviewer manually; after CODEOWNERS is merged, GitHub can request the owner automatically.
- Keep a PR focused on one task. If a dependency must be split, land the prerequisite PR first and retarget/rebase the follow-up branch onto the updated `main`.
- Wait for CI and review. Address review feedback on the same branch and let the PR checks rerun.
- Do not merge or close the PR on the owner's behalf unless the active task explicitly authorizes that action.

## 3. Pull request content

Every PR description should include:

- Task ID and a one-paragraph summary.
- Scope delivered and any explicitly deferred acceptance item.
- User-visible or architecture changes, with links to updated docs.
- Commands/checks run and their results. Distinguish local results from GitHub Actions.
- Windows 10/11 manual test notes where required.
- Known limitations, external service assumptions, and follow-up task IDs.
- Confirmation that `.local/tasks/active.md`, `.env`, credentials, and generated build output are not included.

## 4. Completion and reporting

A task is complete only when all acceptance criteria in its tracked task specification are met, required checks pass, documentation is current, and the PR is ready for owner review. The completion report should state the task ID, branch/PR, main changes, validation performed, and any remaining limitation. Never describe an unimplemented roadmap task as complete.
