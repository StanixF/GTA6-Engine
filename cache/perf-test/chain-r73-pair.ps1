$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$perf = Join-Path $root 'cache\perf-test'
$log = Join-Path $perf 'tour-avant-relecture-r73.out.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$script = Join-Path $perf 'turnfirst-r73.ps1'
$reader = Join-Path $perf 'nowait-r72.py'
$env:PYTHONIOENCODING = 'utf-8'

function Newlines($dir, $pattern) {
    $text = Get-Content -LiteralPath (Join-Path $dir 'stderr.log') -Raw -Encoding UTF8
    return ([regex]::Matches($text, $pattern)).Count
}

function Newest($filter) {
    $d = Get-ChildItem -LiteralPath $perf -Directory -Filter $filter |
        Where-Object { $_.Name -notlike 'saves-*' -and $_.Name -notlike 'cache-*' } |
        Sort-Object Name | Select-Object -Last 1
    if ($null -eq $d) { return $null }
    return $d.FullName
}

# La colonne qui prouve que la porte a agi : mediane de `N.N read through the kernel`.
function KernelMedian($dir) {
    $out = & python $reader $dir 2>&1 | Out-String
    $m = [regex]::Match($out, 'lectures noyau entieres\s*:\s*([\d ]+[\d.]+)')
    if (-not $m.Success) { return $null }
    return [double]($m.Groups[1].Value -replace ' ', '')
}

function Report($a, $b, $tag) {
    Add-Content -Path $log -Value "=== $tag : $([IO.Path]::GetFileName($a)) contre $([IO.Path]::GetFileName($b)) $(Get-Date -Format o)"
    & python $reader $a $b *>> $log
    & python (Join-Path $perf 'pair-summary.py') $a $b *>> $log
}

# 1) Prefiltre 120 s AVEC l'interrupteur. Double porte : le titre est entre en jeu (lignes
#    draws/frame) ET les relectures noyau ont vraiment chute (<= 100 par image contre ~209 a
#    r70). Sans la seconde, la paire jugerait un interrupteur qui n'a rien touche.
& $script -Preflight -With
$pre = Newest '*-tour-avant-relecture-preflight-r73*'
Add-Content -Path $log -Value "=== preflight returned $(Get-Date -Format o) : $pre"
if ($null -eq $pre) { Add-Content -Path $log -Value 'NO-PREFLIGHT-RUN'; exit 1 }
$held = Newlines $pre 'draws/frame'
$kernel = KernelMedian $pre
Add-Content -Path $log -Value "preflight : lignes tenues $held, relectures noyau/image $kernel"
if ($held -lt 3) { Add-Content -Path $log -Value 'PREFLIGHT-REFUSED : pas de lignes en jeu'; exit 1 }
if ($null -eq $kernel -or $kernel -gt 100.0) {
    Add-Content -Path $log -Value 'PREFLIGHT-REFUSE : les relectures noyau ne tombent pas — la porte remantee ne joue pas'
    exit 1
}

# 2) Deux paires de 300 s, ordre inverse.
& $script
$sansA = Newest '*-tour-avant-relecture-r73-sans'
& $script -With
$avecA = Newest '*-tour-avant-relecture-r73-avec'
if ($null -eq $sansA -or $null -eq $avecA) { Add-Content -Path $log -Value 'COURSES-MANQUANTES (1re paire)'; exit 1 }
Report $sansA $avecA 'paire 1 : sans puis avec'

& $script -With
$avecB = Newest '*-tour-avant-relecture-r73-avec'
& $script
$sansB = Newest '*-tour-avant-relecture-r73-sans'
if ($null -eq $avecB -or $null -eq $sansB) { Add-Content -Path $log -Value 'COURSES-MANQUANTES (2e paire)'; exit 1 }
Report $avecB $sansB 'paire 2 : avec puis sans'

# 3) Les images : la porte ne doit rien couter a l'ecran. Chaque course a ses captures exactes
#    aux memes instants (60/160/260 s) ; `image-similarity.py` rend l'ecart canal par canal.
foreach ($pair in @(, @($sansA, $avecA)), @($avecB, $sansB)) {
    foreach ($n in 1, 2, 3) {
        $a = Get-ChildItem -LiteralPath (Join-Path $pair[0] 'exact-capture') -Filter '*.png' -ErrorAction SilentlyContinue |
            Sort-Object Name | Select-Object -Index ($n - 1)
        $b = Get-ChildItem -LiteralPath (Join-Path $pair[1] 'exact-capture') -Filter '*.png' -ErrorAction SilentlyContinue |
            Sort-Object Name | Select-Object -Index ($n - 1)
        if ($null -eq $a -or $null -eq $b) { continue }
        Add-Content -Path $log -Value "--- capture $n : $([IO.Path]::GetFileName($pair[0])) contre $([IO.Path]::GetFileName($pair[1]))"
        & python (Join-Path $perf 'image-similarity.py') $a.FullName $b.FullName *>> $log
        # La ressemblance descend a 64x36 : elle rate un texture qui manque. `diff-pair.py`
        # compare les octets reels et rend la part de pixels differents et sa boite.
        & python (Join-Path $perf 'diff-pair.py') $a.FullName $b.FullName *>> $log
    }
}
foreach ($r in @($sansA, $avecA, $avecB, $sansB)) {
    Add-Content -Path $log -Value "$([IO.Path]::GetFileName($r)) captures: $((Get-ChildItem -LiteralPath (Join-Path $r 'exact-capture') -ErrorAction SilentlyContinue).Count)"
}
Add-Content -Path $log -Value "=== r73 done $(Get-Date -Format o)"
