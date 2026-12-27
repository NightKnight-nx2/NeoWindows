# GitHub Releases'a yuklenecek zip dosyasini dist\ icine hazirlar.
. (Join-Path $PSScriptRoot 'ortak.ps1')
$exe2 = Join-Path $Kok 'panel\target\release\pixelperch.exe'
if (-not (Test-Path $exe2)) { Soyle 'Once derle.bat calistirin.' 'Run derle.bat first.'; return }
$dist = Join-Path $Kok 'dist'; $ara = Join-Path $dist 'NeoWindows'
if (Test-Path $ara) { Remove-Item -LiteralPath $ara -Recurse -Force }
New-Item -ItemType Directory -Force $ara | Out-Null
Copy-Item $exe2 $ara
foreach ($f in 'kur.bat','bakim.bat','kaldir.bat','araclar','README.md','README.tr.md','AGENTS.md','CLAUDE.md','LICENSE','setup','docs') { Copy-Item (Join-Path $Kok $f) $ara -Recurse }
$zip = Join-Path $dist 'NeoWindows-win-x64.zip'
Compress-Archive -Path "$ara\*" -DestinationPath $zip -Force
Write-Host $zip
Write-Host ("SHA-256: " + (Get-FileHash $zip -Algorithm SHA256).Hash)
