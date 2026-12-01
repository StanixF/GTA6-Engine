# Course unique : la scene en pause CONVERGE-t-elle vers une image fixe ?
#
# Ce que la course pause-check (20261201-013622) a mesure, et why this one exists.
# Two captures 40 presentations apart while the title is paused (frames 1397 and
# 1437, i.e. offsets 60 and 100 after play entry, Esc pressed at offset 20) are
# NOT identical — but they are almost identical, and not everywhere :
#
#   pixels differents          1 630 389 sur 8 294 400  = 19,657 %
#   octets de canal differentes 4 725 362 sur 33 177 600 = 14,2426 %
#   ecart maximal par canal    8 sur 255
#   ecart moyen sur ce qui change 1,39
#   rangees touchees           2160 sur 2160
#   COLONNES touchees          1088 sur 3840  ( spans 0..1087 )
#
# So the right 71 % of the frame is byte-identical across 40 presentations, and
# what moves on the left moves by at most 8 units of 255. A live world does not
# behave like that: the same pair of captures straddling the pause (frames 1342
# and 1397) differs over ALL 3840 columns with a maximal delta of 255 and a mean
# of 48. The world is stopped; something with a very small amplitude still
# breathes on the left of the frame, which is what a temporal filter still
# converging on a frozen scene looks like.
#
# The question this course answers: does that breathing DIE? Five captures at
# widening offsets after the pause — 40, 80, 160, 320, 640 presentations — priced
# by diff-pair.py. If the maximal delta falls (8, then less, then zero), a paused
# scene left long enough becomes a reference scene where the founder's zero-byte
# gate CAN be satisfied, and the A/A pair is played on it. If the delta stops
# falling, the animation is driven by something that never settles, and the gate
# has to be re-defined with numbers in front of the founder rather than quietly.
#
# Paused frames cost 33-35 ms (measured: the course ends at 29,0 / 29,9 / 28,7 /
# 29,5 fps with 84-88 draws/frame), so offset 640 lands ~22 s after the pause and
# the whole course stays far inside the 200 s the title survives.
param(
    [int]$Seconds = 200,
    [string]$BaseCache = 'cache\perf-test\cache-pref-cut',
    [string]$Label = 'pause-converge'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'

$cache = Join-Path $root "cache\perf-test\cache-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root $BaseCache) -Destination $cache -Recurse
$data = Join-Path $root "cache\perf-test\saves-$Label-$stamp"
Copy-Item -LiteralPath (Join-Path $root 'cache\perf-test\saves-optiscaler-gameplay-preflight') -Destination $data -Recurse

$EnterPresses = @(for ($n = 100; $n -le 7000; $n += 200) { "$n`:Enter" })

& (Join-Path $PSScriptRoot 'run-direct-diag.ps1') `
    -Seconds $Seconds `
    -Label $Label `
    -SceneId "converge-$stamp" `
    -DataDir $data `
    -CacheMode 'warm' `
    -CacheDir $cache `
    -RequireGameplayAfter 150 `
    -MinimumDraws 2000 `
    -KeysFrames ($EnterPresses -join ',') `
    -ExactCapture `
    -RelativeCapture `
    -CaptureFrames @(40, 80, 160, 320, 640) `
    -Variables @('GTA6_CLOCK_STEP=33333', 'GTA6_KEYS_STOP_AT_ENTRY=1', 'GTA6_KEYS_AFTER_ENTRY=20:Esc:2')
