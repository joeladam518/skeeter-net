---
name: upstream-reference
description: Look up Mosquitto's plugin API, broker functions and auth/ACL behavior in the upstream source at the version the broker runs, instead of from memory. Use before writing or changing FFI bindings, a callback, a return code's handling, or anything that depends on how the broker treats deferral, kicks or disconnects.
---

# Upstream Mosquitto reference

The plugin targets the Mosquitto that each supported Ubuntu ships: 2.0.18 on 24.04, and whatever 26.04 has. Behavior
differs between versions, so read the source for the version you target.

## Where to look

Upstream is `github.com/eclipse-mosquitto/mosquitto`. Use the tag matching the broker (`v2.0.18` today). For 26.04,
check the version in that release's `mosquitto` package first.

| File | For |
|---|---|
| `include/mosquitto_plugin.h` | The three exports, `MOSQ_EVT_*`, the event structs, `mosquitto_callback_register` |
| `include/mosquitto_broker.h` | Broker functions: logging, client getters, kicks |
| `include/mosquitto.h` | `MOSQ_ERR_*`, `MOSQ_ACL_*`, `mosquitto_topic_matches_sub` |
| `plugins/examples/` | Working v5 plugins |
| `src/security.c` | How plugins chain, what deferral falls through to, and `password_file` |
| `src/plugin.c` | Loading, version negotiation, option passing |

## How

- Fetch the files at the tag, for example
  `https://raw.githubusercontent.com/eclipse-mosquitto/mosquitto/v2.0.18/include/mosquitto_plugin.h`, or read the
  headers `mosquitto-dev` installed in the build container (`/usr/include/mosquitto*.h`). The container's headers are
  what bindgen sees.
- Quote the lines you relied on, with file and tag, in your report.
- If the source and the spec disagree, stop and tell the maintainer. Don't silently follow either.
- Behavior the source leaves unclear gets an integration test (the `integration-tests` skill).
