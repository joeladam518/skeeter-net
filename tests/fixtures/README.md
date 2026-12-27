# Test fixtures

Every value here is a **fake, throwaway test value**. None is used anywhere real. Don't regenerate these files: tests
depend on them byte for byte.

| File | What it is | How it was made |
|---|---|---|
| `token_secret_fixture.json` | A random token secret, its `kid`, and a token signed with it | A PHP script following the token contract: `random_bytes`, `hash('sha256')`, `hash_hmac('sha256')`, the way the issuing app does it |
| `sha256_password.txt` | A 64-character lowercase hex SHA-256 hash of the password `test` | `php -r "echo hash('sha256', 'test');"` |
