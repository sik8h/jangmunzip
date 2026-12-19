# Download ALZ/EGG test fixtures from EggDotNet (MIT) at a pinned commit
# and verify SHA-256 against SHA256SUMS.txt next to this script.
param([string]$Dest = "crates/jangmunzip-alz-egg/tests/fixtures")
$ErrorActionPreference = "Stop"
$Commit = "78b64f54026a8687dac1cdd4c86eb5fe5abf04ae"
$BaseUrl = if ($env:FIXTURE_BASE_URL) { $env:FIXTURE_BASE_URL } else {
  "https://raw.githubusercontent.com/akolman/EggDotNet/$Commit/src/EggDotNet.Tests/test_files"
}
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
  Invoke-WebRequest "$BaseUrl/$name" -OutFile "$out.tmp"
  if ((Get-FileHash "$out.tmp" -Algorithm SHA256).Hash.ToLower() -eq $hash) {
    Move-Item -Force "$out.tmp" $out; Write-Host "ok $name"
  } else {
    Write-Error "SHA-256 MISMATCH: $name"; Remove-Item "$out.tmp"; $fail = 1
  }
}
exit $fail
