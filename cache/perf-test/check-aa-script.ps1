$ErrorActionPreference = 'Stop'
$errors = $null
[void][System.Management.Automation.Language.Parser]::ParseFile(
    'D:\Grand Theft Auto VI\cache\perf-test\aa-gate-runs.ps1', [ref]$null, [ref]$errors)
if ($errors) { $errors | ForEach-Object { $_.Message }; Write-Host ('SYNTAX_ERRORS=' + $errors.Count); exit 1 }
Write-Host 'SYNTAX_OK'
foreach ($d in @(
    'cache-aa-20261130-205947',
    'cache-aa-20261130-205947-a',
    'cache-aa-20261130-205947-b'
)) {
    $p = Join-Path 'D:\Grand Theft Auto VI\cache\perf-test' $d
    if (Test-Path -LiteralPath $p) {
        $files = @(Get-ChildItem -LiteralPath $p -File -Recurse -Force)
        $bytes = ($files | Measure-Object -Property Length -Sum).Sum
        Write-Host ($d + ' files=' + $files.Count + ' bytes=' + $bytes)
    } else {
        Write-Host ($d + ' ABSENT')
    }
}
