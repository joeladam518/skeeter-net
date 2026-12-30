# Configuration

Load the plugin from the broker's config, and pass its options as `plugin_opt_<option>` lines:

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

On PostgreSQL, the plugin logs in as the broker's own OS user (peer auth), so there's no password file:

```
plugin_opt_db_driver pgsql
plugin_opt_db_socket /var/run/postgresql
plugin_opt_db_name app_db
plugin_opt_db_user mosquitto
plugin_opt_token_issuer example.com
```

## Options

**Required:**

| Option | Value |
|---|---|
| `db_driver` | `mariadb`, `mysql` or `pgsql` |
| `db_socket` | MariaDB and MySQL: the socket file. PostgreSQL: the folder that holds the socket |
| `db_name` | The database that holds [both tables](table-contract.md) |
| `db_user` | The plugin's own database user |
| `token_issuer` | The `iss` that every token must carry |

**Optional:**

| Option | Default | Value |
|---|---|---|
| `db_password_file` | none | A file that holds the database password, for MariaDB and MySQL. Spaces and newlines around it are ignored |
| `db_credentials_table` | `mosquitto_credentials` | The table of password logins |
| `db_token_secrets_table` | `mosquitto_token_secrets` | The table that holds the token secret |
| `token_username_prefix` | `web-` | A username that starts with this is a token login. Every other username is a password login |
| `token_audience` | `mqtt` | The `aud` that every token must carry |
| `revalidate_interval` | `60` | How often to recheck connected clients and reread the token secret, in seconds. At least 1 |
| `defer_unknown` | `false` | `true` passes an unknown username to the broker's next auth method. Only for [migrating](#moving-from-password_file) |

**A mistake stops the broker from starting**, so a broken config can't run. That covers a missing required option, an
unknown or repeated option, and an invalid value. The log names the option after `mosquitto-auth: not starting:`.

## The database password file

The broker switches to the `mosquitto` user before it loads the plugin, so that user must be able to read the file. Keep
everyone else out:

```bash
sudo install -d -m 0750 -o root -g mosquitto /etc/mosquitto/secrets
sudo install -m 0640 -o root -g mosquitto /dev/null /etc/mosquitto/secrets/db_password
sudoedit /etc/mosquitto/secrets/db_password
```

## Reload or restart?

| After changing | Do this |
|---|---|
| The contents of `db_password_file` | Reload: `sudo systemctl reload mosquitto` |
| Any `plugin_opt_` line, or the plugin file | Restart: `sudo systemctl restart mosquitto` |
| Rows in either table | Nothing. The plugin picks them up within `revalidate_interval` |

A reload also rereads the token secret right away. Mosquitto doesn't pass the plugin new options on a reload, which is
why they need a restart.

**Don't reload while the database is down.** [Known limits](operations.md#known-limits) says why.

## Moving from `password_file`

By default, the plugin refuses every username it doesn't know. To move existing logins over a few at a time, turn on
`defer_unknown` and keep the old files for now:

```
plugin_opt_defer_unknown true
password_file /etc/mosquitto/passwd
acl_file /etc/mosquitto/acl
```

A username with no row in the credentials table is then checked against `password_file`. A disabled login, a wrong
password or a database error is still refused, whatever `password_file` says.

- **Old logins need an `acl_file`.** The plugin has no rules for them. Without one, they can connect but can't publish
  or receive anything.
- **The token secret must exist first.** While it's missing, the plugin refuses every login, old ones included.
- **Disable a migrated login, don't delete its row.** A deleted username is unknown again, so an old `password_file`
  entry would let it back in.

When every login has a row, remove all three lines and restart the broker.
