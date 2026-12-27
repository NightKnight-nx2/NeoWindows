param([switch]$Kaldir)
$ErrorActionPreference = 'Stop'
$gorev = 'NeoWindows-NeoCyberOzet'
$prog = Join-Path $env:ProgramFiles 'NeoWindows'
$veri = 'C:\ProgramData\NeoWindows'
if ($Kaldir) {
    Unregister-ScheduledTask -TaskName $gorev -Confirm:$false -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $prog, $veri -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host 'Kaldirildi. NeoCyber''e dokunulmadi.'
    return
}
if (-not (Test-Path 'C:\ProgramData\NeoCyber\neocyber-ajan.ps1')) { Write-Host 'DUR: NeoCyber kurulu gorunmuyor.'; return }
Write-Host 'Kurulacak: iki betik (Program Files\NeoWindows) ve 5 dakikada bir durum ozeti yazan SYSTEM gorevi.'
Write-Host 'NeoCyber klasoru ve izinleri degismez.'
if ((Read-Host 'Devam edilsin mi? (E/H)') -notmatch '^[eE]') { Write-Host 'Degisiklik yapilmadi.'; return }
foreach ($d in $prog, $veri) {
    if ((Test-Path -LiteralPath $d) -and ((Get-Item -LiteralPath $d -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "$d bir baglanti noktasi; kurulum durduruldu."
    }
    if (-not (Test-Path -LiteralPath $d)) { New-Item -ItemType Directory -Path $d | Out-Null }
}
# Ozet klasoru: yazan yalnizca SYSTEM ve Yoneticiler, kullanicilar okur.
& icacls.exe $veri /setowner '*S-1-5-32-544' /C /Q | Out-Null
& icacls.exe $veri /reset /C /Q | Out-Null
& icacls.exe $veri /inheritance:r /grant:r '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' '*S-1-5-32-545:(OI)(CI)RX' | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Klasor izinleri ayarlanamadi.' }
Remove-Item -Path "$veri\*" -Recurse -Force -ErrorAction SilentlyContinue
Copy-Item -LiteralPath "$PSScriptRoot\neocyber-ozet.ps1", "$PSScriptRoot\neocyber-islem.ps1" -Destination $prog -Force
$a = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument "-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File `"$prog\neocyber-ozet.ps1`""
$t = @(
    (New-ScheduledTaskTrigger -AtStartup),
    (New-ScheduledTaskTrigger -Once -At (Get-Date) -RepetitionInterval (New-TimeSpan -Minutes 5))
)
$s = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable -Hidden
$p = New-ScheduledTaskPrincipal -UserId 'S-1-5-18' -LogonType ServiceAccount -RunLevel Highest
Register-ScheduledTask -TaskName $gorev -Action $a -Trigger $t -Settings $s -Principal $p -Force | Out-Null
Start-ScheduledTask -TaskName $gorev
Start-Sleep -Seconds 6
if (Test-Path "$veri\neocyber.json") { Write-Host 'TAMAM: ozet yazildi.'; Get-Content "$veri\neocyber.json" } else { Write-Host 'UYARI: ozet dosyasi olusmadi.' }
