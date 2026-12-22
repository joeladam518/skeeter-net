---
name: integration-tests
description: Run, add or debug the docker compose integration tests that load the built .so into a real Mosquitto 2.0 broker against MariaDB, MySQL and PostgreSQL. Use after changing auth, ACL, tick, store or FFI code, or when answering one of the spec's open questions about broker behavior.
---

# Integration tests

The spec's "Integration tests" section lists the scenarios. Read it first (`AGENTS.md` says where the spec is).
`.agents/rules/testing.md` has the rules.

## Setup the suite needs

If the suite doesn't exist yet, these are the pieces. Build only what the current task asks for.

- Services: `mariadb:11`, `mysql:8`, `postgres:17`, and a Debian or Ubuntu Mosquitto 2.0 broker with the built `.so`
  mounted at `/usr/local/lib/mosquitto/libmosquitto_auth.so`.
- A seed per database: the `mosquitto_credentials` and `mosquitto_token_secrets` tables from the spec, the spec's
  restricted user and column grants, and test rows (enabled, disabled, each ACL shape). Use placeholder names
  such as `app_db`.
- A broker conf per `db_driver`, from the spec's configuration example, with a short `revalidate_interval` and
  placeholder paths and issuer.
- A token secret row the test can update and delete, and tokens signed with it. Throwaway values only.
- A client container or host tools with `mosquitto_pub` and `mosquitto_sub`.

## Run

1. Build the `.so` for the broker image's release (the `container-build` skill).
2. Start the stack, wait for each database to be healthy, then start the broker.
3. Run each scenario once per driver. Check results through `mosquitto_pub`/`mosquitto_sub` exit codes and output, and
   through the broker log.
4. Tear the stack down with its volumes so the next run seeds fresh.

## Debugging

- Read the broker log first. The plugin logs its startup line, each denial reason and secret state changes.
- A broker that won't start usually means `init` failed: a missing option, an unreadable file, or a feature not built.
- A login that should defer but gets refused may be the broker's own behavior. Check `src/security.c` at the broker's
  version (the `upstream-reference` skill) before changing plugin code.

## Open questions

The spec lists things to settle on 2.0.x: whether a deferred login falls through to `password_file`, what an ACL check
returns when every handler defers, whether DISCONNECT fires for keepalive timeouts, kicks and takeovers, whether `init`
runs before or after the broker drops root, and whether the distro's systemd sandboxing lets the broker read the secret
file's folder. When a test answers one, write the answer in the test and report it to the maintainer, because the spec
may need to change.
