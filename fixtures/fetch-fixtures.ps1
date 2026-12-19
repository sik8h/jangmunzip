# Download ALZ/EGG test fixtures from EggDotNet (MIT) at a pinned commit
# and verify SHA-256 against SHA256SUMS.txt next to this script.
# raw.githubusercontent.com occasionally returns 403 (rate limiting on
# shared CI runner IPs), so each file is tried against three mirrors of
# the same pinned commit with retries; the SHA-256 check is the gate.
param([string]$Dest = "crates/jangmunzip-alz-egg/tests/fixtures")
$ErrorActionPreference = "Stop"
$Commit = "78b64f54026a8687dac1cdd4c86eb5fe5abf04ae"
$Mirrors = @(
  "https://raw.githubusercontent.com/akolman/EggDotNet/$Commit/src/EggDotNet.Tests/test_files",
  "https://github.com/akolman/EggDotNet/raw/$Commit/src/EggDotNet.Tests/test_files",
  "https://cdn.jsdelivr.net/gh/akolman/EggDotNet@$Commit/src/EggDotNet.Tests/test_files"
)
if ($env:FIXTURE_BASE_URL) { $Mirrors = @($env:FIXTURE_BASE_URL) }
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
New-Item -ItemType Directory -Force $Dest | Out-Null
$fail = 0
foreach ($line in Get-Content (Join-Path $ScriptDir "SHA256SUMS.txt")) {
  $hash, $name = $line -split '\s+', 2
  if (Test-Path (Join-Path $ScriptDir "small/$name.b64")) { continue }
  $out = Join-Path $Dest $name
  if ((Test-Path $out) -and ((Get-FileHash $out -Algorithm SHA256).Hash.ToLower() -eq $hash)) {
    Write-Host "ok (cached) $name"; continue
  }
  Write-Host "fetch $name"
  $done = $false
  foreach ($base in $Mirrors) {
    for ($attempt = 1; $attempt -le 3 -and -not $done; $attempt++) {
      try {
        Invoke-WebRequest "$base/$name" -OutFile "$out.tmp" `
          -Headers @{ "User-Agent" = "jangmunzip-fixture-fetch/1.0" }
        if ((Get-FileHash "$out.tmp" -Algorithm SHA256).Hash.ToLower() -eq $hash) {
          Move-Item -Force "$out.tmp" $out; $done = $true
        }
      } catch { }
      if (-not $done) {
        Remove-Item -Force -ErrorAction SilentlyContinue "$out.tmp"
        Start-Sleep -Seconds ($attempt * 2)
      }
    }
    if (-not $done) { Write-Host "mirror failed, trying next: $base/$name" }
  }
  if ($done) { Write-Host "ok $name" } else {
    Write-Host "FETCH FAILED (all mirrors): $name"; $fail = 1
  }
}
exit $fail
