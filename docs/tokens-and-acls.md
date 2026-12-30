# Tokens and ACLs

Your web app writes the rules and signs the tokens, and the plugin checks them. **Both sides have to follow this page
exactly**, because any mismatch is a refused login or a message that never arrives.

The tables themselves are in [the table contract](table-contract.md).

## ACL rules

An ACL is a JSON list. A password login's list is in its row's `acl` column, and a token carries its own in the `acl`
claim:

```json
[
  {"pattern": "sensors/#", "access": "read"},
  {"pattern": "commands/+/set", "access": "write"}
]
```

- **`pattern`** is an MQTT topic filter. `+` matches one level, and `#` matches everything below. A pattern that starts
  with a wildcard doesn't match `$SYS` topics.
- **`access`** is `read` (receive), `write` (publish) or `readwrite`.
- **No match means no access.** Rules only allow. There's no "deny" rule, and their order doesn't matter.
- **One bad rule spoils the list.** An unknown `access` value, a missing key or an extra key makes the whole list
  invalid.
- **There's no `%u` or `%c` substitution.** Write each login's own topics into its list.

| The list is | A password login | A token login |
|---|---|---|
| Empty (`[]`) | Connects, but can't read or write | Connects, but can't read or write |
| Missing or invalid | Connects, but can't read or write | Refused |

**Subscribing always succeeds.** The plugin filters the messages, not the subscription. So a client can subscribe to `#`
and get only what its `read` rules allow, retained messages included.

## Token secret

The secret signs every token. The app creates it and keeps it in the
[token secret table](table-contract.md#token-secret-table).

- It's 32 random bytes, base64url-encoded without padding, which makes 43 characters.
- **The signing key is that string as it is.** Don't decode it first.
- Its `kid` (key id) is the first 16 hex characters of the string's SHA-256.

**To rotate it, replace the row's value in one statement.** Within `revalidate_interval`, the plugin disconnects every
token client and refuses tokens signed with the old secret. Password logins aren't affected.

**Without a secret, nobody gets in**, password logins included. So create it before you start the broker with the
plugin.

## Tokens

A token is a JWT signed with HS256. The client sends it as the MQTT password, with a username made of
`token_username_prefix` and an id, such as `web-42`.

The header has these three fields:

| Field | Value |
|---|---|
| `alg` | `HS256`. The plugin refuses every other algorithm, `none` included |
| `typ` | `JWT` |
| `kid` | The current secret's `kid` |

| Claim | Required | Value |
|---|---|---|
| `iss` | Yes | The `token_issuer` option |
| `aud` | Yes | The `token_audience` option |
| `sub` | Yes | The exact username the client connects with |
| `exp` | Yes | When it expires, in Unix seconds. 60 seconds of clock difference are allowed |
| `acl` | Yes | The [ACL rules](#acl-rules) |
| `iat` | No | When it was issued, in Unix seconds |

The plugin ignores any other claim.

**A connected client keeps its connection after `exp`, but can't read or write any more.** So have the browser fetch a
new token and reconnect before the old one expires.

**One user's tokens can't be revoked on their own.** A copied token works until it expires or the secret is rotated, so
keep `exp` short.

## Example: issuing a token in PHP

```php
function base64url(string $bytes): string
{
    return rtrim(strtr(base64_encode($bytes), '+/', '-_'), '=');
}

function newTokenSecret(): string
{
    return base64url(random_bytes(32));
}

function issueToken(string $secret, string $username, array $acl, int $now, int $ttl): string
{
    $header = [
        'alg' => 'HS256',
        'typ' => 'JWT',
        'kid' => substr(hash('sha256', $secret), 0, 16),
    ];
    $claims = [
        'iss' => 'example.com',
        'aud' => 'mqtt',
        'sub' => $username,
        'iat' => $now,
        'exp' => $now + $ttl,
        'acl' => $acl,
    ];

    $input = base64url(json_encode($header)) . '.' . base64url(json_encode($claims));

    return $input . '.' . base64url(hash_hmac('sha256', $input, $secret, true));
}
```

Any JWT library works too, as long as it lets you set `kid`. To check yours,
[`token_secret_fixture.json`](../tests/fixtures/token_secret_fixture.json) has a fake secret, its `kid` and a token
signed with it.
