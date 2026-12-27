# NeoWindows paneli bunu yonetici onayiyla calistirir: NeoCyber'i kapat / ac / yeniden dene.
param([ValidateSet('Kapat', 'Ac', 'Yeniden')][string]$Islem)
$ajan = 'C:\ProgramData\NeoCyber\neocyber-ajan.ps1'
switch ($Islem) {
    'Kapat'   { & $ajan -Geri }
    'Ac'      {
        Start-ScheduledTask -TaskName 'NeoCyber-Ajan'
        for ($i = 0; $i -lt 60; $i++) {
            Start-Sleep -Seconds 5
            if ((Get-ScheduledTask -TaskName 'NeoCyber-Ajan').State -ne 'Running') { break }
        }
    }
    'Yeniden' { Write-Host 'NeoCyber bastan deneniyor, birkac dakika surebilir...'; & $ajan -Yeniden -Elle }
}
& (Join-Path $PSScriptRoot 'neocyber-ozet.ps1')
