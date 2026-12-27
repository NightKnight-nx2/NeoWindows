# NeoWindows: kur / bakim / kaldir betiklerinin ortak parcasi. / Shared by the setup scripts.
$ErrorActionPreference = 'Stop'
$Tr = (Get-UICulture).TwoLetterISOLanguageName -eq 'tr'
$Kok = Split-Path $PSScriptRoot -Parent
$Hedef = Join-Path $env:LOCALAPPDATA 'Programs\NeoWindows'
$Exe = Join-Path $Hedef 'pixelperch.exe'
$Ayar = Join-Path $Hedef 'data\config.toml'
$VeriKlasoru = Join-Path $env:LOCALAPPDATA 'NeoWindows'
$DurumDosyasi = Join-Path $VeriKlasoru 'durum.json'
$Gorev = 'NeoWindows-Panel'
$Onay = 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved'
$NeoCyberAjan = 'C:\ProgramData\NeoCyber\neocyber-ajan.ps1'
$NeoCyberRepo = 'https://github.com/NightKnight-nx2/neocyber'

function T($t, $e) { if ($Tr) { $t } else { $e } }
function Soyle($t, $e) { Write-Host (T $t $e) }
# Enter = hayir. / Enter means no.
function Sor($t, $e) { (Read-Host ("`n" + (T "$t (E/H)" "$e (Y/N)"))) -match '^[eEyY]' }

# Yonetici olmak gerekir ve yukseltilen hesap oturumdaki hesap olmali (ayarlar HKCU'ya yazilir).
function YoneticiKontrol {
    $ben = [Security.Principal.WindowsIdentity]::GetCurrent()
    if (-not ([Security.Principal.WindowsPrincipal]$ben).IsInRole('Administrators')) { throw (T 'Yonetici olarak calistirin.' 'Run as administrator.') }
    $oturum = (Get-CimInstance Win32_ComputerSystem).UserName
    if ($oturum -and $oturum -ne $ben.Name) {
        throw (T "Yonetici hesabi ($($ben.Name)) oturumdaki hesaptan ($oturum) farkli. Kurulum yonetici olan kendi hesabinizdan yapilmali." "The administrator account ($($ben.Name)) is not the signed-in one ($oturum). Run the setup from your own account, which must be an administrator.")
    }
}

function DurumOku {
    $d = @{ Baslangic = @(); Bildirim = @{}; Bing = $false; WSearch = $null; Menu = $false; EverythingIni = $null; NeoCyber = $false }
    if (Test-Path $DurumDosyasi) {
        $j = Get-Content $DurumDosyasi -Raw -Encoding UTF8 | ConvertFrom-Json
        foreach ($p in $j.PSObject.Properties) { $d[$p.Name] = $p.Value }
        $d.Baslangic = @($d.Baslangic | Where-Object { $_ })
        $b = @{}; if ($d.Bildirim) { foreach ($p in ([pscustomobject]$d.Bildirim).PSObject.Properties) { $b[$p.Name] = $p.Value } }
        $d.Bildirim = $b
    }
    $d
}
function DurumYaz($d) {
    New-Item -ItemType Directory -Force $VeriKlasoru | Out-Null
    ConvertTo-Json -InputObject $d -Depth 5 | Set-Content $DurumDosyasi -Encoding UTF8
}

# Yukseltilmis betikten programi normal yetkiyle baslatir.
function NormalBaslat([string]$program, [string]$parametre) {
    $ad = 'NeoWindows-Gecici'
    $is = if ($parametre) { New-ScheduledTaskAction -Execute $program -Argument $parametre } else { New-ScheduledTaskAction -Execute $program }
    $kim = New-ScheduledTaskPrincipal -UserId ([Security.Principal.WindowsIdentity]::GetCurrent().Name) -LogonType Interactive -RunLevel Limited
    $ayarlar = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)
    Register-ScheduledTask -TaskName $ad -Action $is -Principal $kim -Settings $ayarlar -Force | Out-Null
    Start-ScheduledTask -TaskName $ad
    Start-Sleep -Seconds 3
    Unregister-ScheduledTask -TaskName $ad -Confirm:$false
}

# Acilista baslayan her sey (Gorev Yoneticisi'ndeki liste).
function BaslangicListesi {
    $yerler = @(
        @{ Kovan='HKCU'; Run='HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'; Alt='Run' },
        @{ Kovan='HKLM'; Run='HKLM:\Software\Microsoft\Windows\CurrentVersion\Run'; Alt='Run' },
        @{ Kovan='HKLM'; Run='HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run'; Alt='Run32' }
    )
    $liste = @()
    foreach ($y in $yerler) {
        if (-not (Test-Path $y.Run)) { continue }
        foreach ($n in (Get-Item $y.Run).GetValueNames()) {
            if ($n) { $liste += [pscustomobject]@{ Anahtar="$($y.Kovan):\$Onay\$($y.Alt)"; Ad=$n } }
        }
    }
    foreach ($k in @(@{Kovan='HKCU';Klasor='Startup'}, @{Kovan='HKLM';Klasor='CommonStartup'})) {
        Get-ChildItem ([Environment]::GetFolderPath($k.Klasor)) -File -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -ne 'desktop.ini' } |
            ForEach-Object { $liste += [pscustomobject]@{ Anahtar="$($k.Kovan):\$Onay\StartupFolder"; Ad=$_.Name } }
    }
    $liste | Where-Object { $_.Ad -notmatch '^(SecurityHealth|Everything|PixelPerch)' }
}
function DegerOku($k) { if (Test-Path $k.Anahtar) { (Get-Item $k.Anahtar).GetValue($k.Ad) } }
function AcikMi($k) { $v = DegerOku $k; -not $v -or ($v[0] % 2) -eq 0 }
function BaslangicKapat($k) {
    if (-not (Test-Path $k.Anahtar)) { New-Item -Path $k.Anahtar -Force | Out-Null }
    $deger = [byte[]](@(3,0,0,0) + [BitConverter]::GetBytes((Get-Date).ToFileTime()))
    New-ItemProperty -Path $k.Anahtar -Name $k.Ad -PropertyType Binary -Value $deger -Force | Out-Null
}

# Programlari tek tek sorar; kapatilanlar kaydedilir. Silmez.
function BaslangicSor($d, $liste) {
    foreach ($k in $liste) {
        if (-not (Sor "'$($k.Ad)' acilista baslamasin mi?" "Stop '$($k.Ad)' from starting with Windows?")) { continue }
        if (-not ($d.Baslangic | Where-Object { $_.Anahtar -eq $k.Anahtar -and $_.Ad -eq $k.Ad })) {
            $d.Baslangic = @($d.Baslangic) + [pscustomobject]@{ Anahtar=$k.Anahtar; Ad=$k.Ad; Eski=(DegerOku $k) }
        }
        BaslangicKapat $k
        DurumYaz $d
    }
}

# Everything'in kendi kendine yaptigi ayarlari duzeltir: simge yok, guncelleme sorgusu yok, arka planda sessiz.
function EverythingAyarla($d) {
    $ev = Join-Path $env:ProgramFiles 'Everything\Everything.exe'
    if (-not (Test-Path $ev)) { return }
    & $ev -exit | Out-Null; Start-Sleep -Seconds 2
    Start-Process $ev -ArgumentList '-install-service' -Wait
    Start-Process $ev -ArgumentList '-install-run-on-system-startup' -Wait
    $ini = Join-Path $env:APPDATA 'Everything\Everything.ini'
    if (-not (Test-Path $ini)) { NormalBaslat $ev '-startup'; & $ev -exit | Out-Null; Start-Sleep -Seconds 2 }
    if (Test-Path $ini) {
        if (-not $d.EverythingIni) {
            New-Item -ItemType Directory -Force $VeriKlasoru | Out-Null
            $yedek = Join-Path $VeriKlasoru 'Everything.ini.yedek'
            Copy-Item $ini $yedek -Force; $d.EverythingIni = $yedek
        }
        $m = [IO.File]::ReadAllText($ini)
        foreach ($c in @{ show_tray_icon=0; run_in_background=1; check_for_updates_on_startup=0 }.GetEnumerator()) {
            $satir = "$($c.Key)=$($c.Value)"
            if ($m -match "(?m)^$($c.Key)=") { $m = $m -replace "(?m)^$($c.Key)=[^\r\n]*", $satir }
            else { $m = $m -replace '(?m)^\[Everything\][^\r\n]*', "`$0`r`n$satir" }
        }
        [IO.File]::WriteAllText($ini, $m, (New-Object Text.UTF8Encoding($false)))
    } else { Soyle 'Everything.ini bulunamadi; simge ayari degistirilemedi.' 'Everything.ini not found; the tray icon setting was left as it is.' }
    NormalBaslat $ev '-startup'
}
