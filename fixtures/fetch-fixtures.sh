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
#
# Mirror order: jsDelivr first (CDN, fastest in local measurement and not
# subject to GitHub raw rate limits; its per-file GitHub limit is 20MB and
# the largest fixture here is ~2.5MB), then raw.githubusercontent.com,
# then github.com/raw. Downloads run 4-way parallel with connect/total
# timeouts and a stall abort so one hung mirror cannot stall the job.
set -uo pipefail

COMMIT="78b64f54026a8687dac1cdd4c86eb5fe5abf04ae"
MIRRORS=(
  "https://cdn.jsdelivr.net/gh/akolman/EggDotNet@${COMMIT}/src/EggDotNet.Tests/test_files"
  "https://raw.githubusercontent.com/akolman/EggDotNet/${COMMIT}/src/EggDotNet.Tests/test_files"
  "https://github.com/akolman/EggDotNet/raw/${COMMIT}/src/EggDotNet.Tests/test_files"
)
if [ -n "${FIXTURE_BASE_URL:-}" ]; then
  MIRRORS=("$FIXTURE_BASE_URL")
fi
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEST="${1:-crates/jangmunzip-alz-egg/tests/fixtures}"
mkdir -p "$DEST"
JOBS="${FIXTURE_JOBS:-4}"

fetch_one() {
  # $1 = file name, $2 = output path, $3 = expected sha256
  local name="$1" out="$2" hash="$3" base attempt http rc
  for base in "${MIRRORS[@]}"; do
    for attempt in 1 2 3; do
      http="$(curl -fsSL \
          --connect-timeout 15 --max-time 180 \
          --speed-limit 1024 --speed-time 30 \
          --retry 2 --retry-delay 2 --retry-all-errors \
          -A "jangmunzip-fixture-fetch/1.0" \
          -w '%{http_code}' \
          "$base/$name" -o "$out.tmp.$$" 2>"$out.err.$$")"
      rc=$?
      if [ "$rc" -eq 0 ] \
        && echo "$hash  $out.tmp.$$" | sha256sum -c - >/dev/null 2>&1; then
        mv "$out.tmp.$$" "$out"
        rm -f "$out.err.$$"
        echo "ok $name"
        return 0
      fi
      echo "retry $name mirror=$base attempt=$attempt curl_rc=$rc http=${http:-none} $(tail -c 200 "$out.err.$$" 2>/dev/null | tr '\n' ' ')" >&2
      rm -f "$out.tmp.$$" "$out.err.$$"
      sleep $((attempt * 2))
    done
    echo "mirror failed, trying next: $base/$name" >&2
  done
  echo "FETCH FAILED (all mirrors): $name" >&2
  return 1
}

# Collect the work list first (skip base64-committed and cached files).
declare -a todo_names=() todo_hashes=()
while read -r hash name; do
  # Strip a possible CR so a CRLF checkout cannot poison names/hashes.
  name="${name%$'\r'}"; hash="${hash%$'\r'}"
  [ -n "$name" ] || continue
  if [ -f "$SCRIPT_DIR/small/${name}.b64" ]; then
    continue
  fi
  out="$DEST/$name"
  if [ -f "$out" ] && echo "$hash  $out" | sha256sum -c - >/dev/null 2>&1; then
    echo "ok (cached) $name"
    continue
  fi
  todo_names+=("$name")
  todo_hashes+=("$hash")
done < "$SCRIPT_DIR/SHA256SUMS.txt"

fail=0
running=0
declare -a pids=()
for i in "${!todo_names[@]}"; do
  echo "fetch ${todo_names[$i]}"
  fetch_one "${todo_names[$i]}" "$DEST/${todo_names[$i]}" "${todo_hashes[$i]}" &
  pids+=($!)
  running=$((running + 1))
  if [ "$running" -ge "$JOBS" ]; then
    # Wait for the oldest job; record its failure without aborting others.
    if ! wait "${pids[0]}"; then fail=1; fi
    pids=("${pids[@]:1}")
    running=$((running - 1))
  fi
done
for pid in "${pids[@]}"; do
  if ! wait "$pid"; then fail=1; fi
done

exit "$fail"
