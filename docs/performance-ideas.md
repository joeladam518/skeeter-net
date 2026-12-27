# Performance ideas

Status: **parked** (2026-11-12). None of this is in the spec. Each idea changes behavior the spec defines, so the spec
changes first, then the code.

## Why nothing changes now

The planned design already keeps the database off the hot path:

| Event | How often | Database work |
|---|---|---|
| Password login (CONNECT) | Once per connection | 1 row lookup, plus constant-time SHA-256 compare |
| Token login (JWT) | Once per connection | None. The secret is in memory |
| ACL check | Every publish and delivery | None. It reads the ACL stored in per-client state at login |
| Tick revalidation | Every `revalidate_interval` (60s) | 1 lookup per connected password client |

- Password verification is a single constant-time SHA-256 compare (microseconds), with no cache needed.
- The plugin targets small deployments, with credentials on the order of 100.
- So no database query runs per message, and there's little left to speed up.

## Already done this way: the token secret

The token secret already uses the "copy in memory, check for changes" pattern from idea 2, and it runs fine on the main
thread:

- Token logins check the JWT against the key in memory. They touch no database.
- Once every `revalidate_interval`, the plugin reads the one-row `mosquitto_token_secrets` table. A new `kid` swaps the
  key and kicks token clients. A missing row kicks everyone and denies. A failed query keeps the key in memory.
- `exp` is enforced in the ACL check by comparing it with the current time, in memory.
- It runs on the main thread, as one primary-key lookup per interval. It can still hang up to the read timeout (about
  2 seconds) when the database is stuck, the same risk as the credential revalidation in the same tick. Idea 2's
  thread would cover both.

## Ideas, smallest first

### 1. One bulk query per tick

Replace the per-client lookups in the tick with a single `SELECT` of every credential row (a small table at the
assumed size). It stays on the main thread, adds no new failure modes, and uses the same columns and grants. It needs
a `fetch_all` method on the `CredentialStore` trait.

### 2. The whole table in memory, refreshed by a background thread

Logins check an in-memory map, and a thread reloads the table every N seconds. The gain is that the broker thread
never waits on the database, even when the database hangs.

What the upstream v2.0.18 source shows:

- The plugin headers say nothing about threads, so a thread is allowed but nothing is promised to be thread-safe.
- Plugins load after the broker drops privileges and daemonizes (`src/mosquitto.c`), so a thread spawned in
  `mosquitto_plugin_init` survives.
- Broker functions don't lock anything. Kicks walk the client hash (`src/plugin_public.c`), `mosquitto_broker_publish`
  appends to a list the main loop drains, and logging can queue a message (`src/logging.c`). **Call them only from the
  main thread.**
- The main loop calls the tick on every pass, with a 100ms `epoll_wait` timeout (`src/loop.c`, `src/mux_epoll.c`).
  Checking a channel on each tick is close to free.
- On shutdown the broker calls `mosquitto_plugin_cleanup` and then `dlclose`s the library (`src/security.c`). Cleanup
  must stop the thread and `join` it first, or the thread keeps running unloaded code.
- SIGHUP doesn't unload a v5 plugin. It only fires `MOSQ_EVT_RELOAD`, so the thread survives reloads and needs any new
  config sent to it.
- Ubuntu 26.04's Mosquitto version hasn't been checked yet.

Shape:

- The thread runs only Rust code (the DB query and building the map) and sends the result over a channel. The main
  thread owns the map, swaps it in on a tick, and does any kicks there. `arc-swap` would also work for the reads, but
  the kicks still have to happen on the main thread.
- Fail closed when the data gets old. If refreshes stop (a DB outage, or the thread panicked), deny once the snapshot is
  older than a max age. An earlier draft said to "keep serving the last good snapshot" forever, which fails open for
  revoked credentials.
- An empty first load denies everyone.
- At this size, skip change detection and reload the whole table. If it's needed later, poll `COUNT(*)` together with
  `MAX(updated_at)`, because deletes don't change `MAX(updated_at)`. Or use a version row the issuing app bumps.

Costs:

- Revoking stops new logins only after the next refresh. Today it takes effect at the next connect.
- It needs new options (refresh interval and max age).
- It adds threads, a shutdown join and staleness handling, which is the hardest kind of code to get right.

### 3. Instant revocation trigger

The issuing app signals the plugin to reload right away, for example through a control topic that only the app's login
can publish to. That needs new ACL rules and changes the shared contract (the `change-contract` skill). The app may not
be able to signal the broker process directly.

### 4. A fast hash for machine credentials *(adopted)*

Implemented: the issuing app generates high-entropy random secrets (≥ 32 bytes) and stores 64 lowercase hex chars of
`sha256(password)`. Verification runs in microseconds with constant-time compare, removing both bcrypt stalls and the
password cache.

### Rejected: SQLite instead of the shared database

A lookup in either database takes under a millisecond over a local unix socket. SQLite would add a second copy of the
data, which needs a sync job, can drift, and only works on the same host.
