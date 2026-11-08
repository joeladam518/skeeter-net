---
paths:
  - "src/**/store*"
  - "src/**/store/**"
  - "src/**/db*"
  - "src/**/db/**"
  - "tests/**/*.sql"
  - "tests/**/schema*"
---

# Credential stores

- Auth, ACL and tick code see only the `CredentialStore` trait (`find_credential(username)`). No SQL outside the
  stores.
- `MySqlStore` (the `mysql` crate) serves `mariadb` and `mysql`. `PgStore` (the `postgres` crate) serves `pgsql`. The
  driver names match Laravel's `DB_CONNECTION`.
- Each is behind its own Cargo feature, both on by default. A `db_driver` whose feature is off fails `init` with a
  clear log line.
- Sync clients, a unix socket, one connection, lazy reconnect after an error, connect and read timeouts of about 2s.
- Select only the granted columns: `id, username, password, acl, enabled`. Selecting anything else fails at runtime
  because the grant is column-level. Use the spec's queries as written.
- Read `acl` as text: `CAST(acl AS CHAR)` on MariaDB/MySQL, `acl::text` on PostgreSQL. `enabled` is `tinyint(1)` on
  MariaDB/MySQL and `boolean` on PostgreSQL.
- Always bind the username as a parameter (`?` or `$1`). Never format it into SQL.
- No TLS in either client: the `.so` links only glibc. See `dependencies.md`.
- The `db` token secret source is planned, not built. Keep the store shaped so adding it touches no auth or ACL code.
