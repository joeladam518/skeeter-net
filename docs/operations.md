# Running it

The plugin denies access whenever it isn't sure. So when something breaks, clients are refused rather than let in, and
the broker's log says why.

## How fast changes take effect

The plugin rechecks every connected client once per `revalidate_interval`, 60 seconds by default:

| Change | Connected clients | New logins |
|---|---|---|
| A login is disabled, deleted or gets a new password | Disconnected | Refused with the old password, at once |
| A login's ACL changes | Stay connected, with the new rules | Get the new rules at once |
| The token secret is replaced | Token clients are disconnected | Old tokens are refused after the next recheck |
| The token secret is deleted or emptied | Everyone is disconnected | Everyone is refused after the next recheck |

To apply a new secret right away, reload the broker.

## When something fails

| Problem | New logins | Connected clients |
|---|---|---|
| The database is down | Password logins are refused. Token logins still work | Stay connected, with the rules they had |
| The database is down when the broker starts | All refused, until the plugin can read the token secret | None yet |
| The token secret is missing | All refused | All disconnected |
| A bug makes the plugin panic | That login is refused. If the panic hit shared state, everyone is, until a restart | The broker keeps running |

The plugin reconnects to the database by itself. After a database restart, the first password login can still be
refused, because the plugin finds its old connection dead. The next one works.

## The log

Every line starts with `mosquitto-auth:`. A healthy start looks like this:

```
mosquitto-auth: loaded: driver MariaDb, revalidate every 60s, defer_unknown false
mosquitto-auth: token secret present (kid 6e5cce06cbfd8c88)
```

| Line | What it means |
|---|---|
| `not starting: ...` | A config mistake. The rest of the line names the option |
| `token secret missing` | No row with `id` 1, or an empty secret. If a `can't read the token secret` line comes first, it's the database instead |
| `can't read the token secret` | The database can't be reached, or the `SELECT` grant is missing. The rest of the line has the database's error |
| `denying login for <name>: no such credential` | No row has that username |
| `denying login for <name>: credential disabled` | The row's `enabled` is false |
| `denying login for <name>: wrong password` | The password is wrong, or the row doesn't hold [a SHA-256 hash](password-hashing.md) |
| `denying token login for <name>: ...` | The rest of the line names the check that failed |
| `credential <name> has no valid ACL` | It can connect, but not read or write. [Check its rules](tokens-and-acls.md#acl-rules) |
| `credential <name> was removed, disabled or changed; kicking` | A revocation worked |
| `state lock poisoned` | A bug. Restart the broker, and please open an issue with the lines above it |

The plugin never logs a password, a token, a secret or a hash.

## A client connects, but messages don't arrive

That's nearly always an ACL. Mosquitto doesn't log refused messages by default, so turn them on for a while:

```
log_type all
```

Restart the broker, and look for lines such as `Denied PUBLISH from <client>`. Remove the setting afterwards, because it
logs every message.

- **`read` and `write` are the client's view.** A sensor that publishes needs `write`, and a dashboard that shows it
  needs `read`.
- **A bridge publishes its own status** to `$SYS/broker/connection/<client id>/state`. Set
  `notifications_local_only true` on the bridge, or give its login `write` on that topic.

## Upgrading

1. Install the new release's `.so` over the old one, as in [step 4 of the setup](getting-started.md#step-4-install-the-plugin).
2. Restart the broker. A reload keeps the old version running.
3. Check the log for the two healthy lines above.

After upgrading Ubuntu itself, install the asset for the new Ubuntu release, even if the plugin's version is the same.

## Known limits

- **Last wills and offline messages don't work.** Mosquitto checks the ACL for both after the client is gone, and by
  then the plugin has no rules for it, so they're refused. That means no "offline" message when a device drops, and
  nothing waiting for a client that comes back to a persistent session. Tested on Mosquitto 2.0.18.
- **Reloading while the database is down disconnects password clients.** On a reload, Mosquitto logs every client in
  again, and the plugin refuses a login it can't check. Ubuntu's log rotation reloads the broker too, up to once a day.
- **A slow database slows the broker.** Mosquitto runs plugins on its only thread, so it waits during each query.
  Queries time out after about 2 seconds. A database that's frozen rather than down can block it for longer.
- **One user's tokens can't be revoked on their own.** Rotating the secret ends everyone's.
