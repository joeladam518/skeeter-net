# AGENTS.md

skeeter-net is a Mosquitto 2.0 broker plugin, written in Rust, that lets a web app manage the broker's logins and ACLs.
It checks password logins against the app's `mosquitto_credentials` table and browser tokens (HS256 JWTs) against a
secret in `mosquitto_token_secrets`, enforces each login's ACL, and kicks clients the app has revoked.

## Docs are the spec

Read the one that covers your change first. When code and docs disagree, ask which is wrong. When neither answers a
behavior question, ask. Don't invent behavior.

- `docs/how-it-works.md`: every login, ACL and recheck decision, in order.
- `docs/configuration.md`: the options and their defaults.
- `docs/getting-started.md`: the setup steps. Its commands are tested by running them, so rerun any you change.
- `docs/table-contract.md` and `docs/tokens-and-acls.md`: **the contract** with the web app. The app implements the
  other side, so this repo can't change it alone (the `change-contract` skill).
- `docs/operations.md`: failure behavior, log lines and known limits.

A change to behavior, an option or a log line updates its doc and `CHANGELOG.md` in the same change.

## Public repo

Everything committed must be safe to publish: no personal details, real deployment facts, secrets, or names of other
projects. The `public-repo` rule has the list. Private context goes in git-ignored `AGENTS.local.md`. Read it when it
exists, and never copy from it into a committed file.

## Commands

Run these in the container (the `container-build` skill). A macOS build proves little.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test                          # unit tests
cargo test some_test_name           # one test
cargo build --release --locked
scripts/check-so.sh <the .so>       # links only glibc, exports only the three mosquitto_plugin_* functions
tests/integration/run.sh            # integration tests, from the host. Add a test name to run one
```

## Working here

- Never run `git commit`, `git push` or `git tag`. Stop after making and verifying the change. The maintainer commits
  and tags.
- Other sessions may be working in this checkout. Don't run `git stash`, `git checkout .` or `git clean`. Revert only
  the files you changed, by path.
- Ask before deleting or weakening a test.
- Check a crate's docs at the version in `Cargo.lock` before using it.
- Read upstream Mosquitto at the targeted version, not from memory (the `upstream-reference` skill).
- Install scripts depend on these names, so renaming one is the maintainer's call: the crate `mosquitto-auth`, the
  library `libmosquitto_auth.so`, and the release assets (the `release` rule).

## Invariants

- **Fail closed.** A database error, a missing secret, bad JSON or a panic denies. Only an unknown username with
  `defer_unknown true`, and an ACL check for a client the plugin has no state for, return `MOSQ_ERR_PLUGIN_DEFER`.
- **No panics cross FFI.** Every `extern "C"` body runs inside `catch_unwind`.
- **Callbacks run on the broker's only thread.** Anything slow stalls every client.
- **Read-only.** The plugin never writes to the database.
- **Never log** a password, a token, a secret or a password hash.

## Agent files

`.agents/` holds the sources: `rules/` (load when you touch matching paths), `skills/` and `agents/`. `.claude/rules`,
`.claude/skills` and `.claude/agents` are symlinks to those folders.

- Skills: `container-build`, `integration-tests`, `upstream-reference`, `add-plugin-option`, `change-contract`,
  `release-check`.
- Agents (read-only reviewers): `ffi-safety-reviewer` after changing FFI code, `fail-closed-reviewer` after changing
  auth, ACL, tick or store code, and `public-safety-reviewer` before anything is committed.
