$ErrorActionPreference = "Stop"

$RootDir = Resolve-Path (Join-Path $PSScriptRoot "..\..")
Set-Location $RootDir

Write-Host "==> Compilando Remote Access Manager (Windows release)..."
cargo build --release

$DistDir = Join-Path $RootDir "dist"
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null

$ExeDest = Join-Path $DistDir "remote-access-manager.exe"
Copy-Item -Force (Join-Path $RootDir "target\release\remote-access-manager.exe") $ExeDest
Write-Host "Executavel gerado em: $ExeDest"

$Makensis = Get-Command makensis -ErrorAction SilentlyContinue
$Iscc = Get-Command iscc -ErrorAction SilentlyContinue
if (-not $Iscc -and (Test-Path "C:\Program Files (x86)\Inno Setup 6\ISCC.exe")) {
    $Iscc = Get-Command "C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
}

if ($Makensis) {
    Write-Host "==> Gerando instalador via NSIS..."
    & $Makensis.Source `
        "-DSOURCE_EXE=$ExeDest" `
        "-DSOURCE_ICON=$(Join-Path $RootDir 'packaging\assets\remote-access-manager.ico')" `
        "-DSOURCE_README=$(Join-Path $RootDir 'README.md')" `
        "-DOUT_FILE=$(Join-Path $DistDir 'RemoteAccessManager-0.2.10-Setup.exe')" `
        (Join-Path $RootDir "packaging\windows\installer.nsi")
} elseif ($Iscc) {
    Write-Host "==> Gerando instalador via Inno Setup..."
    & $Iscc.Source (Join-Path $RootDir "packaging\windows\installer.iss")
} else {
    Write-Warning "NSIS (makensis) ou Inno Setup (ISCC.exe) nao encontrado. Instale um deles (ex: winget install NSIS.NSIS) para gerar RemoteAccessManager-0.2.10-Setup.exe."
}
