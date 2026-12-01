# R77 : chaine de veille. Attend que ma compilation se termine, puis joue la paire.
$ErrorActionPreference = 'Continue'
$perf = 'D:\Grand Theft Auto VI\cache\perf-test'
$log = Join-Path $perf 'r77-chain.out.log'
$deadline = (Get-Date).AddMinutes(50)
while ((Get-Date) -lt $deadline) {
    if (Test-Path -LiteralPath (Join-Path $perf 'lto-build.done')) { break }
    Start-Sleep -Seconds 15
}
if (-not (Test-Path -LiteralPath (Join-Path $perf 'lto-build.done'))) {
    Add-Content -LiteralPath $log "ARRETE : compilation toujours absente a $([DateTime]::Now.ToString('o'))"
    exit 1
}
$done = (Get-Content -LiteralPath (Join-Path $perf 'lto-build.done') -Raw).Trim()
Add-Content -LiteralPath $log "build fini : $done  ($([DateTime]::Now.ToString('o')))"
if ($done -notmatch 'exit=0') {
    Add-Content -LiteralPath $log 'ARRETE : la compilation na pas rendu 0'
    exit 1
}
$exe = 'D:\Grand Theft Auto VI\sdk\Build\package\release\GTA6.exe'
Add-Content -LiteralPath $log ("apres : {0} octets, {1}" -f (Get-Item -LiteralPath $exe).Length, (Get-Item -LiteralPath $exe).LastWriteTime.ToString('o'))
Add-Content -LiteralPath $log "--- paire lancee $([DateTime]::Now.ToString('o'))"
& (Join-Path $perf 'lto-pair.ps1') -Seconds 300
Add-Content -LiteralPath $log "--- paire revenue exit=$LASTEXITCODE $([DateTime]::Now.ToString('o'))"
