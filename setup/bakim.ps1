# Kapattiginiz programlar kendini yeniden eklemisse tekrar kapatir; yeni gelenleri sorar.
. (Join-Path $PSScriptRoot 'ortak.ps1')
YoneticiKontrol
$d = DurumOku
$acik = @(BaslangicListesi | Where-Object { AcikMi $_ })
$geri = @($acik | Where-Object { $k = $_; $d.Baslangic | Where-Object { $_.Anahtar -eq $k.Anahtar -and $_.Ad -eq $k.Ad } })
if ($geri) {
    Soyle 'Kendini yeniden acmis olanlar:' 'These turned themselves back on:'
    $geri | ForEach-Object { Write-Host "  - $($_.Ad)" }
    if (Sor 'Tekrar kapatilsin mi?' 'Turn them off again?') { $geri | ForEach-Object { BaslangicKapat $_ } }
}
$yeni = @($acik | Where-Object { $geri -notcontains $_ })
if ($yeni -and (Sor "$($yeni.Count) program daha acilista basliyor. Tek tek sorulsun mu?" "$($yeni.Count) other programs start with Windows. Go through them?")) { BaslangicSor $d $yeni }
if ((Test-Path (Join-Path $env:ProgramFiles 'Everything\Everything.exe')) -and (Sor 'Everything ayarlari yeniden uygulansin mi?' 'Apply the Everything settings again?')) { EverythingAyarla $d; DurumYaz $d }
Soyle "`nBitti." "`nDone."
