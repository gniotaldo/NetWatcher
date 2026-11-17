# Pull request template

## Task

- Task ID:
- Branch:

## Summary

<!-- What changed and why? -->

## Acceptance criteria

- [ ] All acceptance criteria for this task are met, or exceptions are listed below.
- [ ] Tracked documentation was updated for behavior/architecture changes.
- [ ] `.local/tasks/active.md`, `.env`, credentials, and build output are not included.

## Validation

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | |
| `cargo check --locked` | |
| `cargo test --locked` | |
| Windows manual checks (if required) | |

## Limitations / follow-up

<!-- List known limitations and follow-up task IDs. -->

## Review

- [ ] Request review from `@gniotaldo`.
