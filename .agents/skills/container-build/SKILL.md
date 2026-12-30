---
name: container-build
description: Build and unit-test the plugin in an Ubuntu container with mosquitto-dev, then check the .so's linked libraries and exports. Use before calling any change to the crate done, and whenever a build on macOS would be misleading. Not for the docker compose integration suite (use integration-tests).
---

# Build in a container

The `.so` only means something when built against the target Ubuntu's `mosquitto-dev` headers. macOS can't load it
into a broker, so a Mac build proves only that the code compiles.

## Build

`docker/dev/Dockerfile` builds the image (`docs/development.md`). Test on 24.04, and on 26.04 too when touching FFI,
`build.rs` or dependencies.

```bash
docker run --rm -v "$PWD":/work -v skeeter-cargo:/root/.cargo/registry skeeter-dev bash -euc '
  cargo fmt --check
  cargo clippy --all-targets -- -D warnings
  cargo test
  cargo build --release --locked
  scripts/check-so.sh target/linux/release/libmosquitto_auth.so
'
```

For 26.04, build the image with `docker build --build-arg UBUNTU=26.04 -t skeeter-dev:26.04 docker/dev`. Then run the
same with that image, `-e CARGO_TARGET_DIR=/work/target/linux-26.04` and that folder's `.so`.

## Check the output

`scripts/check-so.sh` prints `ok` and the oldest glibc the `.so` loads on. When it fails:

- **`unexpected NEEDED libraries`** (`libssl`, `libz`, `libmysqlclient`): a dependency feature pulled in a C library.
  Fix the features. Never widen the script's list.
- **`unexpected exports`**: only `mosquitto_plugin_version`, `mosquitto_plugin_init` and `mosquitto_plugin_cleanup` may
  be exported.

## Report

Say which Ubuntu image you built on, whether fmt, clippy and tests passed, and paste the script's output.
