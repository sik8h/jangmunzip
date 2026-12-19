# Build the shell DLL and the sparse identity package.
# Run on Windows with Rust (MSVC target) + Windows SDK (makeappx/signtool).
# Signing is optional here; pass -Pfx/-PfxPassword for a signed package.
param(
    [string]$Pfx,
    [string]$PfxPassword,
    [string]$OutDir = "$PSScriptRoot\..\dist"
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path "$PSScriptRoot\.."

Push-Location $root
try {
    cargo build --release --target x86_64-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
} finally { Pop-Location }

New-Item -ItemType Directory -Force $OutDir | Out-Null
Copy-Item "$root\target\x86_64-pc-windows-msvc\release\jangmunzip_shell.dll" $OutDir -Force

# Stage the sparse package layout (manifest only; binaries stay external).
$stage = Join-Path $OutDir 'sparse-stage'
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item "$root\sparse\AppxManifest.xml" $stage -Force

$msix = Join-Path $OutDir 'JangmunZip.Shell.identity.msix'
makeappx pack /o /d $stage /nv /p $msix
if ($LASTEXITCODE -ne 0) { throw "makeappx failed" }

if ($Pfx) {
    # Publisher in AppxManifest.xml must equal the certificate Subject.
    signtool sign /fd SHA256 /f $Pfx /p $PfxPassword $msix
    if ($LASTEXITCODE -ne 0) { throw "signtool failed" }
    Write-Host "Signed: $msix"
} else {
    Write-Warning "Unsigned package: end users cannot register it. Sign with a trusted certificate (see README)."
}
Write-Host "DLL:  $OutDir\jangmunzip_shell.dll"
Write-Host "MSIX: $msix"
