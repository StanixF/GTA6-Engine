$ErrorActionPreference = 'Stop'
$root = 'D:\Grand Theft Auto VI'
$engine = Join-Path $root 'GTA6.exe'
$harness = Join-Path $root 'cache\perf-test\run-direct-diag.ps1'
$marker = Join-Path $root 'cache\perf-test\pair-r44-livre.progress.txt'

# Judge GTA6_INDIRECT_WINDOW on the binary the founder actually plays.
# The preflight of 15:51 (20261129-155130-preflight-clefs-livre-r44, engine
# d9d879b2431d03bc0b9c668e21960c7fe024a52f7c369abaea2a8909083c98bd) already proved the
# delivered release walks into the game: 6 336 draws/frame at 1 273,8 ms, 5 546 draws,
# 4 825 draws, and the intro cinematic screens. One variable here: the indirect window.
# Same save clones (both copied from `saves` before either ran), same key recipe, same
# captures. The recipe is the preflight's plus two presses so the tail of the course
# sits in a settled scene instead of the cinematic.
$keys = '45:Enter:1.5,75:Enter:1.5,105:Enter:1.5,135:Enter:1.5,160:Enter:1.5,205:Enter:1.5,250:Enter:1.5'

function Get-InGameReadings([string] $dir) {
    $path = Join-Path $dir 'stderr.log'
    if (-not (Test-Path -LiteralPath $path)) { return @() }
    $text = [IO.File]::ReadAllText($path) -replace "`0", ''
    $out = @()
    foreach ($m in [regex]::Matches($text, '([\d.]+) fps, ([\d.]+) ms/frame[^)]*\), (\d{2,}) draws/frame, dropped (\d+)')) {
        $out += [pscustomobject]@{
            fps     = [double] $m.Groups[1].Value
            ms      = [double] $m.Groups[2].Value
            draws   = [int] $m.Groups[3].Value
            dropped = [int] $m.Groups[4].Value
        }
    }
    return $out
}

function Report([string] $label, [string] $dir) {
    $all = Get-InGameReadings $dir
    $set = @($all | Where-Object { $_.draws -ge 2000 })
    $line = "$label readings=$($all.Count) settled=$($set.Count)"
    if ($set.Count) {
        $sorted = @($set | Sort-Object ms)
        $mid = $sorted[[int] ($sorted.Count / 2)]
        $line += " medianMs=$($mid.ms) minMs=$(($set | Measure-Object ms -Minimum).Minimum) maxMs=$(($set | Measure-Object ms -Maximum).Maximum)"
        $line += " maxDraws=$(($set | Measure-Object draws -Maximum).Maximum)"
        $line += " droppedMax=$(($set | Measure-Object dropped -Maximum).Maximum)"
        $under = @($set | Where-Object { $_.ms -le 67 }).Count
        $line += " under67ms=$under"
    }
    Add-Content -Path $marker -Value $line
    return $set
}

Set-Content -Path $marker -Value "start $(Get-Date -Format o)"
foreach ($side in @('a', 'b')) {
    $clone = Join-Path $root "saves-r44$side"
    if (-not (Test-Path -LiteralPath $clone)) {
        Copy-Item -LiteralPath (Join-Path $root 'saves') -Destination $clone -Recurse
    }
}
if ($env:GTA6_INDIRECT_WINDOW) { Remove-Item Env:GTA6_INDIRECT_WINDOW }

& $harness -Seconds 360 -Label 'fenetres-hors-r44a-livre' -Keys $keys -Engine $engine `
    -DataDir (Join-Path $root 'saves-r44a') -CaptureAt @(70, 200, 300)
Add-Content -Path $marker -Value "control-done $(Get-Date -Format o)"

$env:GTA6_INDIRECT_WINDOW = '1'
& $harness -Seconds 360 -Label 'fenetres-allume-r44b-livre' -Keys $keys -Engine $engine `
    -DataDir (Join-Path $root 'saves-r44b') -CaptureAt @(70, 200, 300)
Remove-Item Env:GTA6_INDIRECT_WINDOW
Add-Content -Path $marker -Value "candidate-done $(Get-Date -Format o)"

foreach ($name in @('*-fenetres-hors-r44a-livre', '*-fenetres-allume-r44b-livre')) {
    $dir = Get-ChildItem -LiteralPath (Join-Path $root 'cache\perf-test') -Directory |
        Where-Object Name -like $name | Sort-Object Name | Select-Object -Last 1
    Report $dir.Name $dir.FullName | Out-Null
}
Add-Content -Path $marker -Value 'pair-done'
