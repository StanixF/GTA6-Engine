# Menage des copies de cache perimees (2 decembre 2026).
#
# Pourquoi : il restait 14 Go libres sur le volume de travail, et une copie de cache
# pese ~940 Mo. Les courses en avaient accumule 109. Ce script ne touche QUE les
# dossiers cache-* que plus aucun .ps1 du dossier ne nomme comme source : les sources
# citees (cache-r92-a-..., cache-aa-..., cache-chaude-r90, cache-pleine-r91,
# cache-profil-r89-present-..., cache-r75-livre, cache-pref-cut, cache-after-run,
# cache-before-run) restent en place. Les journaux de course (chiffres) ne sont pas
# touches : seule la matiere recopiable part.
#
# Regles tenues : chaque dossier retire est ecrit dans le manifeste AVANT suppression,
# avec sa date, son nombre de fichiers et ses octets. Aucune course ne tourne.
$ErrorActionPreference = 'Continue'
$perf = 'D:\Grand Theft Auto VI\cache\perf-test'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$manifest = Join-Path $perf ("menage-cache-{0}.manifest.txt" -f $stamp)
$log = Join-Path $perf ("menage-cache-{0}.out.log" -f $stamp)
Set-Content -LiteralPath $log -Value "=== menage commence $stamp" -Encoding UTF8

function Ecrie($t) { Add-Content -LiteralPath $log -Value $t -Encoding UTF8 }

# 0. Pas une course en train d'ecrire.
$vivants = @(Get-Process -Name 'GTA6' -ErrorAction SilentlyContinue)
if ($vivants.Count -gt 0) { Ecrie 'ARRETE : une course GTA6 tourne deja'; exit 1 }

# 1. Ce que les scripts nomment encore comme source.
$refs = @{}
foreach ($f in @(Get-ChildItem -LiteralPath $perf -Filter '*.ps1')) {
    foreach ($m in @(Select-String -LiteralPath $f.FullName -Pattern 'cache-[A-Za-z0-9_-]+' -AllMatches)) {
        foreach ($g in $m.Matches) { $refs[$g.Value] = $true }
    }
}
Ecrie ("sources citees par les scripts : {0} noms" -f $refs.Count)

# 2. Les dossiers cache-* qui ne sont cites nulle part.
$cibles = @(Get-ChildItem -LiteralPath $perf -Directory -Filter 'cache-*' |
    Where-Object { -not $refs.ContainsKey($_.Name) } | Sort-Object Name)
$garde = @(Get-ChildItem -LiteralPath $perf -Directory -Filter 'cache-*' |
    Where-Object { $refs.ContainsKey($_.Name) } | Sort-Object Name)
Ecrie ("dossiers cache-* : {0} au total, {1} gardes car cites, {2} a retirer" -f `
    @($garde).Count + @($cibles).Count, $garde.Count, $cibles.Count)
foreach ($g in $garde) { Ecrie ("    garde : " + $g.Name) }

Set-Content -LiteralPath $manifest -Value "manifeste du menage de cache -- $stamp" -Encoding UTF8
Add-Content -LiteralPath $manifest -Value "un dossier par ligne : nom | octets | fichiers | DerniereEcriture" -Encoding UTF8

$totalOctets = [long]0
$retires = 0
foreach ($d in $cibles) {
    $fichiers = @(Get-ChildItem -LiteralPath $d.FullName -Recurse -File -ErrorAction SilentlyContinue)
    $octets = [long]0
    foreach ($x in $fichiers) { $octets += $x.Length }
    Add-Content -LiteralPath $manifest -Value ("{0} | {1} | {2} | {3}" -f $d.Name, $octets, $fichiers.Count, $d.LastWriteTime.ToString('o')) -Encoding UTF8
    try {
        Remove-Item -LiteralPath $d.FullName -Recurse -Force
        $totalOctets += $octets
        $retires++
        if (($retires % 10) -eq 0) {
            Ecrie ("    {0} retires, {1:N1} Go rendus" -f $retires, ($totalOctets / 1GB))
        }
    } catch {
        Ecrie ("    ECHEC sur {0} : {1}" -f $d.Name, $_.Exception.Message.Split([char]10)[0])
    }
}
Ecrie ("=== {0} dossiers retires, {1:N1} Go rendus" -f $retires, ($totalOctets / 1GB))
$libre = (Get-PSDrive D).Free
Ecrie ("espace libre D: maintenant : {0:N1} Go" -f ($libre / 1GB))
Ecrie "MENAGE-TERMINEE $(Get-Date -Format o)"
