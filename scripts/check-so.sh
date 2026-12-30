#!/usr/bin/env bash
# Checks a built plugin before release: an ELF shared object, glibc-only dependencies,
# and exactly the three plugin exports. Prints the newest glibc symbol version it needs.
set -euo pipefail

so="${1:?usage: check-so.sh path/to/libmosquitto_auth.so}"

if ! file "$so" | grep -q "ELF .* shared object"; then
    echo "not an ELF shared object: $so"
    exit 1
fi

# Every NEEDED library must be part of glibc (or gcc's unwinder, which every Ubuntu has).
needed=$(readelf -d "$so" | awk '/NEEDED/ { gsub(/[][]/, "", $NF); print $NF }')
bad=$(echo "$needed" | grep -vE '^(libc\.so\.6|libm\.so\.6|libgcc_s\.so\.1|ld-linux.*)$' || true)
if [ -n "$bad" ]; then
    echo "unexpected NEEDED libraries:"
    echo "$bad"
    exit 1
fi

# Exactly the three plugin entry points, nothing else under mosquitto_.
exports=$(nm -D --defined-only "$so" | awk '$3 ~ /^mosquitto_/ { print $3 }' | sort | tr '\n' ' ')
want="mosquitto_plugin_cleanup mosquitto_plugin_init mosquitto_plugin_version "
if [ "$exports" != "$want" ]; then
    echo "unexpected exports: $exports"
    exit 1
fi

glibc=$(objdump -T "$so" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1)
echo "ok: needs $glibc or newer"
