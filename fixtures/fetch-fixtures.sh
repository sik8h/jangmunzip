#!/usr/bin/env bash
# Download ALZ/EGG test fixtures from EggDotNet (MIT) at a pinned commit
# and verify SHA-256 against SHA256SUMS.txt next to this script.
# Fixtures are NOT stored in this repository (24MB of binaries);
# small fixtures (<=20KB) are committed as base64 under fixtures/small/.
set -euo pipefail

COMMIT="78b64f54026a8687dac1cdd4c86eb5fe5abf04ae"
BASE_URL="${FIXTURE_BASE_URL:-https://raw.githubusercontent.com/akolman/EggDotNet/${COMMIT}/src/EggDotNet.Tests/test_files}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEST="${1:-crates/jangmunzip-alz-egg/tests/fixtures}"
mkdir -p "$DEST"

fail=0
while read -r hash name; do
  # Skip fixtures already committed as base64 (decoded by the test helper).
  if [ -f "$SCRIPT_DIR/small/${name}.b64" ]; then
    continue
  fi
  out="$DEST/$name"
  if [ -f "$out" ] && echo "$hash  $out" | sha256sum -c - >/dev/null 2>&1; then
    echo "ok (cached) $name"
    continue
  fi
  echo "fetch $name"
  curl -fsSL "$BASE_URL/$name" -o "$out.tmp"
  if echo "$hash  $out.tmp" | sha256sum -c - >/dev/null 2>&1; then
    mv "$out.tmp" "$out"
    echo "ok $name"
  else
    echo "SHA-256 MISMATCH: $name" >&2
    rm -f "$out.tmp"
    fail=1
  fi
done < "$SCRIPT_DIR/SHA256SUMS.txt"

exit "$fail"
