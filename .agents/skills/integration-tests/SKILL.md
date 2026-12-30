---
name: integration-tests
description: Run, add or debug the docker compose integration tests that load the built .so into a real Mosquitto 2.0 broker against MariaDB, MySQL and PostgreSQL. Use after changing auth, ACL, tick, store or FFI code, or when answering one of the spec's open questions about broker behavior.
---

# Integration tests

The spec's "Integration tests" section lists the scenarios. Read it first (`AGENTS.md` says where the spec is).
`.agents/rules/testing.md` has the rules.

## Run

From the repo root, on the host. It needs the `skeeter-dev` image and the `skeeter-cargo`
volume (README, "Building from source").

```bash
tests/integration/run.sh              # everything, about three minutes
tests/integration/run.sh some_test    # only tests whose name contains this
```

It builds the `.so`, starts a fresh stack, runs the tests and removes the stack. If a test fails, the stack stays up for
debugging, and the script prints how to remove it.

## Where things are

Everything is in `tests/integration/`:

- `main.rs`: the scenarios. Each one loops over `Driver::ALL`, so it runs on all three databases.
- `harness.rs`: helpers for clients, SQL, tokens, the secret and the broker logs.
- `compose.yaml`, `conf/`, `seed/`: three databases and two brokers for each, one with `defer_unknown true`.

## Add a test

- Mark it `#[ignore = "needs the compose stack"]`, so plain `cargo test` skips it.
- Undo every change with `Restore`, so a failure doesn't break the tests after it.
- Prove it can fail: break the plugin on purpose, see it fail, then undo that.

## Debugging

- Read the broker log first. The plugin logs its startup line, each denial reason and secret state changes.
- A broker that won't start usually means `init` failed: a missing option, an unreadable file, or a feature not built.
- A login that should defer but gets refused may be the broker's own behavior. Check `src/security.c` at the broker's
  version (the `upstream-reference` skill) before changing plugin code.

## Broker behavior

The tests under "Broker behavior on 2.0.x" in `main.rs` record how Mosquitto itself behaves: deferred ACL checks, which
disconnects fire DISCONNECT, and when `init` runs. `an_unknown_user_defers_to_password_file` covers deferred logins. Run
the suite on every broker upgrade. If an answer changes, tell the maintainer, because the spec may need to change.
