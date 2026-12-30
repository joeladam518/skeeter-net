---
name: container-build
description: Build and unit-test the plugin in an Ubuntu container with mosquitto-dev, then check the .so's linked libraries and exports. Use before calling any change to the crate done, and whenever a build on macOS would be misleading. Not for the docker compose integration suite (use integration-tests).
---

# Build in a container

The `.so` only means something when built against the target Ubuntu's `mosquitto-dev` headers. macOS can't load it
into a broker, so a Mac build proves only that the code compiles.

If the repo has a script or compose service for this, use it and skip to **Check the output**. The steps below are the
spec's recipe, for until one exists.

## Build

Pick a supported release: `ubuntu:24.04` or `ubuntu:26.04`. Build both when touching FFI, `build.rs` or dependencies.

```bash
docker run --rm -v "$PWD":/src -w /src ubuntu:24.04 bash -euc '
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  apt-get install -y -qq mosquitto-dev libmosquitto-dev clang libclang-dev pkg-config build-essential curl ca-certificates binutils
  curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal
  . "$HOME/.cargo/env"
  rustup component add clippy rustfmt
  cargo fmt --check
  cargo clippy --all-targets -- -D warnings
  cargo test
  cargo build --release --locked
'
```

- Use a separate target dir for the container (`CARGO_TARGET_DIR=/src/target/linux-24.04`) if host builds share
  `target/`, or the two will fight over artifacts.
- Installing Rust each run is slow. A cached image is fine once the repo has a Dockerfile for it.

## Check the output

```bash
readelf -d target/release/libmosquitto_auth.so | grep NEEDED
nm -D --defined-only target/release/libmosquitto_auth.so | grep mosquitto_plugin_
```

- `NEEDED` lists only `libc.so.6`, `libm.so.6`, `libgcc_s.so.1` and the loader. Anything else (`libssl`, `libz`,
  `libmysqlclient`) means a dependency feature pulled in a C library. Fix the features.
- The three exports are `mosquitto_plugin_version`, `mosquitto_plugin_init` and `mosquitto_plugin_cleanup`.

## Report

Say which Ubuntu image you built on, whether fmt, clippy and tests passed, and paste the `NEEDED` lines.
