# Deuxieme echelle alternee : la retenue du tracé de rayons, puis l'eparpillement avec reserves.
#
# Pourquoi ces deux marches-la :
#   * GTA6_BVH_HOLD : le constructeur de structures du titre ne tourne jamais (400 a 2 171 de ses
#     etages refuses PAR IMAGE dans les courses du 1/12), mais les programmes qui PARCOURIENT ces
#     structures courent quand meme. La seule mesure precedente (30/11, binaire de l'epoque) tenait
#     « 6 envoyages retenus par image » et une image a 451,0 ms contre 496,4 ms pendant que la scene
#     perdait du poids -- donc rien de defendable. Cette marche est nee de la question du fondateur :
#     « le ray tracing du jeu est-il bien desactive ? ». Le mode alt vient d'etre ecrit (pipeline.rs,
#     meme idiome que les sept autres) : vingt secondes retenu, vingt non, dans la MEME marche.
#   * GTA6_SPREAD : la premiere marche (20261201-021415) n'a jamais bascule -- le module dit
#     « no spare processors (all cores are alike and GTA6_SPREAD_SPARE names none) ». Il faut donc
#     NOMMER les processeurs de reserve. 0xFFF = les douze logiques du poste, masquee par
#     l'affinite du processus par le module lui-meme : les groupes surcharges peuvent utiliser tout
#     le poste au lieu des seuls coeurs que l'epinglage console reserve.
#
# Une seule mesure active : les marches tournent l'une apres l'autre, et chaque lecture est appendue
# a alt-ladder2.txt par alt-summary.py (cases de dessins + epreuve par permutation + anatomie appariee).
param(
    [int]$Seconds = 200,
    [string]$Steps = 'BVH_HOLD,SPREAD',
    [string]$Out = 'alt-ladder2.txt'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$out = Join-Path $PSScriptRoot $Out

# Le modificateur de la marche SPREAD : les processeurs de reserve, a nommer sinon rien ne s'elargit.
$extras = @{
    'BVH_HOLD' = @()
    'SPREAD'   = @('GTA6_SPREAD_SPARE=0xFFF')
}

foreach ($step in ($Steps -split ',')) {
    $var = "GTA6_$($step.Trim())"
    Add-Content -LiteralPath $out -Value "==================== $var $(Get-Date -Format 'HH:mm:ss')"
    $text = & (Join-Path $PSScriptRoot 'alt-course.ps1') -Var $var -Seconds $Seconds -Extra $extras[$step.Trim()] 2>&1 | Out-String
    # Add-Content et pas Set-Content : PowerShell 5.1 ne connait pas -Append sur Set-Content,
    # et c'est ce qui a tue la premiere moitie de alt-ladder2.txt le 1/12 a 03:02.
    Add-Content -LiteralPath $out -Value $text -Encoding utf8
    # Le dossier se lit DANS la sortie de cette marche : chercher le dernier
    # « Output: » du fichier trouvait celui d'une course precedente (1/12, la
    # lecture de SPREAD est partie juger le dossier d'avant).
    $line = @([regex]::Matches($text, '(?m)^Output: (.+)$') | Select-Object -Last 1)
    $run = if ($line.Count) { $line[0].Groups[1].Value.Trim() } else { '' }
    if ($run) {
        Add-Content -LiteralPath $out -Value "-------------------- lecture $run"
        python (Join-Path $PSScriptRoot 'alt-summary.py') $run 2>&1 | Add-Content -LiteralPath $out
    } else {
        Add-Content -LiteralPath $out -Value "AUCUN dossier de course annonce -- lire la sortie ci-dessus."
    }
}
Write-Host "LADDER2 DONE -> $out"
