# Paneli kaynaktan derler. Gerekenler: Visual Studio C++ araclari ve Rust.
. (Join-Path $PSScriptRoot 'ortak.ps1')
$env:Path += ";$env:USERPROFILE\.cargo\bin"
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vc = if (Test-Path $vswhere) { & $vswhere -products * -latest -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath }
if (-not $vc) { Soyle 'EKSIK: Visual Studio "C++ ile masaustu gelistirme" bileseni.' 'MISSING: the Visual Studio "Desktop development with C++" workload.'; return }
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    if (Sor 'Rust kurulu degil. winget ile Rustup kurulsun mu?' 'Rust is missing. Install Rustup with winget?') { winget install --id Rustlang.Rustup -e }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { Soyle 'Pencereyi kapatip derle.bat dosyasini tekrar calistirin.' 'Close this window and run derle.bat again.'; return }
}
Set-Location (Join-Path $Kok 'panel')
$ErrorActionPreference = 'Continue'
cargo build --release
if ($LASTEXITCODE -eq 0) { Soyle 'DERLEME BASARILI' 'BUILD OK' } else { Soyle 'DERLEME HATASI' 'BUILD FAILED' }
