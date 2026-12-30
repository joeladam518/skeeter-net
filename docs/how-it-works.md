# How it works

**The plugin decides everything in memory, except a password login.** That one runs a single database query. This page
is for anyone changing the code, or checking what it does before trusting it. It's also the reference for how the plugin
should behave: if the code and this page disagree, one of them is a bug.

## The five events

Mosquitto loads the library, calls `mosquitto_plugin_init`, and then calls the plugin back for these events:

| Event | When | What the plugin does |
|---|---|---|
| `BASIC_AUTH` | A client connects | Checks the login, and remembers the client's ACL |
| `ACL_CHECK` | A client publishes, subscribes or is about to receive a message | Checks the remembered ACL |
| `TICK` | On every pass of the broker's main loop | Once per `revalidate_interval`, rereads the secret and rechecks password clients |
| `RELOAD` | The broker gets `SIGHUP` | Rereads the database password file and the secret |
| `DISCONNECT` | A connection ends | Forgets the client |

Clients are remembered by connection, not by client id. When a client reconnects with an id that's still in use, the old
connection's `DISCONNECT` would otherwise erase the new one.

## How a login is decided

The first line that applies wins:

1. There's no token secret: **refuse**.
2. The username or password is missing, or isn't valid UTF-8: **refuse**.
3. The username starts with `token_username_prefix`: check the [token](tokens-and-acls.md#tokens). **Accept** or
   **refuse**, without touching the database.
4. The database query fails: **refuse**.
5. No row has the username: **refuse**, or **pass it on** to the broker's next auth method if `defer_unknown` is `true`.
6. The row is disabled: **refuse**.
7. The password doesn't match the row's hash: **refuse**.
8. Otherwise: **accept**.

## How a message is decided

1. There's no token secret: **deny**.
2. The plugin doesn't know the client: **pass it on**. Only a client that logged in some other way gets here. If no
   other ACL is configured, Mosquitto denies it.
3. The client has been revoked and is about to be disconnected: **deny**.
4. The client used a token that has expired: **deny**.
5. It's a subscribe or unsubscribe: **allow**. Deliveries are checked one by one instead.
6. A rule matches the topic and the kind of access: **allow**. Otherwise: **deny**.

## How a recheck works

**The secret comes first.** A missing one disconnects everyone, and a changed one disconnects token clients. If it can't
be read, the plugin keeps the one it has.

**Then every password client's row is looked up again.** A client is disconnected if its row is gone, disabled, replaced
or has a new password. Otherwise it gets the row's current ACL. If the database fails partway, the remaining clients
stay connected and are tried again at the next recheck.

## Design choices

- **Fail closed.** Every error ends in a refusal. The only two answers that aren't a yes or a no are the "pass it on"
  steps above.
- **Never crash the broker.** A Rust panic that reaches C code would abort the whole broker. So every function the
  broker calls catches panics and turns them into a refusal.
- **Stay off the broker's thread.** Mosquitto runs plugins on its only thread, so slow work there stalls every client.
  That's why ACL checks use memory only, and why passwords use [SHA-256 instead of bcrypt](password-hashing.md).
- **Read-only, with few rights.** The plugin only runs `SELECT`, on named columns, as its own database user.
- **Link only glibc.** A plugin that needs another library fails to load on a server that doesn't have it.

## The code

| File | What it does |
|---|---|
| `src/ffi/` | Everything that touches the broker's C API, and the only place with `unsafe` |
| `src/plugin.rs` | The state and every decision above, in plain Rust |
| `src/config.rs` | Parses and checks the options |
| `src/token.rs`, `src/secret.rs` | Checks tokens, and handles the secret and its `kid` |
| `src/password.rs` | Compares password hashes in constant time |
| `src/acl.rs` | Parses and matches ACL rules |
| `src/store/` | The database queries, for MariaDB/MySQL and PostgreSQL |

## What Mosquitto does

The plugin depends on these. The integration tests check the first four against a real broker:

- **If every auth method passes on an ACL check, the broker denies it.** `password_file` has no ACLs of its own, so its
  users can't publish or receive without an `acl_file`.
- **`init` runs after the broker drops root**, so the `mosquitto` user must be able to read every file the plugin reads.
- **`DISCONNECT` fires for a kick, a takeover and a missed keepalive**, so the plugin never remembers a dead client.
- **The plugin is asked before `password_file`**, wherever the lines are in the config.
- **A kick calls `DISCONNECT` before it returns.** So the plugin must release its lock before it kicks anyone.
- **A reload passes the plugin no options.** Changing one needs a restart.
