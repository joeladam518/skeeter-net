# The table contract

The plugin reads two tables that your web app creates and writes. **The names are yours to choose. The columns aren't.**

| Table | Default name | Option | Holds |
|---|---|---|---|
| Credentials | `mosquitto_credentials` | `plugin_opt_db_credentials_table` | One row per password login |
| Token secret | `mosquitto_token_secrets` | `plugin_opt_db_token_secrets_table` | One row: the secret that signs browser tokens |

- **Read-only.** The plugin only runs `SELECT`, as its own database user, on the columns listed here.
- **Extra columns are fine.** Add labels, owners or timestamps. The plugin never reads them and shouldn't be granted
  them.
- **Same database.** Both tables live in the one named by `plugin_opt_db_name`.

## Credentials table

| Column | Type | Rules |
|---|---|---|
| `id` | bigint | Must fit a signed 64-bit integer |
| `username` | string, unique, not null | Plaintext. Never starts with `token_username_prefix` |
| `password` | string, not null | 64 lowercase hex chars of `sha256(password)`, as made by PHP's `hash('sha256', $password)` on an app-generated secret (≥ 32 random bytes). See [password hashing](password-hashing.md) |
| `acl` | JSON | A list of [ACL rules](tokens-and-acls.md#acl-rules). `NULL`, an empty list or invalid JSON denies everything |
| `enabled` | bool, not null | `false` revokes the login |

**What a change does.** Connected clients are rechecked every `revalidate_interval` seconds:

| Change to the row | Connected client | New logins |
|---|---|---|
| Deleted, or `enabled` set to `false` | Kicked | Refused* |
| `password` changed | Kicked | Need the new password |
| `acl` changed | Stays connected with the new rules | Get the new rules |

\* With `defer_unknown true`, a deleted row's username is unknown again, so it falls through to the next auth method.

## Token secret table

| Column | Type | Rules |
|---|---|---|
| `id` | any integer, primary key, not auto-increment | Always `1`. The plugin reads only that row |
| `secret` | string, not null | The [token secret](tokens-and-acls.md#token-secret) |

| The row | What the plugin does |
|---|---|
| Changed | Kicks every token client. Their old tokens are refused |
| Missing, or `secret` is empty | Denies every login and ACL check, password logins included, and kicks everyone |
| Can't be read (database error) | Keeps the secret it already has. At startup it has none, so it denies everything until a read works |

**Database backups hold this secret.** Anyone with a backup can sign tokens until you replace it.

## Example: MariaDB and MySQL

```sql
CREATE TABLE mosquitto_credentials (
    id BIGINT UNSIGNED AUTO_INCREMENT PRIMARY KEY,
    username VARCHAR(191) NOT NULL UNIQUE,
    password VARCHAR(255) NOT NULL,
    acl JSON NULL,
    enabled TINYINT(1) NOT NULL DEFAULT 0
);

CREATE TABLE mosquitto_token_secrets (
    id TINYINT UNSIGNED PRIMARY KEY,
    secret VARCHAR(255) NOT NULL
);

CREATE USER 'mqtt_plugin'@'localhost' IDENTIFIED BY '<password>';
GRANT SELECT (id, username, password, acl, enabled) ON app_db.mosquitto_credentials TO 'mqtt_plugin'@'localhost';
GRANT SELECT (id, secret) ON app_db.mosquitto_token_secrets TO 'mqtt_plugin'@'localhost';
```

## Example: PostgreSQL

The role is named after the broker's OS user, so peer auth works over the socket.

```sql
CREATE TABLE mosquitto_credentials (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    username VARCHAR(191) NOT NULL UNIQUE,
    password VARCHAR(255) NOT NULL,
    acl JSONB NULL,
    enabled BOOLEAN NOT NULL DEFAULT FALSE
);

CREATE TABLE mosquitto_token_secrets (
    id SMALLINT PRIMARY KEY,
    secret VARCHAR(255) NOT NULL
);

CREATE ROLE mosquitto LOGIN;
GRANT CONNECT ON DATABASE app_db TO mosquitto;
GRANT USAGE ON SCHEMA public TO mosquitto;
GRANT SELECT (id, username, password, acl, enabled) ON mosquitto_credentials TO mosquitto;
GRANT SELECT (id, secret) ON mosquitto_token_secrets TO mosquitto;
```

`id` in the credentials table must be `bigint` and `enabled` must be `boolean`. Other types fail to convert, which
denies the login.

## Using other table names

1. Set one or both options in the broker's config:

   ```
   plugin_opt_db_credentials_table broker_logins
   plugin_opt_db_token_secrets_table broker_secrets
   ```

2. Use the same names in the `GRANT`s.
3. Restart the broker. A reload (`SIGHUP`) doesn't reread these options.

**Allowed names:** letters, digits and underscores, not starting with a digit, at most 63 characters. Anything else
stops the broker at startup.

- **No `schema.table`.** On PostgreSQL, the table's schema has to be on the role's `search_path`.
- **Case counts.** Write the name exactly as the database stores it. PostgreSQL stores an unquoted `MyLogins` as
  `mylogins`.

## The queries

```sql
-- MariaDB / MySQL
SELECT id, password, CAST(acl AS CHAR) AS acl, enabled FROM `mosquitto_credentials` WHERE username = ? LIMIT 1;
SELECT secret FROM `mosquitto_token_secrets` WHERE id = 1;

-- PostgreSQL
SELECT id, password, acl::text AS acl, enabled FROM "mosquitto_credentials" WHERE username = $1 LIMIT 1;
SELECT secret FROM "mosquitto_token_secrets" WHERE id = 1;
```
