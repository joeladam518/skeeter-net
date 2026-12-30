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
5. The docs match the release: `docs/configuration.md`, the install step in
   `docs/getting-started.md` and the changelog's date.
6. The `public-safety-reviewer` agent passes over everything since the last tag.

## The workflow

Check `.github/workflows/release.yml` against `.agents/rules/release.md`, line by line. `SHA256SUMS` must cover every
asset, in `sha256sum` format, so `sha256sum -c --ignore-missing` works.

## After the run

If the maintainer asks, download the assets with `gh release download <tag>`, run `sha256sum -c SHA256SUMS`, and run
`scripts/check-so.sh` on each `.so`. Report what passed.
