# Development

The plugin runs on Linux, so build and test it in the Ubuntu dev container. You need Docker and nothing else.

## Dev container

Run these from the repo root.

1. Build the image once, and again after `docker/dev/Dockerfile` changes:

   ```bash
   docker build -t skeeter-dev docker/dev
   ```

2. Open a shell in it:

   ```bash
   docker run --rm -it --name skeeter \
     -v "$PWD":/work -v skeeter-cargo:/root/.cargo/registry \
     skeeter-dev bash
   ```

3. Open a second shell in the same container, for example to run a client next to the broker:

   ```bash
   docker exec -it skeeter bash
   ```

- **The repo is mounted at `/work`.** Anything outside it is lost when the shell exits.
- **Build output goes to `target/linux/`**, apart from the host's `target/`.
- **`skeeter-cargo`** is a volume that keeps downloaded crates between runs.

## Check a change

Inside the container:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release --locked
scripts/check-so.sh target/linux/release/libmosquitto_auth.so
```

`cargo test` runs the unit tests, which need no broker or database. `check-so.sh` checks that the library links only
glibc and exports only the plugin's three functions.

## Pull requests

GitHub runs the format check, clippy and the unit tests on Ubuntu 24.04 and 26.04 when a pull request opens, gets a
push, or is marked ready for review. Drafts are skipped. It doesn't run the integration tests, so run those yourself
after changing how logins, ACLs, rechecks or the database work.

## Integration tests

These run the built plugin in a real Mosquitto broker, against MariaDB, MySQL and PostgreSQL. Run them on the host, from
the repo root. They take about three minutes:

```bash
tests/integration/run.sh              # everything
tests/integration/run.sh some_test    # only tests whose name contains this
```

The script builds the plugin, starts the databases and brokers, runs the tests and removes everything. If a test fails,
it leaves them running so you can look at the logs, and prints how to stop them.

## Building without the container

On the Ubuntu release you'll run it on, with [Rust](https://rustup.rs) installed:

```bash
sudo apt install mosquitto-dev libmosquitto-dev clang libclang-dev pkg-config build-essential
cargo build --release --locked
sudo install -D -m 0644 target/release/libmosquitto_auth.so /usr/local/lib/mosquitto/libmosquitto_auth.so
```

The Cargo features `mysql` and `postgres` pick the database support. Both are on by default.

On macOS, the code compiles if Mosquitto's headers are installed. That's enough for an editor, but the result can't run
in a Linux broker.

## Releases

Pushing a `v*` tag builds a release: one `.so` per supported Ubuntu, each checked and loaded into that Ubuntu's own
Mosquitto first, plus `SHA256SUMS`. The workflow is in `.github/workflows/release.yml`.

The Rust version is pinned in `rust-toolchain.toml` and `docker/dev/Dockerfile`. Change both together, and rebuild the
image.

AI coding agents get their instructions from [`AGENTS.md`](../AGENTS.md).
