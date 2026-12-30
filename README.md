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

## Get started

**[Getting started](docs/getting-started.md) goes from an empty database to a working login in eight steps**, with
commands you can copy. In short:

1. Create two tables, and a database user that can only read them.
2. Add a token secret and your first login.
3. Install the plugin's `.so` file.
4. Point Mosquitto's config at the plugin and your database, and restart it.

## Documentation

| Doc | Read it to |
|---|---|
| [Getting started](docs/getting-started.md) | Set it up for the first time, step by step |
| [Configuration](docs/configuration.md) | Look up an option, or move over from `password_file` |
| [Table contract](docs/table-contract.md) | Create the two tables and the database user |
| [Tokens and ACLs](docs/tokens-and-acls.md) | Write ACL rules, and issue tokens from your app |
| [Password hashing](docs/password-hashing.md) | Generate and store passwords safely |
| [Running it](docs/operations.md) | See what a revocation or an outage does, read the log, upgrade, and **check the known limits** |
| [How it works](docs/how-it-works.md) | Understand or change the plugin's behavior |
| [Development](docs/development.md) | Build it and run the tests |

## License

Not chosen yet.
