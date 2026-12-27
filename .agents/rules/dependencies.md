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

- The release `.so` links only glibc (`libc.so.6`, `libm`, `libgcc_s`, the loader). `readelf -d` on a release build
  is the check. One stray `libssl` or `libz` breaks installs on other Ubuntu releases.
- Turn off the `mysql` crate's default features (native-tls, the zlib backend) and use its pure-Rust set. Use no TLS
  features on `postgres`. Feature names change, so check the crate's docs at the locked version.
- `jsonwebtoken` with HS256 only. Password verification uses `sha2` + `subtle` (constant-time compare) against 64-char
  lowercase hex SHA-256 hashes.
- Only depend on a Mosquitto plugin crate if it's maintained and covers plugin API v5. Otherwise bindgen or hand-written
  bindings.
- `build.rs` runs bindgen over `mosquitto_broker.h`, `mosquitto_plugin.h` and `mosquitto.h` from `mosquitto-dev`. Don't
  vendor the headers: the build must use the target release's headers.
- `crate-type = ["cdylib"]` (plus `rlib` if tests need it). The library name must stay `mosquitto_auth`, so the file is
  `libmosquitto_auth.so`.
- Releases build with `--locked`. Commit `Cargo.lock`.
