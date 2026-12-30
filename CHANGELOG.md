# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/), and the project uses [Semantic Versioning](https://semver.org/).

## [1.0.0] - 2026-12-30

The first release. It supports Mosquitto 2.0 on Ubuntu 24.04 and 26.04.

### Added

- Password logins, checked against the web app's `mosquitto_credentials` table in MariaDB, MySQL or PostgreSQL. The
  table stores the SHA-256 hash of a password the app generated.
- Token logins for browsers: HS256 JWTs signed with a secret the web app keeps in the database. The plugin checks `kid`,
  `iss`, `aud`, `sub` and `exp`.
- An access list for every client, from its row or its token, enforced on each publish and each delivered message.
- Revocation: a client is kicked within `revalidate_interval` seconds (60 by default) when its row is disabled, deleted
  or gets a new password. Replacing the token secret kicks every token client.
- `defer_unknown`, for running next to a `password_file` during a migration. Off by default.

### Security

- Anything that goes wrong refuses access: a database error, a missing token secret or an invalid access list.
- With no token secret in the database, every login is refused, password logins included.
- The library links only glibc, and each release comes with a `SHA256SUMS` file.

### Known limits

- Last wills and messages queued for an offline client aren't delivered.
- Reloading the broker while the database is down disconnects password clients.
- [Running it](docs/operations.md#known-limits) has the rest.
