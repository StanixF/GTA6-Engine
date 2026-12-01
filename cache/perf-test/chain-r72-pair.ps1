$ErrorActionPreference = 'Continue'
$root = 'D:\Grand Theft Auto VI'
$perf = Join-Path $root 'cache\perf-test'
$log = Join-Path $perf 'sans-attente-r72.out.log'
Set-Content -Path $log -Value "start $(Get-Date -Format o)"
$script = Join-Path $perf 'nowait-r72.ps1'
$env:PYTHONIOENCODING = 'utf-8'

function Newlines($dir, $pattern) {
    $text = Get-Content -LiteralPath (Join-Path $dir 'stderr.log') -Raw -Encoding UTF8
    return ([regex]::Matches($text, $pattern)).Count
}

function Report($pair, $tag) {
    Add-Content -Path $log -Value "=== $tag"
    & python (Join-Path $perf 'nowait-r72.py') $pair[0] $pair[1] *>> $log
    & python (Join-Path $perf 'pair-summary.py') $pair[0] $pair[1] *>> $log
}

function Newest($filter) {
    $d = Get-ChildItem -LiteralPath $perf -Directory -Filter $filter |
        Where-Object { $_.Name -notlike 'saves-*' -and $_.Name -notlike 'cache-*' } |
        Sort-Object Name | Select-Object -Last 1
    if ($null -eq $d) { return $null }
    return $d.FullName
}

# 1) Prefiltre 90 s COTE ATTENTE : la porte est que le titre entre en jeu (dessins > 2 000) et
#    que l'attente de la memoire du titre apparaisse vraiment dans le journal — sinon la
#    variante 0 ne change rien de jouable et la paire n'a pas de sens.
& $script -Preflight -Off
Add-Content -Path $log -Value "=== preflight returned $(Get-Date -Format o)"
$pre = Newest '*-sans-attente-preflight-r72*'
if ($null -eq $pre) { Add-Content -Path $log -Value 'NO-PREFLIGHT-RUN'; exit 1 }
$held = Newlines $pre 'draws/frame'
# Porte de la variante : la ligne `read through the kernel` n'existe qu'avec le sans-attente
# allume (elle n'est imprimee que si des rafraichissements ont relu en tier). Zero ici prouve
# que GTA6_TEXTURE_NO_WAIT=0 est bien arrive jusqu'au moteur ; un nombre prouve que la variable
# n'a pas passe et la paire n'aurait aucun sens.
$kernel = Newlines $pre 'read through the kernel'
Add-Content -Path $log -Value "preflight $pre : lignes tenues $held, lignes de relecture noyau $kernel"
if ($held -lt 3) { Add-Content -Path $log -Value 'PREFLIGHT-REFUSED : pas de lignes en jeu'; exit 1 }
if ($kernel -gt 0) {
    Add-Content -Path $log -Value 'PREFLIGHT-REFUSE : le sans-attente relit encore — la variable na pas passe'
    exit 1
}

# 2) Deux paires de 300 s, ordre inverse : une seule mesure active a la fois, meme binaire,
#    meme graine, cache chaud neuf par course. (Lecon du 1/12 : une paire A/A rendait deja un
#    differentiel de 4 017 dessins a l'ecart 5 — l'ordre compte, donc il se joue dans les deux
#    sens avant de citer un pourcentage.)
& $script
$sansA = Newest '*-sans-attente-r72-relit'
& $script -Off
$offA = Newest '*-sans-attente-r72-attend'
if ($null -eq $sansA -or $null -eq $offA) { Add-Content -Path $log -Value 'COURSES-MANQUANTES (1re paire)'; exit 1 }
Report @($sansA, $offA) 'paire 1 : relit puis attend'

& $script -Off
$offB = Newest '*-sans-attente-r72-attend'
& $script
$sansB = Newest '*-sans-attente-r72-relit'
if ($null -eq $offB -or $null -eq $sansB) { Add-Content -Path $log -Value 'COURSES-MANQUANTES (2e paire)'; exit 1 }
Report @($offB, $sansB) 'paire 2 : attend puis relit'

foreach ($r in @($sansA, $offA, $offB, $sansB)) {
    Add-Content -Path $log -Value "$([IO.Path]::GetFileName($r)) captures: $((Get-ChildItem -LiteralPath (Join-Path $r 'exact-capture') -ErrorAction SilentlyContinue).Count)"
}
Add-Content -Path $log -Value "=== r72 done $(Get-Date -Format o)"
