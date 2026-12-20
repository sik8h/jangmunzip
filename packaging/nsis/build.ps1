# 장문집 NSIS 설치판 빌드 (Windows)
# 전제: NSIS 3.x(makensis)가 PATH에 있고, release EXE와 아이콘이 준비됨.
# 사용법: pwsh packaging/nsis/build.ps1 [-Version 0.1.2]
param([string]$Version = "0.1.2")
$ErrorActionPreference = "Stop"
$root = Resolve-Path (Join-Path $PSScriptRoot "..\..")
$exe = Join-Path $root "target\release\jangmunzip.exe"
$icon = Join-Path $root "crates\jangmunzip-app\assets\jangmunzip.ico"
if (-not (Test-Path $exe)) { throw "release EXE 없음: $exe (먼저 cargo build --release --locked)" }
if (-not (Test-Path $icon)) {
  # CI와 동일: 아이콘은 소스에서 생성 (.ico는 저장소에 없음)
  pip install Pillow
  python (Join-Path $root "tools\make-icon.py")
}
Push-Location $PSScriptRoot
try {
  makensis "/DVERSION=$Version" jangmunzip.nsi
  if ($LASTEXITCODE -ne 0) { throw "makensis 실패: $LASTEXITCODE" }
  $out = "JangmunZip-$Version-setup-x64.exe"
  $size = (Get-Item $out).Length
  $hash = (Get-FileHash $out -Algorithm SHA256).Hash
  "설치 파일: $out"
  "용량: $size bytes ($([math]::Round($size / 1MB, 2)) MB)"
  "SHA-256: $hash"
} finally { Pop-Location }
