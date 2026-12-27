---
trigger: glob
description: "Unit and integration test conventions, fixtures and placeholder data."
globs: "**/tests/**, **/fixtures/**, **/docker/**, **/compose*.yml, **/compose*.yaml, **/docker-compose*.yml"
paths:
  - "tests/**"
  - "**/fixtures/**"
  - "docker/**"
  - "compose*.yml"
  - "compose*.yaml"
  - "docker-compose*.yml"
---

# Tests

The spec's "Tests" section lists the required unit and integration cases. Cover each one.

- Unit tests run with plain `cargo test`, with no broker, no database and no network. Keep FFI behind seams so they can.
- Fixtures that come from the issuing app (a secret and its `kid`, a signed token, a SHA-256 password hash) stay
  byte-for-byte. Don't regenerate them here. Each is a throwaway test value, marked as fake, and its comment says how it
  was generated without naming any private project.
- Integration tests run every scenario once per `db_driver` (`mariadb`, `mysql`, `pgsql`), against a schema that mirrors
  the spec's `mosquitto_credentials` and `mosquitto_token_secrets` tables and grants. The plugin connects as its
  restricted user, never as root.
- Test data uses placeholder names (`app_db`, `bridge`, `example.com`), never a real deployment's.
- Time-based cases (`exp`, tick kicks) use short intervals or an injectable clock. No sleeps longer than a tick or two.
- The spec's open questions about Mosquitto 2.0.x get answered by a test, not by reading. Record each answer in the
  test and tell the maintainer, since the spec may need updating.
- Never weaken, skip or delete a failing test to get green. Fix the code, or explain why the test is wrong and ask.
