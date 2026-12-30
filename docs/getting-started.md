# Getting started

This takes you from nothing to a working broker whose logins live in your database. It takes about 20 minutes. At the
end, you'll have two logins, one that sends messages and one that reads them, and you'll have shut one of them out by
changing a row.

| Step | What you do |
|---|---|
| [1](#step-1-create-the-tables) | Create the two tables |
| [2](#step-2-create-the-plugins-database-user) | Create the plugin's database user |
| [3](#step-3-add-the-token-secret-and-two-logins) | Add the token secret and two logins |
| [4](#step-4-install-the-plugin) | Install the plugin |
| [5](#step-5-configure-mosquitto) | Configure Mosquitto |
| [6](#step-6-start-it) | Start it and check the log |
| [7](#step-7-try-it) | Try it |
| [8](#step-8-connect-your-app) | Connect your app |

## How it fits together

```
your web app ──writes──▶ database ◀──reads── plugin (inside Mosquitto) ◀──connect── devices and browsers
```

Your app never talks to the broker about logins. It writes rows, and the plugin reads them. There are two kinds of login:

- **Password logins** are for devices, bridges and scripts. Each one is a row in the database.
- **Token logins** are for browsers. Your app signs a short-lived token, and the plugin checks the signature.

## Before you start

You need Ubuntu 24.04 or 26.04 on x86_64, with MariaDB, MySQL 8 or PostgreSQL on the same machine as the broker. For
another system or CPU, [build the plugin yourself](development.md#building-without-the-container) in step 4.

Install Mosquitto and its command-line clients:

```bash
sudo apt update
sudo apt install -y mosquitto mosquitto-clients openssl curl
```

**Run every step in the same terminal**, because later steps use values from earlier ones. The examples use a database
called `app_db`. Use your app's own database name instead.

The main steps are for MariaDB and MySQL. Where PostgreSQL differs, open the block under the step. On MySQL, type
`mysql` wherever a command says `mariadb`.

## Step 1: Create the tables

One table holds the password logins. The other holds a single row: the secret that signs browser tokens.

```bash
sudo mariadb <<'SQL'
CREATE DATABASE IF NOT EXISTS app_db;
USE app_db;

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
SQL
```

<details>
<summary>PostgreSQL</summary>

```bash
sudo -u postgres createdb app_db    # skip this if your app's database exists
sudo -u postgres psql app_db <<'SQL'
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
SQL
```

</details>

In a real app, put these in a migration. You can add columns of your own and rename the tables, but keep these column
names. [The table contract](table-contract.md) has every rule.

## Step 2: Create the plugin's database user

The plugin gets its own user, which can only read the columns it needs. Its password goes in a file that only root and
Mosquitto can read.

```bash
DB_PASSWORD=$(openssl rand -hex 32)

sudo mariadb <<SQL
CREATE USER 'mqtt_plugin'@'localhost' IDENTIFIED BY '$DB_PASSWORD';
GRANT SELECT (id, username, password, acl, enabled) ON app_db.mosquitto_credentials TO 'mqtt_plugin'@'localhost';
GRANT SELECT (id, secret) ON app_db.mosquitto_token_secrets TO 'mqtt_plugin'@'localhost';
SQL

sudo install -d -m 0750 -o root -g mosquitto /etc/mosquitto/secrets
sudo install -m 0640 -o root -g mosquitto /dev/null /etc/mosquitto/secrets/db_password
echo "$DB_PASSWORD" | sudo tee /etc/mosquitto/secrets/db_password > /dev/null
```

<details>
<summary>PostgreSQL</summary>

PostgreSQL recognizes the broker by its Linux user, `mosquitto`. So the database user has the same name, and there's no
password to store.

```bash
sudo -u postgres psql app_db <<'SQL'
CREATE ROLE mosquitto LOGIN;
GRANT CONNECT ON DATABASE app_db TO mosquitto;
GRANT USAGE ON SCHEMA public TO mosquitto;
GRANT SELECT (id, username, password, acl, enabled) ON mosquitto_credentials TO mosquitto;
GRANT SELECT (id, secret) ON mosquitto_token_secrets TO mosquitto;
SQL
```

</details>

## Step 3: Add the token secret and two logins

**The token secret is required, even if you only use password logins.** Without it, the plugin refuses everyone.

```bash
TOKEN_SECRET=$(openssl rand 32 | basenc --base64url | tr -d '=')
SENSOR_PASSWORD=$(openssl rand -hex 32)
VIEWER_PASSWORD=$(openssl rand -hex 32)

sudo mariadb app_db <<SQL
INSERT INTO mosquitto_token_secrets (id, secret) VALUES (1, '$TOKEN_SECRET');

INSERT INTO mosquitto_credentials (username, password, acl, enabled) VALUES
    ('sensor', SHA2('$SENSOR_PASSWORD', 256), '[{"pattern": "sensors/#", "access": "write"}]', TRUE),
    ('viewer', SHA2('$VIEWER_PASSWORD', 256), '[{"pattern": "sensors/#", "access": "read"}]', TRUE);
SQL
```

<details>
<summary>PostgreSQL</summary>

```bash
TOKEN_SECRET=$(openssl rand 32 | basenc --base64url | tr -d '=')
SENSOR_PASSWORD=$(openssl rand -hex 32)
VIEWER_PASSWORD=$(openssl rand -hex 32)

sudo -u postgres psql app_db <<SQL
INSERT INTO mosquitto_token_secrets (id, secret) VALUES (1, '$TOKEN_SECRET');

INSERT INTO mosquitto_credentials (username, password, acl, enabled) VALUES
    ('sensor', encode(sha256('$SENSOR_PASSWORD'), 'hex'), '[{"pattern": "sensors/#", "access": "write"}]', TRUE),
    ('viewer', encode(sha256('$VIEWER_PASSWORD'), 'hex'), '[{"pattern": "sensors/#", "access": "read"}]', TRUE);
SQL
```

</details>

- **The database stores each password's SHA-256 hash**, never the password itself.
- **Always generate passwords like this.** A password that a person made up isn't safe with SHA-256.
  [Password hashing](password-hashing.md) explains why.
- **`acl` says what a login may do.** `write` is for publishing, `read` is for receiving, and `readwrite` is both.

## Step 4: Install the plugin

Download the file for your Ubuntu release, check it, and put it in place:

```bash
VERSION=v1.0.0
ASSET="mosquitto-auth-${VERSION}-ubuntu$(lsb_release -rs)-$(uname -m).so"
cd /tmp
curl -fLO "https://github.com/joeladam518/skeeter-net/releases/download/${VERSION}/${ASSET}"
curl -fLO "https://github.com/joeladam518/skeeter-net/releases/download/${VERSION}/SHA256SUMS"
sha256sum -c --ignore-missing SHA256SUMS
sudo install -D -m 0644 "$ASSET" /usr/local/lib/mosquitto/libmosquitto_auth.so
```

The check should print the file's name and `OK`. If it doesn't, stop and download it again.

## Step 5: Configure Mosquitto

This config file tells Mosquitto to load the plugin, and tells the plugin where to find your database:

```bash
sudo tee /etc/mosquitto/conf.d/auth-plugin.conf > /dev/null <<'CONF'
listener 1883 127.0.0.1
allow_anonymous false

plugin /usr/local/lib/mosquitto/libmosquitto_auth.so
plugin_opt_db_driver mariadb
plugin_opt_db_socket /run/mysqld/mysqld.sock
plugin_opt_db_name app_db
plugin_opt_db_user mqtt_plugin
plugin_opt_db_password_file /etc/mosquitto/secrets/db_password
plugin_opt_token_issuer example.com
CONF
```

<details>
<summary>PostgreSQL</summary>

```bash
sudo tee /etc/mosquitto/conf.d/auth-plugin.conf > /dev/null <<'CONF'
listener 1883 127.0.0.1
allow_anonymous false

plugin /usr/local/lib/mosquitto/libmosquitto_auth.so
plugin_opt_db_driver pgsql
plugin_opt_db_socket /var/run/postgresql
plugin_opt_db_name app_db
plugin_opt_db_user mosquitto
plugin_opt_token_issuer example.com
CONF
```

</details>

- **On MySQL**, set `plugin_opt_db_driver` to `mysql`.
- **`plugin_opt_token_issuer`** is a name for your app, usually its domain. Your app puts the same value in every token.
- **Already have a Mosquitto config?** Keep your own `listener` lines and leave out the two at the top, but make sure
  `allow_anonymous` is `false`. If you use `password_file`,
  [move those logins over](configuration.md#moving-from-password_file) first.

[Configuration](configuration.md) lists every option.

## Step 6: Start it

```bash
sudo systemctl restart mosquitto
sudo grep mosquitto-auth /var/log/mosquitto/mosquitto.log | tail -n 5
```

You should see these two lines, each after a timestamp:

```
mosquitto-auth: loaded: driver MariaDb, revalidate every 60s, defer_unknown false
mosquitto-auth: token secret present (kid ...)
```

**If you don't**, the log says what's wrong. These are the usual causes:

| The log says | Fix |
|---|---|
| `not starting: missing required option ...` | Add that option in step 5 |
| `not starting: can't read plugin_opt_db_password_file ...` | Repeat the last three commands in step 2 |
| `can't read the token secret: ...` | The plugin can't use the database. The end of the line says why. Check the user and grants in step 2, and the socket path in step 5 |
| `token secret missing`, with no error before it | Add the secret in step 3 |

[Running it](operations.md#the-log) explains the rest.

## Step 7: Try it

**Send a message.** The first command waits for one message as `viewer`, and the second sends it as `sensor`:

```bash
mosquitto_sub -h 127.0.0.1 -u viewer -P "$VIEWER_PASSWORD" -t 'sensors/#' -v -C 1 &
sleep 1
mosquitto_pub -h 127.0.0.1 -u sensor -P "$SENSOR_PASSWORD" -t sensors/kitchen -m 21.5
wait
```

It prints `sensors/kitchen 21.5`.

**Try a wrong password.** This one is refused:

```bash
mosquitto_pub -h 127.0.0.1 -u sensor -P wrong -t sensors/kitchen -m 99
```

It prints `Connection Refused: not authorised.`

**Shut a login out.** Turn off `sensor`, as your app would, and try to send again:

```bash
sudo mariadb app_db -e "UPDATE mosquitto_credentials SET enabled = FALSE WHERE username = 'sensor'"
mosquitto_pub -h 127.0.0.1 -u sensor -P "$SENSOR_PASSWORD" -t sensors/kitchen -m 21.5
```

<details>
<summary>PostgreSQL</summary>

```bash
sudo -u postgres psql app_db -c "UPDATE mosquitto_credentials SET enabled = FALSE WHERE username = 'sensor'"
mosquitto_pub -h 127.0.0.1 -u sensor -P "$SENSOR_PASSWORD" -t sensors/kitchen -m 21.5
```

</details>

It's refused right away. A client that was already connected would be disconnected within a minute.

**The plugin works.** What's left is letting your app manage it.

## Step 8: Connect your app

Your app does by itself what you just did by hand:

1. **Create password logins.** Generate a password, store its SHA-256 hash with an ACL, and show the password once.
   [The table contract](table-contract.md#credentials-table) has the rules for each column.
2. **Issue tokens to browsers.** When a signed-in user opens a page that needs MQTT, sign a token with the secret from
   the database. The browser connects with a username such as `web-42` and the token as its password.
   [Tokens and ACLs](tokens-and-acls.md#example-issuing-a-token-in-php) has a working example in PHP.
3. **Revoke access.** Disable or delete the row. To end every browser session, replace the token secret.

Browsers also need a WebSocket listener. Add it to the config from step 5, and restart the broker:

```
listener 9001 127.0.0.1
protocol websockets
```

## Before you open it to the network

So far, the broker only accepts connections from its own machine. Before that changes:

- [ ] **Add TLS.** Passwords and tokens are sent as they are, so anyone in between could read them. Use Mosquitto's own
  TLS settings, or put a proxy such as nginx in front.
- [ ] **Delete the test logins**, `sensor` and `viewer`.
- [ ] **Protect your database backups.** They hold the token secret, and anyone who has it can sign their own tokens.
- [ ] **Read the [known limits](operations.md#known-limits).** For example, a device's last will isn't delivered.
