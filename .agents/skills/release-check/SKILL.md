---
name: release-check
description: Prepare and verify a release before the maintainer tags it, covering the version, changelog, release workflow, asset names and the checks install scripts rely on. Use when asked to get a release ready or to check a release's assets. Never tags or pushes.
---

# Release check

The maintainer tags and pushes. This skill gets everything ready and verifies what the workflow will produce.

## Before the tag

1. `Cargo.toml`'s version matches the planned tag (`v1.2.3` means `1.2.3`). `Cargo.lock` is up to date.
2. `cargo fmt --check`, clippy and unit tests pass, and the `container-build` skill passes on every Ubuntu in the
   release matrix.
3. The integration suite passes for all three drivers.
4. Anything that changes an install (options, file permissions, grants, the asset name) is called out in the changelog
   and listed for the maintainer.
5. The `public-safety-reviewer` agent passes over everything since the last tag.

## The workflow

Check `.github/workflows/` against `.agents/rules/release.md`:

- It triggers on `v*` tags and builds in pinned `ubuntu:<release>` containers.
- Asset names are `mosquitto-auth-<version>-ubuntu<release>-<arch>.so`, where `<version>` includes the `v`
  (`mosquitto-auth-v1.0.0-ubuntu24.04-x86_64.so`).
- `SHA256SUMS` covers every asset, in `sha256sum` format, so `sha256sum -c --ignore-missing` works.
- The `readelf`, `nm` and broker-load checks run before upload.

## After the run

If the maintainer asks, download the assets with `gh release download <tag>`, run `sha256sum -c SHA256SUMS`, and repeat
the `readelf` and `nm` checks on each `.so`. Report what passed.
