# skeeter-net

A [Mosquitto](https://mosquitto.org/) 2.0 broker plugin, written in Rust, that lets a web app manage the broker's
logins and access control. Like a mosquito net, it lets the right clients through and keeps the rest out.

## What it does

- **Password logins** for devices, bridges and command-line clients. Each login is a row in the app's
  credentials table, with a username, a SHA-256 hash of a generated secret and its own ACL.
- **Token logins** for browsers. The app gives a signed-in user a short-lived JWT (HS256) that carries their ACL. The
  plugin checks it against a shared secret the app stores in its database. The plugin rereads the secret once per
  revalidation interval, so a token login itself never queries the database.
- **ACLs** for both kinds of login, checked on every publish and every delivered message, retained messages included.
- **Revocation.** Disabling a credential, changing its password or deleting it kicks the client within one revalidation
  interval. Rotating the token secret kicks every token client.
- **Fail closed.** A database error, a missing secret, a malformed ACL or an internal error denies access. The plugin
  is read-only: it never writes to the database.

The app owns the data and the plugin only reads it, so access is managed entirely from the app.

## Requirements

- Mosquitto 2.0. It's tested with 2.0.18 and 2.0.22, the versions in Ubuntu 24.04 and 26.04.
- Linux. Release builds target Ubuntu 24.04 and 26.04 on x86_64.
- MariaDB, MySQL 8 or PostgreSQL, reachable over a unix socket.
- A web app that writes [two tables](docs/table-contract.md) and issues [tokens](docs/tokens-and-acls.md).

## Install

Each release has one `.so` per supported Ubuntu release, plus a `SHA256SUMS` file. The asset name is built from the
server's release and CPU:

```bash
VERSION=v1.0.0
ASSET="mosquitto-auth-${VERSION}-ubuntu$(lsb_release -rs)-$(uname -m).so"
curl -fLO "https://github.com/joeladam518/skeeter-net/releases/download/${VERSION}/${ASSET}"
curl -fLO "https://github.com/joeladam518/skeeter-net/releases/download/${VERSION}/SHA256SUMS"
sha256sum -c --ignore-missing SHA256SUMS
sudo install -D -m 0644 "$ASSET" /usr/local/lib/mosquitto/libmosquitto_auth.so
```

The library links only glibc, so it needs no extra packages. For another system or CPU,
[build it yourself](docs/development.md#building-without-the-container).

## Set it up

1. **Create the tables and the plugin's database user.** [The table contract](docs/table-contract.md) has the SQL for
   each database.
2. **Store a token secret** in the `mosquitto_token_secrets` table. Until there's one, the plugin refuses every login,
   password logins included. [Tokens and ACLs](docs/tokens-and-acls.md#token-secret) has the format.
3. **Load the plugin** in the broker's config:

   ```
   allow_anonymous false

   plugin /usr/local/lib/mosquitto/libmosquitto_auth.so
   plugin_opt_db_driver mariadb
   plugin_opt_db_socket /run/mysqld/mysqld.sock
   plugin_opt_db_name app_db
   plugin_opt_db_user mqtt_plugin
   plugin_opt_db_password_file /etc/mosquitto/secrets/db_password
   plugin_opt_token_issuer example.com
   ```

4. **Restart the broker.** Its log should say `mosquitto-auth: loaded` and `token secret present`. If it doesn't,
   [the log guide](docs/operations.md#the-log) says what each line means.

Passwords and tokens cross the network as they are, so put TLS in front of any listener that isn't local.

## Documentation

| Doc | Read it to |
|---|---|
| [Configuration](docs/configuration.md) | Look up an option, or move over from `password_file` |
| [Table contract](docs/table-contract.md) | Create the two tables and the database user |
| [Tokens and ACLs](docs/tokens-and-acls.md) | Write ACL rules, and issue tokens from your app |
| [Password hashing](docs/password-hashing.md) | Generate and store passwords safely |
| [Running it](docs/operations.md) | See what a revocation or an outage does, read the log, upgrade, and **check the known limits** |
| [How it works](docs/how-it-works.md) | Understand or change the plugin's behavior |
| [Development](docs/development.md) | Build it and run the tests |

## License

Not chosen yet.
