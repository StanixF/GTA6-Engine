$ErrorActionPreference="Continue"
Set-Location "D:\Grand Theft Auto VI"
& powershell -NoProfile -ExecutionPolicy Bypass -File "D:\Grand Theft Auto VI\sdk\Tools\Builduild-for-install.ps1" -Configuration release 2>&1 | Out-File -Encoding utf8 "D:\Grand Theft Auto VI\cache\perf-test\lto-build.log"
Add-Content -LiteralPath "D:\Grand Theft Auto VI\cache\perf-test\lto-build.done" -Value ("exit=" + $LASTEXITCODE + " " + (Get-Date -Format o))
