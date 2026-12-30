---
trigger: glob
description: "Conventions for the credential stores, their SQL and the test schemas."
globs: "**/src/**/store*, **/src/**/store/**, **/src/**/db*, **/src/**/db/**, **/tests/**/*.sql, **/tests/**/schema*"
paths:
  - "src/**/store*"
  - "src/**/store/**"
  - "src/**/db*"
  - "src/**/db/**"
  - "tests/**/*.sql"
  - "tests/**/schema*"
---

# Credential stores

- Auth, ACL and tick code see only the `CredentialStore` trait (`find_credential(username)`,
  `token_secret()`). No SQL outside the stores.
- `MySqlStore` (the `mysql` crate) serves `mariadb` and `mysql`. `PgStore` (the `postgres` crate) serves `pgsql`. The
  driver names match Laravel's `DB_CONNECTION`.
- Each is behind its own Cargo feature, both on by default. A `db_driver` whose feature is off fails `init` with a
  clear log line.
- Sync clients, a unix socket, one connection, lazy reconnect after an error, connect and read timeouts of about 2s.
- Select only the granted columns: `id, username, password, acl, enabled` from the credentials table, `id, secret` from
  the token secret table. Selecting anything else fails at runtime because the grant is column-level.
  `docs/table-contract.md` lists the queries, so update it when one changes.
- Read `acl` as text: `CAST(acl AS CHAR)` on MariaDB/MySQL, `acl::text` on PostgreSQL. `enabled` is `tinyint(1)` on
  MariaDB/MySQL and `boolean` on PostgreSQL.
- Always bind the username as a parameter (`?` or `$1`). Never format it into SQL.
- Table names come from `db_credentials_table` and `db_token_secrets_table`. They can't be bound, so config parsing
  allows only letters, digits and underscores, and the stores quote them: backticks on MariaDB/MySQL, double quotes on
  PostgreSQL. No other option goes into SQL text.
- No TLS in either client: the `.so` links only glibc. See `dependencies.md`.
