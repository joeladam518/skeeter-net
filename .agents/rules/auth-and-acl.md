---
trigger: glob
description: "How login, token and ACL decisions are made, and the cases that are easy to get wrong."
globs: "**/src/**, **/tests/**"
paths:
  - "src/**"
  - "tests/**"
---

# Auth and ACL decisions

`docs/how-it-works.md` has every decision in order, and `docs/tokens-and-acls.md` has the token and rule formats. This
file lists what's easy to get wrong.

## Return values

| Situation | Return |
|---|---|
| No token secret (no row, or an empty one) | Deny every login and every ACL check. Never defer |
| Token login (username starts with `token_username_prefix`) | Valid, or `MOSQ_ERR_AUTH`. Never defer, never touch the DB |
| Password login, row not found | `MOSQ_ERR_PLUGIN_DEFER` only when `defer_unknown` is `true`, else `MOSQ_ERR_AUTH` |
| Password login, row disabled or hash mismatch | `MOSQ_ERR_AUTH`. Never defer, or a same-named `password_file` entry gets in |
| Database error, timeout or bad row | `MOSQ_ERR_AUTH` |
| ACL check, client has no plugin state | `MOSQ_ERR_PLUGIN_DEFER` |
| ACL check, token client past `exp` (with leeway) | `MOSQ_ERR_ACL_DENIED` |
| ACL `SUBSCRIBE` / `UNSUBSCRIBE` | Allow. `READ` filters deliveries |

## Tokens

- Pin HS256, and reject any other `alg` before checking the signature. The token never picks the algorithm.
- The HMAC key is the trimmed secret string as bytes. Don't base64-decode it.

## ACL rules

- Match with the broker's `mosquitto_topic_matches_sub`, behind a seam so unit tests can use a Rust matcher that agrees
  with it.
- Anything invalid makes the whole list deny. Never skip a bad rule and keep the rest.

## Password hashes

- A stored hash is exactly 64 lowercase hex characters. Reject anything else, and compare in constant time
  (`subtle::ConstantTimeEq`).
- Check `enabled` before the password.

## Ticks

- Work runs every `revalidate_interval` seconds, not on every tick.
- An error reading the secret keeps the one in memory. An error rechecking a row keeps the client.
- Release the state lock before kicking. A kick calls the DISCONNECT callback before it returns.
- Log a "secret present" or "secret missing" change once, not every tick.
