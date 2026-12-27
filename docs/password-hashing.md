# Password hashing

**Use SHA-256 only for app-generated random secrets (≥ 32 random bytes). If users can ever choose their own passwords, switch back to a slow salted KDF such as bcrypt—complexity rules are not enough.**

## Why SHA-256 is safe today

The issuing app generates every credential password from at least 32 random bytes (256 bits of entropy) and stores 64 lowercase hex characters of `sha256(password)`:

- **Unbreakable offline:** Guessing 256 random bits is infeasible even against fast SHA-256 (and retains 128 bits of post-quantum security under Grover's algorithm).
- **Safe for Mosquitto's single thread:** Verification runs in microseconds with zero heap allocation and constant-time comparison (`subtle::ConstantTimeEq`). There are no reconnect stalls, no password cache, and no wrong-password CPU DoS vector.

## CLI testing without typing secrets

Generated secrets are long on purpose—don't type them on the command line (which also leaks them into shell history and `ps`). `mosquitto_pub` and `mosquitto_sub` automatically load default options from `~/.config/mosquitto_pub` and `~/.config/mosquitto_sub` (`$XDG_CONFIG_HOME/...` if set).

1. **Create `~/.config/mosquitto_pub`** with one flag per line (`#` starts a comment):

   ```text
   -h broker.example.com
   -p 8883
   -u cli-user
   -P <generated-secret>
   ```

2. **Lock down permissions and share it with `mosquitto_sub`:**

   ```bash
   chmod 600 ~/.config/mosquitto_pub
   ln -sf ~/.config/mosquitto_pub ~/.config/mosquitto_sub
   ```

3. **Run commands without `-u` or `-P`:**

   ```bash
   mosquitto_sub -t 'sensors/#' -v
   mosquitto_pub -t 'cmd/test' -m 'hello'
   ```

- **Override per command:** Any flag passed on the command line overrides the file (e.g., `-h localhost -p 1883`).
- **Multiple profiles (Mosquitto 2.1+):** Put separate files anywhere private (with `chmod 600`) and pass `-o path/to/profile.conf`, which ignores the default config file.

## Why complexity rules still need bcrypt

Even with rules like "≥ 10 characters, 1 uppercase, 1 lowercase, 1 number, 1 special character", **human-chosen passwords are never safe with SHA-256**:

- **Predictable patterns:** Real passwords that satisfy complexity rules (`Summer2026!`, `MyBroker#1`) typically have ~30–45 bits of effective entropy, not the theoretical ~65 bits of uniform random characters.
- **GPU cracking speed:** A single consumer GPU computes tens of billions of SHA-256 hashes per second. Dictionary + rule attacks crack almost every human-chosen 10-character complex password in seconds to minutes if a database backup leaks.
- **No salt:** Plain SHA-256 exposes identical passwords across rows and allows precomputed attacks against common choices.

**Rule of thumb:** If a human can type a password of their own choosing, you **must** use a slow salted KDF (bcrypt, scrypt, or Argon2id).

## What it takes to switch back to bcrypt

Changing the hash algorithm is a **shared-contract change** across the plugin and the issuing app.

### 1. Plugin changes (`skeeter-net`)

1. **Dependencies (`Cargo.toml`):** Replace `subtle` with `bcrypt` (pure Rust, verifies PHP's `$2y$` label, links only glibc; verify with `cargo tree` and `readelf -d`). Avoid Argon2id directly on Mosquitto's single thread unless offloaded, because it is heavy on both CPU and RAM per miss.
2. **Verification + bounded cache (`src/password.rs`):**
   - Replace `password::verify` with a `PasswordCache` that caches **successful** bcrypt checks in memory so reconnects don't stall Mosquitto's single thread (~160–250 ms per cost-12 check).
   - Key the cache on `(username, sha256(password), stored_hash)` so rotating a password immediately invalidates old entries.
   - **Never** cache failures, **never** store plaintext passwords, and **never** derive `Debug` on the cache key.
   - Bound the cache size (e.g., 1024 entries, clearing when full) so memory stays fixed.
   - Treat malformed hashes (`Err(BcryptError)`) as `false` (fail closed).
3. **Plugin state (`src/plugin.rs`):**
   - Hold `passwords: PasswordCache` on `Plugin`.
   - Keep checking `row.enabled` **before** `passwords.verify(...)` so disabled credentials cannot get in via a cache hit.
4. **Tests, fixtures, and docs:**
   - Replace `tests/fixtures/sha256_password.txt` with a throwaway PHP `$2y$12$` hash fixture (`php -r "echo password_hash('test', PASSWORD_BCRYPT, ['cost' => 12]);"`) and update `tests/fixtures/README.md`.
   - Update integration test seed SQL (`mariadb`, `mysql`, `postgres`) with the new fixture hash.
   - Update `docs/table-contract.md`, `README.md`, `docs/performance-ideas.md`, and `.agents/` rules/reviewers.
5. **Broker-level DoS protection (important on a public broker):**
   - Because failed bcrypt checks are never cached, an attacker sending wrong passwords for one valid username can stall Mosquitto's main thread (~5 attempts/sec). Add rate limiting on failed connections (e.g., `fail2ban` or proxy connection limits) before exposing a bcrypt-backed broker to the internet.

### 2. Issuing app changes

- Hash passwords with `password_hash($password, PASSWORD_BCRYPT, ['cost' => 12])` (or the framework's bcrypt hasher) instead of `hash('sha256', $password)`.
- Store the 60-character `$2y$12$...` string in `mosquitto_credentials.password` (column already `VARCHAR(255)`).
- Follow NIST SP 800-63B guidance for user-chosen passwords: prefer minimum length (≥ 12–16 characters) and breached-password checks over rigid character-class rules, and cap input at 72 bytes (bcrypt's truncation limit).

### 3. Rollout options

| Approach | When to use | Steps |
|---|---|---|
| **Flag-day cutover** *(simplest)* | Small number of credentials | 1. Deploy updated app + plugin together. 2. Disconnect existing clients. 3. Reissue/reset all credentials under bcrypt. |
| **Zero-downtime migration** | Large fleet that cannot all be rotated at once | 1. Ship a transitional plugin that dispatches on format (`$2y$` → bcrypt, 64 lowercase hex → SHA-256). 2. Switch the app to write bcrypt and rotate credentials over time. 3. Ship a follow-up plugin release that drops SHA-256. |
