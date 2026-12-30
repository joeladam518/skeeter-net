---
trigger: glob
description: "Safety rules for the code the broker calls into."
globs: "**/src/**, **/build.rs"
paths:
  - "src/**"
  - "build.rs"
---

# FFI and the broker

The broker `dlopen`s the `.so` and calls into it on its only thread. Undefined behavior here crashes the broker for
every client.

- Export exactly `mosquitto_plugin_version`, `mosquitto_plugin_init` and `mosquitto_plugin_cleanup`, as
  `#[unsafe(no_mangle)] pub unsafe extern "C" fn`. `mosquitto_plugin_version` returns `5` only when `5` is in the list
  it's given, and fails otherwise.
- Wrap every `extern "C"` body, callbacks included, in `std::panic::catch_unwind`. A panic in auth or ACL code returns
  a deny (`MOSQ_ERR_AUTH` or `MOSQ_ERR_ACL_DENIED`), never success or defer.
- Check every pointer the broker hands over for null before using it. Treat C strings as possibly non-UTF-8: a lossy or
  failed conversion denies, it never passes through.
- State lives in one struct behind `userdata`, inside a `Mutex`. Recover a poisoned lock as a deny, not a panic.
- Key per-client state by the `struct mosquitto *` pointer, never by client id. A takeover's DISCONNECT would otherwise
  delete the new connection's entry.
- `cleanup` unregisters every callback `init` registered and frees the state.
- A missing required option makes `init` fail, so the broker refuses to start.
- Log only through `mosquitto_log_printf`, with a literal `"%s"` format and the message as the argument. Never put
  caller data in the format string.
- Never log a password, a token, a secret, a password hash or a full ACL from a token. Usernames and `kid`s are fine.
- Broker functions (`mosquitto_log_printf`, `mosquitto_kick_client_by_*`, `mosquitto_topic_matches_sub`, ...) resolve
  from the broker executable at load time. Don't link a library for them.
- Keep `unsafe` in the FFI layer. Auth, ACL, token and store code takes plain Rust types and is testable without a
  broker.
- No blocking work in a callback beyond one database query with a 2s timeout. No slow password hash on the broker
  thread.
