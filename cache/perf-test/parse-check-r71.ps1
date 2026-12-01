param([string]$Path)
$tokens = $null
$errors = $null
[System.Management.Automation.Language.Parser]::ParseFile($Path, [ref]$tokens, [ref]$errors) | Out-Null
"$([System.IO.Path]::GetFileName($Path)) erreurs=$($errors.Count)"
$errors | ForEach-Object { "  ligne $($_.Extent.StartLineNumber) : $($_.Message)" }
exit $errors.Count
