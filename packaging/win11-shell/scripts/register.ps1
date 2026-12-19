# Register/unregister the sparse identity package (per-user, no admin).
# The external location must be the folder containing BOTH
# jangmunzip.exe and jangmunzip_shell.dll. Moving that folder afterwards
# breaks the menu until re-registration.
param(
    [Parameter(Mandatory = $true)][string]$InstallDir,
    [string]$Msix = "$PSScriptRoot\..\dist\JangmunZip.Shell.identity.msix",
    [switch]$Unregister
)
$ErrorActionPreference = 'Stop'

if ($Unregister) {
    Get-AppxPackage -Name 'Jangmunin.JangmunZip.Shell' | Remove-AppxPackage
    Write-Host 'Unregistered.'
    exit 0
}

$install = (Resolve-Path $InstallDir).Path
foreach ($name in 'jangmunzip.exe', 'jangmunzip_shell.dll') {
    if (-not (Test-Path (Join-Path $install $name))) {
        throw "$name not found in $install"
    }
}
# Assets referenced by the manifest resolve from the external location.
# Missing logos do not block registration in current Windows builds,
# but ship Assets\*.png with the installer to be safe.

Add-AppxPackage -Path (Resolve-Path $Msix).Path -ExternalLocation $install
Write-Host "Registered with external location: $install"
Write-Host 'Restart Explorer (or sign out/in) if the menu does not appear.'
