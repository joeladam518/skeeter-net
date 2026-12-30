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

- Unit tests run with plain `cargo test`, with no broker, no database and no network. Keep FFI behind seams so they can.
- Integration tests run every scenario on all three databases (`mariadb`, `mysql`, `pgsql`), against a schema that
  mirrors `docs/table-contract.md`. The plugin connects as its restricted user, never as root.
- Fixtures that come from the issuing app (a secret and its `kid`, a signed token, a password hash) stay byte for byte.
  Don't regenerate them here. Each is a throwaway value, marked as fake, with a comment on how it was made.
- Test data uses placeholder names (`app_db`, `bridge`, `example.com`), never a real deployment's.
- Time-based cases (`exp`, tick kicks) use short intervals or an injectable clock. No sleeps longer than a tick or two.
- A claim about how Mosquitto behaves gets a test, not just a reading of its source.
- Never weaken, skip or delete a failing test to get green. Fix the code, or explain why the test is wrong and ask.
