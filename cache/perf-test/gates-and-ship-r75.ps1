# R75 : portes dans les deux saveurs, puis livraison du binaire joue, puis course de confirmation.
#
# Calque de gates-and-ship-r62.ps1 (1/12) avec deux regles de plus que la lecon de r60 impose :
#  - le clippy SANS fonctionnalites de diagnostic est joue, pas seulement celui avec : c'est lui
#    qui etait rouge depuis trente heures sans que je le sache (sites `cfg(feature = "diagnostics")`
#    vus comme code mort) ;
#  - `cargo test --locked --workspace` sans `-p` : la porte de politique des 512 KiB ne tombe que la.
#  - la confirmation est jouee sur `D:\Grand Theft Auto VI\GTA6.exe` APRES copie, sans aucune
#    variable : elle prouve que le default livre porte la copie par pieces toute seul.
#
# Rien n'est livre si une porte tombe. L'exe precedant est conserve sous sdk\Build\GTA6-livre-*.
$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'sdk\Engine'
$log = Join-Path $root 'cache\perf-test\gates-and-ship-r75.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$env:RUSTUP_TOOLCHAIN = '1.98.1'
$env:PYTHONIOENCODING = 'utf-8'

function Step($name, $body) {
    Add-Content -Path $log -Value "=== $name start $(Get-Date -Format o)"
    & $body *>> $log
    Add-Content -Path $log -Value "=== $name exit $LASTEXITCODE end $(Get-Date -Format o)"
    if ($LASTEXITCODE -ne 0) { $script:fails += $name }
}

$fails = @()
Set-Location $engine
Step 'fmt' { cargo fmt --check --all }
Step 'clippy-workspace' { cargo clippy --locked --workspace --all-targets -- -D warnings }
Step 'clippy-workspace-diag' { cargo clippy --locked --workspace --all-targets --features diagnostics -- -D warnings }
Step 'clippy-graphics-diag' { cargo clippy --locked -p gta6-graphics --all-targets --features diagnostics -- -D warnings }
Step 'test-workspace' { cargo test --locked --workspace }
Step 'test-graphics-diag' { cargo test --locked --release --features diagnostics -p gta6-graphics -- --test-threads=1 --skip 'queue2::tests::warp' }
Step 'ship-release' { powershell -File (Join-Path $root 'sdk\Tools\Build\build-for-install.ps1') -Configuration release }

$packaged = Join-Path $root 'sdk\Build\package\release\GTA6.exe'
$played = Join-Path $root 'GTA6.exe'
if ($fails.Count -gt 0) {
    Add-Content -Path $log -Value "GATES-FAILED $($fails -join ',') - rien n'est livre"
    exit 1
}
if (-not (Test-Path -LiteralPath $packaged)) { Add-Content -Path $log -Value 'NO-PACKAGED-EXE'; exit 1 }
if ((Get-Item -LiteralPath $packaged).Length -lt 1MB) { Add-Content -Path $log -Value 'PACKAGED-TOO-SMALL'; exit 1 }
$before = (Get-FileHash -Algorithm SHA256 -LiteralPath $played).Hash.ToLower()
$stamp = Get-Date -Format 'yyyyMMdd-HHmm'
$keep = Join-Path $root "sdk\Build\GTA6-livre-$stamp-$($before.Substring(0,16)).exe"
Copy-Item -LiteralPath $played -Destination $keep -Force
Copy-Item -LiteralPath $packaged -Destination $played -Force
$after = (Get-FileHash -Algorithm SHA256 -LiteralPath $played).Hash.ToLower()
Add-Content -Path $log -Value "joue avant $before $((Get-Item -LiteralPath $keep).Length) octets"
Add-Content -Path $log -Value "conserve $keep"
Add-Content -Path $log -Value "livre apres $after $((Get-Item -LiteralPath $played).Length) octets"
if ($before -eq $after) { Add-Content -Path $log -Value 'SAME-EXE-AS-BEFORE - rien n a change, a verifier'; exit 1 }

# Confirmation : 300 s sur le binaire qui vient d'etre livre, SANS variable autre que l'entree en
# jeu. Porte : des lignes tenue (dessins > 2 000) ET une ligne `GTA6_COPY_CHUNK` non nulle, preuve
# que le default livre porte la copie par pieces tout seul.
$perf = Join-Path $root 'cache\perf-test'
$data = Join-Path $perf 'saves-r75-livre'
if (Test-Path -LiteralPath $data) { Remove-Item -LiteralPath $data -Recurse -Force }
Copy-Item -LiteralPath (Join-Path $perf 'saves-optiscaler-gameplay-preflight') -Destination $data -Recurse
$cache = Join-Path $perf 'cache-r75-livre'
if (Test-Path -LiteralPath $cache) { Remove-Item -LiteralPath $cache -Recurse -Force }
Copy-Item -LiteralPath (Join-Path $perf 'cache-pref-cut') -Destination $cache -Recurse
$keys = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })
& (Join-Path $perf 'run-direct-diag.ps1') -Seconds 300 -Label 'copie-par-piece-r75-livre' `
    -SceneId 'copie-par-piece-r75-livre' -Engine $played -DataDir $data -CacheMode 'warm' `
    -CacheDir $cache -RequireGameplayAfter 150 -MinimumDraws 2000 `
    -KeysFrames ($keys -join ',') -ExactCapture -RelativeCapture -CaptureFrames @(60, 160, 260) `
    -Variables @('GTA6_KEYS_STOP_AT_ENTRY=1') *>> $log
Add-Content -Path $log -Value "=== confirmation returned $(Get-Date -Format o)"

$run = Get-ChildItem -LiteralPath $perf -Directory -Filter '2026*-copie-par-piece-r75-livre' |
    Sort-Object Name | Select-Object -Last 1
if ($null -eq $run) { Add-Content -Path $log -Value 'NO-CONFIRMATION-RUN'; exit 1 }
$text = Get-Content -LiteralPath (Join-Path $run.FullName 'stderr.log') -Raw -Encoding UTF8
$held = 0
foreach ($m in [regex]::Matches($text, '([0-9.]+) draws/frame')) {
    if ([double]$m.Groups[1].Value -ge 2000) { $held += 1 }
}
$chunk = ([regex]::Matches($text, 'pieces made in place, [1-9]')).Count
Add-Content -Path $log -Value "confirmation $($run.FullName) : lignes tenues $held, lignes de pieces en place $chunk"
& python (Join-Path $perf 'chunk-r75.py') $run.FullName *>> $log
Add-Content -Path $log -Value "=== gates-and-ship-r75 done $(Get-Date -Format o)"
if ($held -lt 3 -or $chunk -lt 1) { Add-Content -Path $log -Value 'CONFIRMATION-INCOMPLETE'; exit 1 }
