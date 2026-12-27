# Kurulumun yaptiklarini geri alir. Everything ve NeoCyber kaldirilmaz.
. (Join-Path $PSScriptRoot 'ortak.ps1')
YoneticiKontrol
if (-not (Sor 'NeoWindows kaldirilsin ve ayarlar geri alinsin mi?' 'Remove NeoWindows and restore the settings?')) { return }
$d = DurumOku
Unregister-ScheduledTask -TaskName $Gorev -Confirm:$false -ErrorAction SilentlyContinue
# Panelin nobetcisi Windows gorev cubugunu geri getirir.
Get-Process pixelperch -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 3

foreach ($k in $d.Baslangic) {
    if ($null -eq $k.Eski) { Remove-ItemProperty -Path $k.Anahtar -Name $k.Ad -ErrorAction SilentlyContinue }
    else { New-ItemProperty -Path $k.Anahtar -Name $k.Ad -PropertyType Binary -Value ([byte[]]$k.Eski) -Force | Out-Null }
}
$kok2 = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings'
foreach ($ad in $d.Bildirim.Keys) {
    $yol = Join-Path $kok2 $ad
    if (-not (Test-Path -LiteralPath $yol)) { continue }
    if ($null -eq $d.Bildirim[$ad]) { Remove-ItemProperty -LiteralPath $yol -Name ShowBanner -ErrorAction SilentlyContinue }
    else { Set-ItemProperty -LiteralPath $yol -Name ShowBanner -Value ([int]$d.Bildirim[$ad]) -Type DWord }
}
# Panelin kendi kapattigi bantlar
Get-ChildItem $kok2 -ErrorAction SilentlyContinue | ForEach-Object {
    $o = $_.GetValue('NeoWindowsOldBanner')
    if ($null -eq $o) { return }
    if ($o -eq 2) { Remove-ItemProperty -LiteralPath $_.PSPath -Name ShowBanner -ErrorAction SilentlyContinue }
    else { Set-ItemProperty -LiteralPath $_.PSPath -Name ShowBanner -Value ([int]$o) -Type DWord }
    Remove-ItemProperty -LiteralPath $_.PSPath -Name NeoWindowsOldBanner
}
if ($d.Bing) { Remove-ItemProperty 'HKCU:\Software\Policies\Microsoft\Windows\Explorer' -Name DisableSearchBoxSuggestions -ErrorAction SilentlyContinue }
if ($d.WSearch) {
    $mod = if ($d.WSearch -eq 'Manual') { 'demand' } else { 'delayed-auto' }
    sc.exe config WSearch start= $mod | Out-Null
    Start-Service WSearch -ErrorAction SilentlyContinue
}
if ($d.Menu) { foreach ($tur in '*', 'Directory') { [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree("Software\Classes\$tur\shell\NeoWindowsKilit", $false) } }
if ($d.EverythingIni -and (Test-Path $d.EverythingIni)) {
    $ev = Join-Path $env:ProgramFiles 'Everything\Everything.exe'
    if (Test-Path $ev) { & $ev -exit | Out-Null; Start-Sleep -Seconds 2 }
    Copy-Item $d.EverythingIni (Join-Path $env:APPDATA 'Everything\Everything.ini') -Force
}
if ($d.NeoCyber) { & (Join-Path $PSScriptRoot 'neocyber\neocyber-panel-kur.ps1') -Kaldir }

# Bildirim izni icin eklenen paket ve sertifika (orijinal PixelPerch de ayni ikisini kullanir).
if (Sor 'Bildirim paketi ve sertifikasi da kaldirilsin mi? (PixelPerch ayrica kuruluysa H deyin)' 'Also remove the notification package and certificate? (say N if PixelPerch itself is installed)') {
    Get-AppxPackage -Name 'PixelPerch.Personal' | Remove-AppxPackage
    Get-ChildItem Cert:\LocalMachine\TrustedPeople | Where-Object { $_.Subject -eq 'CN=PixelPerch Dev' } | Remove-Item
}
if (Sor "Panel klasoru ve kayitli verileriniz (pano, raf, ayarlar) silinsin mi? $Hedef" "Delete the panel folder and your saved data (clipboard, shelf, settings)? $Hedef") {
    Remove-Item -LiteralPath $Hedef -Recurse -Force -ErrorAction SilentlyContinue
}
Remove-Item -LiteralPath $DurumDosyasi -ErrorAction SilentlyContinue
Soyle "`nBitti. Bilgisayari yeniden baslatin." "`nDone. Restart the computer."
