$ErrorActionPreference = 'Stop'
$installer = Get-ChildItem target\release\bundle\nsis\*-setup.exe | Select-Object -First 1
if (-not $installer) { throw "NSIS installer not found" }
Write-Host "Installer: $($installer.Name) ($($installer.Length) bytes)"
if ($installer.Length -lt 4700000) { throw "Installer too small for embedded WebView2 bootstrapper: $($installer.Length) bytes" }
$svi = (Get-Item $installer.FullName).VersionInfo
Write-Host "Setup VersionInfo: Product=$($svi.ProductName) Version=$($svi.ProductVersion) Company=$($svi.CompanyName) Copyright=$($svi.LegalCopyright)"

$p = Start-Process -FilePath $installer.FullName -ArgumentList '/S' -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "Installer exit code $($p.ExitCode)" }

$candidates = @((Join-Path $env:LOCALAPPDATA 'FlowRizn'), (Join-Path $env:LOCALAPPDATA 'Programs\FlowRizn'))
$installDir = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $installDir) { throw "Install dir not found in: $($candidates -join ', ')" }
Write-Host "Install dir: $installDir"
Get-ChildItem $installDir -Recurse | Select-Object FullName, Length | Format-Table -AutoSize | Out-String | Write-Host

$appExe = Get-ChildItem $installDir -Filter *.exe | Where-Object { $_.Name -notmatch '^uninstall' } | Select-Object -First 1
if (-not $appExe) { throw "App exe not found in $installDir" }
foreach ($f in 'licenses\LICENSE.txt', 'licenses\NOTICE.txt', 'licenses\THIRD_PARTY_NOTICES.md') {
  if (-not (Test-Path (Join-Path $installDir $f))) { throw "Missing bundled $f" }
}
$avi = (Get-Item $appExe.FullName).VersionInfo
Write-Host "App VersionInfo: Product=$($avi.ProductName) Version=$($avi.ProductVersion) Company=$($avi.CompanyName) Copyright=$($avi.LegalCopyright)"
if ($avi.LegalCopyright -notmatch 'Wann') { throw "LegalCopyright does not contain Wann" }

$uninstKey = Get-ChildItem 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall' |
  Where-Object { (Get-ItemProperty $_.PSPath).DisplayName -eq 'FlowRizn' } | Select-Object -First 1
if (-not $uninstKey) { throw "Uninstall registry entry for FlowRizn not found" }
$props = Get-ItemProperty $uninstKey.PSPath
Write-Host "Uninstall entry: $($uninstKey.PSChildName) DisplayVersion=$($props.DisplayVersion) Publisher=$($props.Publisher)"

$st = Join-Path $PWD 'st-installed.json'
$sp = Start-Process -FilePath $appExe.FullName -ArgumentList '--selftest', $st -PassThru
if (-not $sp.WaitForExit(180000)) { $sp.Kill(); throw "Installed-app selftest timed out" }
if (-not (Test-Path $st)) { throw "st-installed.json not created (exit $($sp.ExitCode))" }
Get-Content $st
if (-not (Get-Content $st -Raw | ConvertFrom-Json).ok) { throw "Installed-app selftest reported ok=false" }

$uninstaller = Join-Path $installDir 'uninstall.exe'
if (-not (Test-Path $uninstaller)) { throw "uninstall.exe not found in $installDir" }
Start-Process -FilePath $uninstaller -ArgumentList '/S' -Wait | Out-Null
$deadline = (Get-Date).AddSeconds(90)
while ((Get-Date) -lt $deadline) {
  if (-not (Test-Path $appExe.FullName) -and -not (Test-Path $uninstKey.PSPath)) { break }
  Start-Sleep -Seconds 2
}
if (Test-Path $appExe.FullName) { throw "App exe still present after uninstall" }
if (Test-Path $uninstKey.PSPath) { throw "Uninstall registry entry still present after uninstall" }
if (Test-Path $installDir) { Write-Host "Leftovers in install dir:"; Get-ChildItem $installDir -Recurse | Out-String | Write-Host } else { Write-Host "Install dir removed" }
Write-Host "App data kept by design: APPDATA=$(Test-Path (Join-Path $env:APPDATA 'sbs.sltwn.flowrizn')) LOCALAPPDATA=$(Test-Path (Join-Path $env:LOCALAPPDATA 'sbs.sltwn.flowrizn'))"
Write-Host "INSTALL/UNINSTALL TEST PASSED"
