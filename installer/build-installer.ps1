$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$vcvars = "C:\Program Files\Microsoft Visual Studio\18\Community\VC\Auxiliary\Build\vcvars64.bat"
if (-not (Test-Path $vcvars)) {
    $vswhere = "C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe"
    $install = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    $vcvars = Join-Path $install "VC\Auxiliary\Build\vcvars64.bat"
}

Write-Host "Building release..."
cmd.exe /c "call `"$vcvars`" >nul && cargo build --release"
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

New-Item -ItemType Directory -Force "dist\staging" | Out-Null
Copy-Item "target\release\sweep.exe" "dist\staging\sweep.exe" -Force

$makensis = $null
$cmd = Get-Command makensis.exe -ErrorAction SilentlyContinue
if ($cmd) { $makensis = $cmd.Source }
foreach ($candidate in @("C:\Program Files (x86)\NSIS\makensis.exe", "C:\Program Files\NSIS\makensis.exe")) {
    if (-not $makensis -and (Test-Path $candidate)) { $makensis = $candidate }
}

if ($makensis) {
    Write-Host "Building installer with $makensis ..."
    & $makensis "installer\sweep.nsi"
    if ($LASTEXITCODE -ne 0) { throw "makensis failed" }
    Write-Host "Installer: dist\Sweep-Setup.exe"
} else {
    Write-Warning "NSIS not found (winget install NSIS.NSIS). Building portable zip instead."
    Compress-Archive -Path "dist\staging\sweep.exe" -DestinationPath "dist\Sweep-portable.zip" -Force
    Write-Host "Portable zip: dist\Sweep-portable.zip"
}

Get-ChildItem dist | Select-Object Name, Length
