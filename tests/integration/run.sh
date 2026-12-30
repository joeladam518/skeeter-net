#!/usr/bin/env bash
# Build the plugin, start the test stack, run the integration tests, and tear it all down.
# Run from the repo root: tests/integration/run.sh [test name filter]
set -euo pipefail

compose="docker compose -f tests/integration/compose.yaml"

# The brokers load the release build, so build it first (in the runner's image).
$compose run --rm --no-deps runner cargo build --release

# Start fresh: new databases, a new secret, empty logs.
$compose down --volumes
$compose up --detach --wait

status=0
$compose run --rm runner \
  cargo test --test integration -- --ignored --test-threads=1 "$@" || status=$?

if [ "$status" -ne 0 ]; then
  echo "Tests failed. Broker logs: $compose logs broker-mariadb (and the others)"
  echo "The stack is still up for debugging. Stop it with: $compose down --volumes"
  exit "$status"
fi
$compose down --volumes
