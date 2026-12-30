---
trigger: glob
description: "Limits on crates and on what the release library may link to."
globs: "**/Cargo.toml, **/Cargo.lock, **/build.rs, **/.cargo/**"
paths:
  - "Cargo.toml"
  - "Cargo.lock"
  - "build.rs"
  - ".cargo/**"
---

# Dependencies and linking

- The release `.so` links only glibc (`libc.so.6`, `libm`, `libgcc_s`, the loader). `scripts/check-so.sh` checks
  it. One stray `libssl` or `libz` breaks installs on other servers.
- Turn off the `mysql` crate's default features (native-tls, the zlib backend) and use its pure-Rust set. Use no TLS
  features on `postgres`. Feature names change, so check the crate's docs at the locked version.
- `build.rs` runs bindgen over the headers from `mosquitto-dev` and `libmosquitto-dev` (which has `mosquitto.h`). Don't
  vendor them: the build must use the target release's headers.
- The library name must stay `mosquitto_auth`, so the file is `libmosquitto_auth.so`.
- Releases build with `--locked`. Commit `Cargo.lock`.
