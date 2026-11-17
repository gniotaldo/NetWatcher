# Engineering and repository rules

## 1. Language and naming

- English is the canonical language for code, identifiers, comments, user-facing strings in the initial release, documentation, local task files, commit messages, and PR descriptions.
- If a Polish translation is later requested, add separate `.pl.md` files alongside the English source. Do not mix two languages in one document or replace the English original.
- Use Rust naming conventions: `snake_case` for modules/functions/variables, `UpperCamelCase` for types/traits, and clear domain names such as `PingSample` or `ResolverResult`.
- Keep user-visible units explicit (`ms`, `Mbps`, bytes) and centralize formatting where it must be consistent.

## 2. Architecture rules

- Keep the initial application in one Cargo crate with modules by responsibility. Do not create a workspace or per-feature crates without a reviewed architecture task.
- UI code renders state and sends commands. It does not perform blocking networking, DNS calls, process enumeration, or transfer loops.
- Engines own the lifecycle of their work and provide cancellation. Windows-specific API calls stay behind `platform/windows` adapters.
- Keep shared models small. A feature owns its business rules and errors; the shared module is for genuinely cross-cutting types only.
- Do not introduce database/history/scheduling/configuration systems in response to a local implementation convenience.
- Keep sample/chart/event memory bounded. Never buffer an entire speed-test transfer.
- Expected failures use explicit `Result`/state paths. Do not use panics for user input, network failures, timeouts, process exits, or permission errors.
- Do not log credentials, full transferred payloads, or sensitive user data. Avoid high-volume per-sample logs at normal log levels.

## 3. Dependencies

- Add a dependency only in the task that needs it, with a documented purpose and the smallest practical feature set.
- Review Windows 10/11 support, maintenance, license, transitive build requirements, binary size, and data/permission effects.
- Commit `Cargo.lock` for the desktop binary; use `--locked` in CI.
- Do not add all candidates from `architecture/technology.md` in the scaffold task.
- Do not embed API keys, service tokens, or credentials in source, examples, screenshots, fixtures, logs, or local task files.

## 4. Tests and validation

- Every calculation, parser, state transition, validation rule, and error mapping should have deterministic unit tests.
- Isolate live internet/services behind adapters. Unit and CI tests must not rely on public network latency, speed, resolver availability, or a third-party test endpoint.
- Add Windows integration coverage for OS adapters where practical; document manual Windows 10/11 checks for APIs that cannot run in a portable CI fixture.
- Test timeout, cancellation, partial data, permission failure, process exit, and malformed input paths—not only the success case.
- Use formatting and locked Cargo checks required in `standards/ci-security.md`.
- Avoid tests asserting timing thresholds or pixel-perfect GUI output unless the task has a stable harness and a product reason.

## 5. Commit messages

Use the format `type(scope): imperative summary`, in English, with a concise scope:

```text
feat(ping): add concurrent host probes
feat(speedtest): calculate rolling transfer rate
fix(gui): keep navigation responsive during shutdown
docs(agents): define local task workflow
test(dns): cover timeout result mapping
ci(security): scan all branches with gitleaks
refactor(traffic): isolate Windows table conversion
perf(ping): bound retained samples
chore(project): add initial Rust scaffold
```

Allowed types: `feat`, `fix`, `refactor`, `perf`, `test`, `docs`, `ci`, `build`, `chore`. Use feature scopes `ping`, `speedtest`, `dns`, `traffic`, `gui`, `windows`, `shared`, `project`, `agents`, or `security` as applicable. A commit should describe one coherent change; do not use a vague `update`/`misc` message. The initial workflow documents this convention without adding a commit-message enforcement dependency.

## 6. Documentation changes

- When behavior, architecture, dependency choices, supported platform assumptions, or acceptance criteria change, update the relevant tracked document in the same PR.
- Update the roadmap/task breakdown when task order or scope changes; do not leave contradictory instructions in the active local task.
- Mark open technical decisions as open. Do not write a candidate library/provider as selected until the corresponding decision task is reviewed.
