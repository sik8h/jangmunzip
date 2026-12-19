#!/usr/bin/env bash
# Download ALZ/EGG test fixtures from EggDotNet (MIT) at a pinned commit
# and verify SHA-256 against SHA256SUMS.txt next to this script.
# Fixtures are NOT stored in this repository (24MB of binaries);
# small fixtures (<=20KB) are committed as base64 under fixtures/small/.
#
# raw.githubusercontent.com occasionally returns 403 (rate limiting on
# shared CI runner IPs), so each file is tried against three mirrors of
# the same pinned commit with retries. The SHA-256 check is the gate:
# a mirror serving anything else is rejected.
set -euo pipefail

COMMIT="78b64f54026a8687dac1cdd4c86eb5fe5abf04ae"
MIRRORS=(
  "https://raw.githubusercontent.com/akolman/EggDotNet/${COMMIT}/src/EggDotNet.Tests/test_files"
  "https://github.com/akolman/EggDotNet/raw/${COMMIT}/src/EggDotNet.Tests/test_files"
  "https://cdn.jsdelivr.net/gh/akolman/EggDotNet@${COMMIT}/src/EggDotNet.Tests/test_files"
)
if [ -n "${FIXTURE_BASE_URL:-}" ]; then
  MIRRORS=("$FIXTURE_BASE_URL")
fi
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEST="${1:-crates/jangmunzip-alz-egg/tests/fixtures}"
mkdir -p "$DEST"

fetch_one() {
  # $1 = file name, $2 = output path, $3 = expected sha256
  local name="$1" out="$2" hash="$3" base attempt
  for base in "${MIRRORS[@]}"; do
    for attempt in 1 2 3; do
      if curl -fsSL --retry 2 --retry-delay 2 \
          -A "jangmunzip-fixture-fetch/1.0" \
          "$base/$name" -o "$out.tmp" 2>/dev/null \
        && echo "$hash  $out.tmp" | sha256sum -c - >/dev/null 2>&1; then
        mv "$out.tmp" "$out"
        return 0
      fi
      rm -f "$out.tmp"
      sleep $((attempt * 2))
    done
    echo "mirror failed, trying next: $base/$name" >&2
  done
  return 1
}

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
  if fetch_one "$name" "$out" "$hash"; then
    echo "ok $name"
  else
    echo "FETCH FAILED (all mirrors): $name" >&2
    fail=1
  fi
done < "$SCRIPT_DIR/SHA256SUMS.txt"

exit "$fail"
