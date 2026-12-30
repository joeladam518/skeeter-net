---
trigger: glob
description: "CI and release asset conventions."
globs: "**/.github/**, **/scripts/**, **/ci/**"
paths:
  - ".github/**"
  - "scripts/**"
  - "ci/**"
---

# CI and releases

Install scripts build the asset name from the host, so the format can't drift.

- A `v*` tag builds one asset per supported Ubuntu release in a pinned container (`ubuntu:24.04`, `ubuntu:26.04`),
  never on the runner image directly. Each uses its own release's `mosquitto-dev`.
- Asset names are fixed: `mosquitto-auth-<version>-ubuntu<release>-<arch>.so`, plus one `SHA256SUMS` covering all of
  them. `<version>` is the tag with its `v`, `<release>` is `lsb_release -rs` and `<arch>` is `uname -m` (`x86_64`).
- Before uploading: unit tests and `scripts/check-so.sh` pass, and the distro's `mosquitto` loads the `.so` past `init`
  with `ci/load-test.conf`.
- The Rust version is pinned in `rust-toolchain.toml` and `docker/dev/Dockerfile`. Change both together.
- Pin action versions. Keep workflow permissions to what the job needs (`contents: write` only on the release job).
- No deployment steps, hostnames or secrets for a real server in a workflow.
- Adding an arm64 job (`ubuntu-24.04-arm`) or dropping a release from the matrix is the maintainer's call.
