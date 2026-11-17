# CI, secret scanning, and repository security

## 1. GitHub Actions contract

The first scaffold task adds a workflow under `.github/workflows/` with these triggers:

- `push` for every branch, without a branch-name allowlist.
- `pull_request` targeting `main`, including newly opened and updated PRs.

GitHub's standard `pull_request` activity types include opened, synchronize, and reopened; the workflow must not accidentally filter out the initial PR or later pushes. See [GitHub Actions events](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows).

### Required jobs

1. **Secrets:** run Gitleaks against the repository history/change set. Check out full history (`fetch-depth: 0`) so removed secrets in earlier commits are not missed. A finding fails the job and must be handled by removing/rotating the secret, not by exposing it in a log or adding a broad ignore.
2. **Rust checks:** use stable Rust on a Windows GitHub-hosted runner and run:
   - `cargo fmt --all -- --check`
   - `cargo check --locked`
   - `cargo test --locked`

Add only checks that the project can maintain reliably. Do not make public-network availability or a fixed Ping/Speed Test result a CI requirement. Feature tasks add deterministic tests using controlled adapters.

### Action/runtime policy

- At the time this document was written, the supported baseline is `gitleaks/gitleaks-action@v3` and `actions/checkout@v6`. Gitleaks Action v3 uses Node 24; v2 stopped working on GitHub-hosted runners after Node 20 removal in September 2026. Review supported action releases when updating the workflow. [Official Gitleaks Action release notes](https://github.com/gitleaks/gitleaks-action/releases)
- Use pinned released action versions and review major-version updates; do not use an unreviewed `main`/`master` ref.
- Give workflows the minimum GitHub token permissions. Pass the automatic `GITHUB_TOKEN` to Gitleaks with `contents: read` and `pull-requests: read`; disable automatic PR comments (`GITLEAKS_ENABLE_COMMENTS: "false"`) so the scan does not need PR-write permission. The action documents the token requirement and comment setting. [Gitleaks Action README](https://github.com/gitleaks/gitleaks-action/blob/master/README.md)
- The repository is owned by a personal GitHub account; do not add an organization-only Gitleaks license secret unless account ownership changes and the action requires it.

## 2. Main branch and PR policy

The owner should configure GitHub rules for `main` after the first CI workflow is available:

- Require changes to arrive through a PR; disallow force pushes and routine direct pushes.
- Require passing Gitleaks and Rust checks before merge.
- Require owner review before merge. Once `.github/CODEOWNERS` is present on `main`, require code-owner review if the repository plan/settings support it.
- On the bootstrap PR, manually request `@gniotaldo` because CODEOWNERS from the PR branch is not used to request a reviewer until it exists on the base branch.

`CODEOWNERS` should identify `@gniotaldo` as the default owner. GitHub automatically requests a code-owner review for changed owned files; requiring that approval to merge is a separate branch/ruleset setting. See [GitHub CODEOWNERS documentation](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/about-code-owners).

## 3. Secret and local-file handling

- `.env`, `.env.*`, and `.local/tasks/` are local-only and Git-ignored. Keep a safe `.env.example` only if a future feature truly needs documented variables.
- Verify ignored status before staging local files. Never use `git add -f` for a task file or secret.
- If a credential is exposed, treat it as compromised: revoke/rotate it and notify the owner. Deleting the line in a later commit does not make the credential safe.
- Do not paste secrets into issue text, prompts, PRs, test snapshots, or logs.
- Use least privilege for Windows APIs and GitHub Actions. Document any feature that requires elevation; do not request admin rights for the whole application without a feature-specific need.

## 4. CI evolution

When the project adds a platform dependency or a real feature, update the CI matrix/commands in the owning task and this document. Keep default CI deterministic and reasonably fast. If a GitHub-hosted Windows runner cannot exercise a Windows 10-specific behavior, add a clearly documented manual compatibility check rather than pretending the hosted runner covers it.
