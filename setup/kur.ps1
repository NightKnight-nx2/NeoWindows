# NeoWindows kurulumu. Her adim once sorar; Enter = hayir. / Every step asks first; Enter means no.
. (Join-Path $PSScriptRoot 'ortak.ps1')
YoneticiKontrol

$kaynak = @((Join-Path $Kok 'pixelperch.exe'), (Join-Path $Kok 'panel\target\release\pixelperch.exe')) |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $kaynak) { throw (T 'pixelperch.exe yok. Surum paketini indirin ya da once derle.bat calistirin.' 'pixelperch.exe is missing. Download a release package, or run derle.bat first.') }
if ([Environment]::OSVersion.Version.Build -lt 22000) { Soyle 'Uyari: yalnizca Windows 11 uzerinde denendi.' 'Warning: only tried on Windows 11.' }
$d = DurumOku

if (Sor 'Once bir geri yukleme noktasi olusturulsun mu?' 'Create a restore point first?') {
    try { Enable-ComputerRestore -Drive "$env:SystemDrive\"; Checkpoint-Computer -Description 'NeoWindows' -RestorePointType MODIFY_SETTINGS }
    catch { Write-Host $_.Exception.Message; if (-not (Sor 'Nokta olusmadi. Yine de devam?' 'No restore point. Continue anyway?')) { return } }
}

# 1) Panel
if (-not (Sor "Panel su klasore kurulsun mu: $Hedef" "Install the panel to: $Hedef")) { return }
Get-Process pixelperch -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 1
New-Item -ItemType Directory -Force (Split-Path $Ayar) | Out-Null
Copy-Item -LiteralPath $kaynak -Destination $Exe -Force

# 2) Ayar dosyasi (varsa dokunulmaz)
if (-not (Test-Path $Ayar)) {
    $dock = if (Sor 'Windows gorev cubugu yerine NeoWindows dock kullanilsin mi?' 'Use the NeoWindows dock instead of the Windows taskbar?') { 'true' } else { 'false' }
    $altin = Sor 'Altin renk temasi uygulansin mi? (duvar kagidina dokunulmaz)' 'Use the gold colour theme? (your wallpaper stays)'
    $s = @()
    if ($altin) { $s += 'theme = "altin"' }
    $s += 'panels = ["music", "gauges", "search", "ai", "calendar", "tools", "shelf", "taskmgr", "screentime", "clipboard", "notifications", "controls"]'
    $s += 'panels_version = 3'
    # AI sekmesi: web kisayollari yerine yuklu uygulamalar.
    $uygulamalar = @()
    $yuklu = Get-StartApps
    foreach ($ad in 'Antigravity','Claude','ChatGPT') {
        $u = $yuklu | Where-Object { $_.Name -eq $ad } | Select-Object -First 1
        if ($u -and $u.AppID -notmatch "'") {
            $h = if ($u.AppID -match '^[A-Za-z]:\\') { $u.AppID } else { "shell:AppsFolder\$($u.AppID)" }
            $uygulamalar += "{ name = '$ad', target = '$h' }"
        }
    }
    if ($uygulamalar) {
        $s += '', '[ai]', "hidden = ['chatgpt','claude','gemini','perplexity','copilot','grok','deepseek','meta','mistral','qwen','kimi','notebooklm','poe','huggingchat']", "apps = [$($uygulamalar -join ', ')]"
    }
    $s += '', '[general]', 'start_with_windows = false', 'updates = false', '', '[taskbar]', "enabled = $dock", '', '[notifications]', 'without_banners = false'
    if ($altin) { $s += '', '[themes.altin]', 'backdrop = "glass"', 'tint = "#0E111AE1"', 'text = "#F0E4C8"', 'subtext = "#F0E4C899"', 'accent = "#D4A74A"' }
    [IO.File]::WriteAllText($Ayar, ($s -join "`r`n") + "`r`n", (New-Object Text.UTF8Encoding($false)))
}

# PixelPerch tepsi simgesi / tray icon
$m = [IO.File]::ReadAllText($Ayar)
if ($m -notmatch '(?m)^show_tray_icon\s*=\s*false' -and (Sor 'Panelin tepsi simgesi gizlensin mi? (menu: adaya sag tik)' 'Hide the panel tray icon? (menu: right-click the island)')) {
    if ($m -match '(?m)^show_tray_icon\s*=') { $m = $m -replace '(?m)^show_tray_icon\s*=[^\r\n]*', 'show_tray_icon = false' }
    elseif ($m -match '(?m)^\[general\]') { $m = $m -replace '(?m)^\[general\][^\r\n]*', "`$0`r`nshow_tray_icon = false" }
    else { $m = $m.TrimEnd() + "`r`n`r`n[general]`r`nshow_tray_icon = false`r`n" }
    [IO.File]::WriteAllText($Ayar, $m, (New-Object Text.UTF8Encoding($false)))
}

# 3) Acilista panel
if (Sor 'Panel her oturum acilisinda baslasin mi?' 'Start the panel at every sign-in?') {
    $kim = [Security.Principal.WindowsIdentity]::GetCurrent().Name
    $is = New-ScheduledTaskAction -Execute $Exe -Argument '--startup' -WorkingDirectory $Hedef
    $ne = New-ScheduledTaskTrigger -AtLogOn -User $kim
    $kimle = New-ScheduledTaskPrincipal -UserId $kim -LogonType Interactive -RunLevel Limited
    $ayarlar = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -Priority 4
    Register-ScheduledTask -TaskName $Gorev -Action $is -Trigger $ne -Principal $kimle -Settings $ayarlar -Force | Out-Null
}

# 4) Everything (hizli dosya aramasi)
$ev = Join-Path $env:ProgramFiles 'Everything\Everything.exe'
if (-not (Test-Path $ev) -and (Sor 'Arama icin Everything (voidtools) winget ile kurulsun mu?' 'Install Everything (voidtools) with winget, for search?')) {
    if (Get-Command winget -ErrorAction SilentlyContinue) {
        winget install --id voidtools.Everything -e
        $kisayol = Join-Path $env:Public 'Desktop\Everything.lnk'
        if ((Test-Path $kisayol) -and (Sor 'Everything masaustune kisayol koydu. Silinsin mi?' 'Everything put a shortcut on the desktop. Delete it?')) { Remove-Item $kisayol }
    } else { Soyle 'winget yok: https://www.voidtools.com adresinden kurup kur.bat dosyasini tekrar calistirin.' 'No winget: install it from https://www.voidtools.com and run kur.bat again.' }
}
if ((Test-Path $ev) -and (Sor 'Everything ayarlansin mi? (acilista sessiz baslar, simgesi olmaz)' 'Configure Everything? (starts quietly, no tray icon)')) { EverythingAyarla $d; DurumYaz $d }

# 5) Diger programlarin kendi ekledigi acilis kayitlari
if (Sor 'Acilista baslayan programlar tek tek sorulsun mu? (silinmez, geri alinabilir)' 'Go through the programs that start with Windows, one by one? (nothing is deleted)') {
    BaslangicSor $d @(BaslangicListesi | Where-Object { AcikMi $_ })
}

# 6) Windows bildirim bantlari
if (Sor 'Windows bildirim bantlari kapatilsin, bildirimler yalnizca adadan mi gelsin?' 'Turn off Windows banners, so notifications come from the island only?') {
    $kok2 = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings'
    foreach ($u in @(Get-ChildItem $kok2 -ErrorAction SilentlyContinue)) {
        if (-not $d.Bildirim.ContainsKey($u.PSChildName)) { $d.Bildirim[$u.PSChildName] = $u.GetValue('ShowBanner') }
        DurumYaz $d
        Set-ItemProperty -LiteralPath $u.PSPath -Name ShowBanner -Value 0 -Type DWord
    }
    $m = [IO.File]::ReadAllText($Ayar) -replace '(?m)^(without_banners\s*=\s*)\w+', '${1}true'
    [IO.File]::WriteAllText($Ayar, $m)
}

# 7) Baslat aramasindaki Bing
if (Sor 'Baslat aramasindaki internet (Bing) sonuclari kapatilsin mi?' 'Turn off web (Bing) results in Start search?') {
    $yol = 'HKCU:\Software\Policies\Microsoft\Windows\Explorer'
    if (-not (Test-Path $yol)) { New-Item -Path $yol -Force | Out-Null }
    if ((Get-Item $yol).GetValue('DisableSearchBoxSuggestions') -ne 1) {
        New-ItemProperty -Path $yol -Name DisableSearchBoxSuggestions -PropertyType DWord -Value 1 -Force | Out-Null
        $d.Bing = $true; DurumYaz $d
    }
}

# 8) Windows Search
$ws = Get-CimInstance Win32_Service -Filter "Name='WSearch'"
if ($ws -and $ws.StartMode -ne 'Disabled' -and (Get-Process Everything -ErrorAction SilentlyContinue)) {
    Soyle 'Windows Search kapatilirsa Baslat ve Gezgin dosya aramasi yavaslar ya da eksik kalir; Outlook aramasi etkilenebilir.' 'Without Windows Search, file search in Start and Explorer gets slow or incomplete; Outlook search may suffer.'
    if (Sor 'Windows Search kapatilsin mi?' 'Turn Windows Search off?') {
        $d.WSearch = $ws.StartMode; DurumYaz $d
        Stop-Service WSearch -Force; sc.exe config WSearch start= disabled | Out-Null
    }
}

# 9) Sag tik: Kim kilitliyor?
if (Sor "Sag tik menusune 'Kim kilitliyor?' eklensin mi?" "Add 'Who is locking it?' to the right-click menu?") {
    foreach ($tur in '*', 'Directory') {
        $k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("Software\Classes\$tur\shell\NeoWindowsKilit")
        $k.SetValue('', (T 'Kim kilitliyor?' 'Who is locking it?')); $k.SetValue('Icon', "`"$Exe`"")
        $c = $k.CreateSubKey('command'); $c.SetValue('', "`"$Exe`" --who-locks `"%1`""); $c.Close(); $k.Close()
    }
    $d.Menu = $true; DurumYaz $d
}

# 10) NeoCyber (Zapret): varsa panele bagla, yoksa baglantisini goster
if (Test-Path $NeoCyberAjan) {
    Soyle "`nNeoCyber bulundu." "`nNeoCyber found."
    if (Sor 'NeoCyber panele baglansin mi?' 'Connect NeoCyber to the panel?') {
        & (Join-Path $PSScriptRoot 'neocyber\neocyber-panel-kur.ps1')
        $d.NeoCyber = [bool](Get-ScheduledTask -TaskName 'NeoWindows-NeoCyberOzet' -ErrorAction SilentlyContinue)
    }
} else {
    Soyle "`nNeoCyber bu bilgisayarda yuklu degil. Isterseniz: $NeoCyberRepo" "`nNeoCyber is not installed on this computer. If you want it: $NeoCyberRepo"
    Soyle 'Yukledikten sonra kur.bat dosyasini tekrar calistirin.' 'After installing it, run kur.bat again.'
}
DurumYaz $d
NormalBaslat $Exe ''
Soyle "`nBitti. Bazi ayarlar yeniden baslatinca etkili olur." "`nDone. Some settings take effect after a restart."
