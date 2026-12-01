$ErrorActionPreference = 'Stop'
foreach ($name in @('run-direct-diag.ps1', 'aa-gate-runs.ps1', 'preflight-entry-cut.ps1',
    'gate-entry-cut.ps1', 'gate-steered.ps1', 'probe-frozen-intro.ps1',
    'census-steered.ps1', 'freeze-check.ps1', 'pause-check.ps1',
    'pause-converge.ps1', 'gate-paused.ps1', 'alt-refresh.ps1',
    'alt-course.ps1', 'alt-ladder.ps1', 'alt-ladder2.ps1')) {
    $path = Join-Path $PSScriptRoot $name
    $errors = $null
    [void][System.Management.Automation.PSParser]::Tokenize((Get-Content -Raw -LiteralPath $path), [ref]$errors)
    if ($errors.Count) {
        foreach ($e in $errors) { Write-Host ("SYNTAX " + $name + " ligne " + $e.Token.StartLine + " : " + $e.Message) }
    } else {
        Write-Host ("SYNTAX_OK " + $name)
    }
}
