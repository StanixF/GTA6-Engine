# Quelle resolution l'ecran presente au moment des mesures (sans P/Invoke :
# CIM lit ce que le pilote declare).
Add-Type -AssemblyName System.Windows.Forms
[System.Windows.Forms.Screen]::AllScreens | ForEach-Object {
    Write-Host ($_.DeviceName + ' bounds=' + $_.Bounds.ToString() + ' primary=' + $_.Primary)
}
Get-CimInstance -ClassName Win32_VideoController | ForEach-Object {
    Write-Host ($_.Name + ' = ' + $_.CurrentHorizontalResolution + 'x' + $_.CurrentVerticalResolution +
        ' @ ' + $_.CurrentRefreshRate + ' Hz, driver=' + $_.DriverVersion)
}
