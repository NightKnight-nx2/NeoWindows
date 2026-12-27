# Windows Search ve Baslat'taki Bing sonuclari: tek tek kapat / ac.
param(
    [Parameter(Mandatory)][ValidateSet('WindowsArama','Bing')][string]$Ne,
    [switch]$Ac
)
. (Join-Path $PSScriptRoot 'ortak.ps1')
YoneticiKontrol
$d = DurumOku

if ($Ne -eq 'Bing') {
    $yol = 'HKCU:\Software\Policies\Microsoft\Windows\Explorer'
    if ($Ac) {
        Remove-ItemProperty $yol -Name DisableSearchBoxSuggestions -ErrorAction SilentlyContinue
        $d.Bing = $false
        Soyle 'Bing sonuclari yeniden acildi.' 'Bing results are back on.'
    } else {
        if (-not (Sor 'Baslat aramasindaki internet (Bing) sonuclari kapatilsin mi?' 'Turn off web (Bing) results in Start search?')) { return }
        if (-not (Test-Path $yol)) { New-Item -Path $yol -Force | Out-Null }
        New-ItemProperty -Path $yol -Name DisableSearchBoxSuggestions -PropertyType DWord -Value 1 -Force | Out-Null
        $d.Bing = $true
        Soyle 'Bing sonuclari kapatildi.' 'Bing results are off.'
    }
    DurumYaz $d
    Soyle 'Etkili olmasi icin bilgisayari yeniden baslatin.' 'Restart the computer for it to take effect.'
    return
}

$ws = Get-CimInstance Win32_Service -Filter "Name='WSearch'"
if (-not $ws) { Soyle 'Windows Search hizmeti yok.' 'There is no Windows Search service.'; return }
if ($Ac) {
    sc.exe config WSearch start= delayed-auto | Out-Null
    Start-Service WSearch
    $d.WSearch = $null
} else {
    Soyle 'Baslat ve Gezgin dosya aramasi yavaslar ya da eksik kalir; Outlook aramasi etkilenebilir.' 'File search in Start and Explorer gets slow or incomplete; Outlook search may suffer.'
    if (-not (Get-Process Everything -ErrorAction SilentlyContinue)) { Soyle 'Uyari: Everything calismiyor; hizli dosya aramasi olmayacak.' 'Warning: Everything is not running, so there will be no fast file search.' }
    if (-not (Sor 'Windows Search kapatilsin mi?' 'Turn Windows Search off?')) { return }
    if ($ws.StartMode -ne 'Disabled') { $d.WSearch = $ws.StartMode }
    Stop-Service WSearch -Force
    sc.exe config WSearch start= disabled | Out-Null
}
DurumYaz $d
Write-Host "Windows Search: $((Get-Service WSearch).Status)"
