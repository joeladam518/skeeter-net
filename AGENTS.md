# AGENTS.md

skeeter-net is a Mosquitto 2.0 broker plugin, written in Rust, that lets a web app manage the broker's logins and ACLs. It checks
password logins against the app's `mosquitto_credentials` table, checks browser token logins (HS256 JWTs) against a
secret in the app's `mosquitto_token_secrets` table, enforces each login's ACL, and kicks clients the app has revoked.

The plugin, its unit tests and its integration tests are built. There's no release yet.

## This repo will be public

It's private today and will be open-sourced. Everything committed (code, comments, tests, fixtures, docs, commit
messages, and these agent files) must be safe to publish. The `public-repo` rule has the details.

- No personal names, hostnames, domains, server paths, database names, network details or home setup.
- No names, paths or contents of other repos, private or not, beyond a public link the maintainer has approved.
- Private context goes in git-ignored `AGENTS.local.md`. Read it when it exists. Never copy from it into a committed
  file.
- `docs/mvp/` holds the maintainer's private, git-ignored study notes. The rules, skills and reviewers don't apply
  inside it. Anything copied from it into a committed file must meet them.

## The spec

The design spec isn't in this repo yet. It covers behavior, the shared contract, options, tests and releases. Until a
public copy lands in `docs/`, `AGENTS.local.md` says where the maintainer keeps it. Read it before any design or code
change. Without it, ask. Don't work from memory or invent behavior.

The spec's "shared contract" (the table and grants, the ACL rule JSON, the token secret table and `kid`, the token
header and claims) is also implemented by the issuing app. This repo can't change it alone (the `change-contract`
skill). `docs/table-contract.md` is the public copy of the tables part.

The repo is `skeeter-net`. The crate and library keep descriptive names, and install scripts depend on them: the crate
`mosquitto-auth`, the library `libmosquitto_auth.so`, and release assets
`mosquitto-auth-<version>-ubuntu<release>-<arch>.so` plus `SHA256SUMS`. Renaming any of them is the maintainer's call.

## Commands

Run these in the container (the `container-build` skill).

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test                          # unit tests
cargo test some_test_name           # one test
cargo build --release --locked
tests/integration/run.sh            # integration tests, from the host. Add a test name to run one
```

- The `.so` targets Linux. Build and test it in an Ubuntu container with `mosquitto-dev` (the `container-build` skill).
  A macOS build needs `-C link-arg=-undefined -C link-arg=dynamic_lookup` and proves little.
- Integration tests run in docker compose against mariadb:11, mysql:8 and postgres:17, with a Mosquitto 2.0 broker
  that loads the built `.so` (the `integration-tests` skill).
- After a release build, `readelf -d` must list only glibc libraries and `nm -D --defined-only` must show the three
  `mosquitto_plugin_*` exports.

## Working here

- Never run `git commit`, `git push` or `git tag`. Stop after making and verifying the change. The maintainer commits
  and tags.
- Other sessions may be working in this checkout. Don't run `git stash`, `git checkout .` or `git clean`. Revert only
  the files you changed, by path.
- Ask before deleting or weakening a test.
- When the spec doesn't answer a behavior question, ask.
- Check current docs and feature names for a crate at the version in `Cargo.lock` before using it. The spec's crate
  notes were written ahead of time.
- Read upstream Mosquitto at the targeted version, not from memory (the `upstream-reference` skill).

## Invariants

These hold everywhere. The rules in `.agents/rules/` give the details.

- **Fail closed.** A database error, a missing secret, bad JSON or a panic denies. Only an unknown username with
  `defer_unknown true`, and an ACL check for a client the plugin has no state for, return `MOSQ_ERR_PLUGIN_DEFER`.
- **No panics cross FFI.** Every `extern "C"` body runs inside `catch_unwind`.
- **Callbacks run on the broker's only thread.** Anything slow stalls every client.
- **Read-only.** The plugin never writes to the database.
- **Never log** a password, a token, a secret or a password hash.

## Agent files

`.agents/` holds the sources: `rules/` (load when you touch matching paths), `skills/` and `agents/`.
`.claude/rules`, `.claude/skills` and `.claude/agents` are symlinks to those folders.

- Skills: `container-build`, `integration-tests`, `upstream-reference`, `add-plugin-option`, `change-contract`,
  `release-check`.
- Agents (read-only reviewers): `ffi-safety-reviewer` after changing FFI code, `fail-closed-reviewer` after changing
  auth, ACL, tick or store code, and `public-safety-reviewer` before anything is committed.
