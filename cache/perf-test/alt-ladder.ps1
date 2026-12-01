# L'echelle qui atteint le mur : une course par commutateur, chacun alterne DANS sa course.
#
# Pourquoi cette forme : la porte A/A entre deux courses ne tombe pas a zero (scene en pause :
# 21,4 millions d'octets differents sur 33,2 ; 174 dessins d'un cote, 156/136 de l'autre), donc
# aucun ecart entre deux courses ne s'interprete. Huit commutateurs du moteur portent un mode
# « alt » -- vingt secondes avec, vingt sans, dans le meme process sur la meme marche -- et leur
# bascule est dite dans le journal. Chacun rend donc un vrai comparatif sans determinisme
# inter-courses.
#
# Premiere marche deja jouee (course 20261201-020410-alt-refresh) : GTA6_REFRESH_ONCE ne bouge
# rien -- 16 372 refreshements par image sans, 16 374 avec ; copies 108,2 -> 104,4 ms pour des
# dessins qui chutent de 11 % dans le meme temps. Le bloc des refreshements n'est donc pas le mur.
#
# Ordre choisi sur l'anatomie mesuree de cette meme course (medianes, scene en jeu) :
#   prep ~195 ms (copies ~105, textures ~50), GPU ~120, copie de retour ~85, passes de tas ~100,
#   image ~450-480 ms. Les marches ci-dessous visent chacun de ces blocs.
#
# Une seule mesure active : la boucle est sequentielle. Rapport cumule : alt-ladder.txt.
param(
    [int]$Seconds = 200,
    [string[]]$Vars = @(
        'GTA6_SPREAD',            # les groupes de fils serres du titre tournent-ils sur plus de processeur ?
        'GTA6_CARD_REHASH_RUNS',  # les passes de rehash de la carte (~100 ms de tas)
        'GTA6_BACK_OWN_VIEW',     # la copie de retour par nos vues (~85 ms)
        'GTA6_VIEW_KNOWN',        # la memoire de vue reste connue pendant sa garde (les watches)
        'GTA6_JOIN_PARTS',        # les parties d'une soumission reunies en une seule hote
        'GTA6_ASYNC_PRESENT',     # les presentations passent derriere la file
        'GTA6_WINDOW_JUMP'        # un record hors de la marche de la fenetre rouvre la fenetre
    )
)

$ErrorActionPreference = 'Continue'
$report = Join-Path $PSScriptRoot 'alt-ladder.txt'

foreach ($var in $Vars) {
    $label = 'alt-' + ($var -replace '^GTA6_', '').ToLower()
    $transcript = Join-Path $PSScriptRoot "$label.txt"
    Write-Host ("=== " + $var + "  " + (Get-Date -Format 'HH:mm:ss'))
    try {
        & (Join-Path $PSScriptRoot 'alt-course.ps1') -Var $var -Label $label -Seconds $Seconds *> $transcript
    } catch {
        Write-Host ("ECHEC " + $var + " : " + $_.Exception.Message)
        continue
    }
    $found = Select-String -Path $transcript -Pattern '^Output: (.+)$' | Select-Object -Last 1
    if (-not $found) {
        Write-Host ("PAS DE DOSSIER POUR " + $var + " -- voir " + (Split-Path $transcript -Leaf))
        continue
    }
    $run = $found.Matches[0].Groups[1].Value
    Write-Host ("DOSSIER " + (Split-Path $run -Leaf))
    ("`n### " + $var + "  " + (Get-Date -Format 'HH:mm:ss') + "  " + (Split-Path $run -Leaf)) |
        Out-File -Append -Encoding utf8 -FilePath $report
    python (Join-Path $PSScriptRoot 'alt-summary.py') $run 2>&1 |
        Out-File -Append -Encoding utf8 -FilePath $report
}

Write-Host 'LADDER_DONE'
