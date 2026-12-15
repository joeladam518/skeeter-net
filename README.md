# skeeter-net

A [Mosquitto](https://mosquitto.org/) 2.0 broker plugin, written in Rust, that lets a web app manage the broker's
logins and access control. Like a mosquito net, it lets the right clients through and keeps the rest out.

> **Status:** early development. Nothing is built yet, and the design below may change before the first release.

## What it does

- **Password logins** for devices, bridges and command-line clients. Each login is a row in the app's
  `mqtt_credentials` table, with a username, a bcrypt hash and its own ACL.
- **Token logins** for browsers. The app gives a signed-in user a short-lived JWT (HS256) that carries their ACL. The
  plugin checks it against a shared secret the app writes to a file, without touching the database.
- **ACLs** for both kinds of login, checked on every publish and every delivered message, retained messages included.
- **Revocation.** Disabling a credential, changing its password or deleting it kicks the client within one revalidation
  interval. Rotating the token secret kicks every token client.
- **Fail closed.** A database error, a missing secret, a malformed ACL or an internal error denies access. The plugin
  is read-only: it never writes to the database or the secret file.

The app owns the data and the plugin only reads it, so access is managed entirely from the app.

## Requirements

- Mosquitto 2.0 or later, with plugin API v5.
- Linux. Release builds target Ubuntu 24.04 and 26.04 on x86_64.
- MariaDB, MySQL 8 or PostgreSQL, reachable over a unix socket.
- A web app that writes the `mqtt_credentials` table, issues tokens and writes the token secret, following the
  [contract](#the-contract) below.

## Install

Each release has one `.so` per supported Ubuntu release, plus a `SHA256SUMS` file. The asset name is built from the
host's release and CPU:

```bash
VERSION=v1.0.0
ASSET="mosquitto-auth-${VERSION}-ubuntu$(lsb_release -rs)-$(uname -m).so"
curl -fLO "https://github.com/joeladam518/skeeter-net/releases/download/${VERSION}/${ASSET}"
curl -fLO "https://github.com/joeladam518/skeeter-net/releases/download/${VERSION}/SHA256SUMS"
sha256sum -c --ignore-missing SHA256SUMS
sudo install -D -m 0644 "$ASSET" /usr/local/lib/mosquitto/libmosquitto_auth.so
```

The released library links only glibc, so it needs no extra packages. To build it yourself, see
[Building from source](#building-from-source).

## Configuration

Load the plugin from the broker's config and pass its options as `plugin_opt_<key>` lines:

```
allow_anonymous false

plugin /usr/local/lib/mosquitto/libmosquitto_auth.so
plugin_opt_db_driver mariadb
plugin_opt_db_socket /run/mysqld/mysqld.sock
plugin_opt_db_name app_db
plugin_opt_db_user mqtt_plugin
plugin_opt_db_password_file /etc/mosquitto/secrets/db_password
plugin_opt_token_secret_source file
plugin_opt_token_secret_file /path/to/token_secret
plugin_opt_token_username_prefix token-
plugin_opt_token_issuer example.com
plugin_opt_token_audience mqtt
plugin_opt_revalidate_interval 60
plugin_opt_defer_unknown false
```

| Option | Description |
|---|---|
| `db_driver` | `mariadb`, `mysql` or `pgsql`. Required |
| `db_socket` | The socket file for MariaDB/MySQL, or the socket folder for PostgreSQL (`/var/run/postgresql`). Required |
| `db_name`, `db_user` | The database and the plugin's own database user. Required |
| `db_password_file` | A file holding the database password, for MariaDB/MySQL. PostgreSQL uses peer auth instead |
| `token_secret_source` | Where the token secret comes from. `file` for now |
| `token_secret_file` | The path to the token secret, when the source is `file` |
| `token_username_prefix` | Usernames starting with this are token logins. Every other username is a password login |
| `token_issuer`, `token_audience` | The `iss` and `aud` every token must carry |
| `revalidate_interval` | How often, in seconds, connected clients are rechecked and the secret is reread |
| `defer_unknown` | When `true`, an unknown username falls through to the next auth method, such as `password_file`. Meant for migrating to the plugin |

A missing required option stops the broker at startup, so a broken config can't run. Defaults are still being settled,
so set every option explicitly for now.

On reload (`SIGHUP`), the plugin rereads the database password file and checks the token secret right away.

## The contract

The web app writes everything below, and the plugin reads it. Both sides have to agree.

### Credentials table

| Column | Type | Notes |
|---|---|---|
| `id` | bigint | |
| `username` | string, unique | Plaintext. Never starts with the token prefix |
| `password` | string | A bcrypt hash, as made by PHP's `password_hash` (`$2y$...`) |
| `acl` | JSON | A list of [ACL rules](#acl-rules) |
| `enabled` | bool | `false` revokes the credential |

The plugin connects as its own database user, granted `SELECT` on these five columns only:

```sql
-- MariaDB / MySQL
GRANT SELECT (id, username, password, acl, enabled) ON app_db.mqtt_credentials TO 'mqtt_plugin'@'localhost';

-- PostgreSQL, with a role named after the broker's OS user so peer auth works
GRANT SELECT (id, username, password, acl, enabled) ON mqtt_credentials TO mosquitto;
```

### ACL rules

Password credentials store their rules in `acl`, and tokens carry them in an `acl` claim:

```json
[
  {"pattern": "sensors/#", "access": "read"},
  {"pattern": "commands/+/set", "access": "write"}
]
```

- `pattern` is an MQTT topic filter: `+` matches one level and `#` matches the rest.
- `access` is `read`, `write` or `readwrite`.
- An empty list, a missing value or invalid JSON denies everything.
- Subscribing is always allowed. What's actually delivered is filtered by `read` rules.

### Token secret

- 32 random bytes, base64url-encoded without padding, on one line. The HMAC key is that string as-is. It isn't
  decoded.
- Its `kid` is the first 16 hex characters of the SHA-256 of the string.
- The app replaces the file atomically (write a temp file, then rename). The broker's user needs read access and
  nothing more.
- While the secret is missing or empty, the plugin denies every login and every ACL check, password logins included.

### Tokens

The username is the token prefix followed by an id, and the password is the JWT.

- Header: exactly `{"alg": "HS256", "typ": "JWT", "kid": "<kid>"}`. Any other algorithm, or a `kid` that isn't the
  current secret's, is refused.
- Claims: `iss` and `aud` matching the config, `sub` equal to the username, `iat`, `exp` (checked with 60 seconds of
  leeway) and `acl`.
- A client may stay connected past `exp`, but every ACL check after that is denied. The app should hand out a new
  token before the old one expires.

## Building from source

The plugin builds as a `cdylib` against the headers in Mosquitto's `mosquitto-dev` package. Build it on the Ubuntu
release you'll run it on:

```bash
sudo apt install mosquitto-dev clang libclang-dev pkg-config build-essential
cargo build --release --locked
sudo install -D -m 0644 target/release/libmosquitto_auth.so /usr/local/lib/mosquitto/libmosquitto_auth.so
```

Check that it links only glibc:

```bash
readelf -d target/release/libmosquitto_auth.so | grep NEEDED
```

Cargo features `mysql` and `postgres` pick the database support, and both are on by default.

On macOS the crate compiles with `-C link-arg=-undefined -C link-arg=dynamic_lookup`, because broker functions
resolve when Mosquitto loads the library. A Mac build can't be loaded into a Linux broker, so build and test in a Linux
container.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

### Dev container

The `.so` targets Linux, so build, test and run the broker in the Ubuntu dev container. It has Rust, `mosquitto` and
the Mosquitto headers. Run these from the repo root.

1. Build the image once, and again after `docker/dev/Dockerfile` changes:

   ```bash
   docker build -t skeeter-dev docker/dev
   ```

2. Open a shell in it:

   ```bash
   docker run --rm -it --name skeeter \
     -v "$PWD":/work -v skeeter-cargo:/root/.cargo/registry \
     skeeter-dev bash
   ```

3. Open a second shell in the same container, for example to run a client next to the broker:

   ```bash
   docker exec -it skeeter bash
   ```

- **The repo is mounted at `/work`.** Anything outside it is lost when the shell exits (`--rm`).
- **Build output goes to `target/linux/`**, apart from the host's `target/`.
- **`skeeter-cargo`** is a volume that caches downloaded crates between runs.
- **"The container name is already in use"** means one is still running. Use `docker exec`, or remove it with
  `docker rm -f skeeter`.

Integration tests will run in docker compose against MariaDB, MySQL and PostgreSQL, with a real Mosquitto broker
loading the built plugin.

Contributors using AI coding agents: the instructions are in [`AGENTS.md`](AGENTS.md).

## License

Not chosen yet.
