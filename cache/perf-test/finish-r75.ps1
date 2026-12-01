# R75, fin de paire : juger les DEUX dossiers deja joues, sans en relancer un troisieme.
#
# Ce qui s'est passe : dans chain-r75-pair.ps1, les deux courses sont lancees AVANT que la porte
# soit jouee (Gate est appelee apres Newest, pas avant). Le temoin 20261201-085401 (24 lignes
# tenues, mediane 385,7 ms) a done 0 ligne de pieces - normal, il joue GTA6_COPY_CHUNK eteint - et
# la porte l'a refuse a juste titre : elle exigeait une ligne de pieces AUSSI du cote temoin. La
# branche avec, elle, tournait deja depuis 08:58:33 (dossier 20261201-085819). Les deux bras
# existent donc, sur le meme binaire et la meme graine : rien n'est a rejouer.
#
# Cette fin de paire attend que le jeu soit sorti et que summary.json soit ecrit, puis :
#   - porte temoin : au moins 3 lignes a dessins >= 2 000 ET zero ligne de pieces ;
#   - porte avec   : au moins 3 lignes a dessins >= 2 000 ET au moins une ligne de pieces non nulle ;
#   - memes octets de binaire des deux cotes (engineSha256 / engineBytes des summary.json) ;
#   - chunk-r75.py (medianes + ecart), pair-summary.py (anatomie complete), diff-pair.py sur 3 captures.
$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$perf = Join-Path $root 'cache\perf-test'
$log = Join-Path $perf 'copie-par-piece-r75.out.log'
$env:PYTHONIOENCODING = 'utf-8'
$sans = Join-Path $perf '20261201-085401-copie-par-piece-r75-sans'
$avec = Get-ChildItem -LiteralPath $perf -Directory -Filter '*-copie-par-piece-r75-avec' |
    Where-Object { $_.Name -notlike '*preflight*' } | Sort-Object Name | Select-Object -Last 1
if ($null -eq $avec) { Add-Content -Path $log -Value 'AVEC-MANQUANT'; exit 1 }
$avec = $avec.FullName
Add-Content -Path $log -Value "=== jugement $([System.IO.Path]::GetFileName($sans)) vs $([System.IO.Path]::GetFileName($avec)) $(Get-Date -Format o)"

# 1) Attendre la fin reelle de la branche avec : plus de processus GTA6 ET un summary.json non vide.
for ($n = 0; $n -lt 60; $n++) {
    $busy = (Get-Process GTA6 -EA SilentlyContinue | Measure-Object).Count
    $sum = Join-Path $avec 'summary.json'
    if ($busy -eq 0 -and (Test-Path -LiteralPath $sum) -and (Get-Item -LiteralPath $sum).Length -gt 1000) { break }
    Start-Sleep -Seconds 10
}
Add-Content -Path $log -Value "attente finie $(Get-Date -Format o) : GTA6=$((Get-Process GTA6 -EA SilentlyContinue | Measure-Object).Count) summary=$((Get-Item -LiteralPath (Join-Path $avec 'summary.json') -EA SilentlyContinue).Length) octets"

function Measure($dir) {
    $stderr = Join-Path $dir 'stderr.log'
    $text = Get-Content -LiteralPath $stderr -Raw -Encoding UTF8
    $held = 0
    foreach ($m in [regex]::Matches($text, '([0-9.]+) draws/frame')) {
        if ([double]$m.Groups[1].Value -ge 2000) { $held += 1 }
    }
    $chunk = ([regex]::Matches($text, 'pieces made in place, [1-9]')).Count
    $sm = Get-Content -LiteralPath (Join-Path $dir 'summary.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    return [pscustomobject]@{
        Held = $held; Chunk = $chunk
        Sha = $sm.engineSha256; Bytes = $sm.engineBytes
        Exit = $sm.exitCode; Captures = $sm.exactCaptures
        Var = ($sm.environment.PSObject.Properties.Name -contains 'GTA6_COPY_CHUNK')
    }
}

$a = Measure $sans
$b = Measure $avec
Add-Content -Path $log -Value ("temoin : tenues {0}, pieces {1}, variable={2}, binaire {3} {4} o, exit {5}" -f $a.Held, $a.Chunk, $a.Var, $a.Sha.Substring(0,16), $a.Bytes, $a.Exit)
Add-Content -Path $log -Value ("avec   : tenues {0}, pieces {1}, variable={2}, binaire {3} {4} o, exit {5}" -f $b.Held, $b.Chunk, $b.Var, $b.Sha.Substring(0,16), $b.Bytes, $b.Exit)
if ($a.Sha -ne $b.Sha -or $a.Bytes -ne $b.Bytes) { Add-Content -Path $log -Value 'BINAires-DIFFERENTS'; exit 1 }
if (-not $a.Var -and $b.Var -and $a.Held -ge 3 -and $a.Chunk -eq 0 -and $b.Held -ge 3 -and $b.Chunk -ge 1) {
    Add-Content -Path $log -Value 'PORTE-OK'
} else {
    Add-Content -Path $log -Value 'PORTE-REFUSEE : porter la paire sur les compteurs elle-meme est impossible'
}
& python (Join-Path $perf 'chunk-r75.py') $sans $avec *>> $log
& python (Join-Path $perf 'pair-summary.py') $sans $avec *>> $log
foreach ($n in 1, 2, 3) {
    $pa = Get-ChildItem -LiteralPath (Join-Path $sans 'exact-capture') -Filter '*.png' -EA SilentlyContinue |
        Sort-Object Name | Select-Object -Index ($n - 1)
    $pb = Get-ChildItem -LiteralPath (Join-Path $avec 'exact-capture') -Filter '*.png' -EA SilentlyContinue |
        Sort-Object Name | Select-Object -Index ($n - 1)
    if ($null -eq $pa -or $null -eq $pb) { continue }
    Add-Content -Path $log -Value "--- capture $n"
    & python (Join-Path $perf 'diff-pair.py') $pa.FullName $pb.FullName *>> $log
}
Add-Content -Path $log -Value "=== r75 done $(Get-Date -Format o)"
