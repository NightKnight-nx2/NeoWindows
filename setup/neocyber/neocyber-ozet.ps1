# NeoWindows: NeoCyber'in durumunu panelin okuyabilecegi ozet dosyasina yazar (SYSTEM gorevi).
# Ag adi ve MAC adresi ozete girmez.
$ErrorActionPreference = 'SilentlyContinue'
$nc = 'C:\ProgramData\NeoCyber'
$dir = 'C:\ProgramData\NeoWindows'
$log = @(Get-Content -LiteralPath "$nc\ajan.log" -Tail 200 -Encoding UTF8)
$key = $null
foreach ($l in $log) { if ($l -match " AG: .*anahtar='(.*)'$") { $key = $Matches[1] } }
$e = $null
if ($key) {
    $db = Get-Content -LiteralPath "$nc\ag-listesi.json" -Raw -Encoding UTF8 | ConvertFrom-Json
    $p = $db.PSObject.Properties[$key]
    if ($p) { $e = $p.Value }
}
$lines = @($log | Where-Object { $_ -notmatch ' AG: ' } | Select-Object -Last 8 |
    ForEach-Object { $_ -replace '([0-9A-Fa-f]{2}[-:]){5}[0-9A-Fa-f]{2}', '**' })
$dns = [bool](Get-DnsClientServerAddress -AddressFamily IPv4 | Where-Object { $_.ServerAddresses -contains '1.1.1.1' })
$o = [ordered]@{
    guncel = (Get-Date).ToString('HH:mm'); durum = [string]$e.durum; strateji = [string]$e.strateji
    skor = [int]$e.skor; dns = $dns; log = $lines
}
$tmp = "$dir\neocyber.tmp"
($o | ConvertTo-Json -Depth 3) | Set-Content -LiteralPath $tmp -Encoding UTF8
Move-Item -LiteralPath $tmp -Destination "$dir\neocyber.json" -Force
