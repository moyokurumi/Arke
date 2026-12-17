$ErrorActionPreference = 'Stop'
$progId = 'Moyokurumi.ArkeZip.Installed'
$classes = 'HKCU:\Software\Classes'
$choice = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.zip\UserChoice'
function ZipDefault {
    $class = if (Test-Path -LiteralPath "$classes\.zip") { (Get-Item -LiteralPath "$classes\.zip").GetValue('') }
    $chosen = if (Test-Path -LiteralPath $choice) { (Get-Item -LiteralPath $choice).GetValue('ProgId') }
    return "$class|$chosen"
}
$before = ZipDefault
$dest = Join-Path $env:RUNNER_TEMP 'Arke installer smoke test'
$setup = Join-Path $PWD 'output\ArkeMoyo-Zip-Setup-x64.exe'
$p = Start-Process -FilePath $setup -ArgumentList "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR=""$dest""" -WindowStyle Hidden -PassThru -Wait
if ($p.ExitCode -ne 0) { throw "Setup exited with $($p.ExitCode)" }
$exe = Join-Path $dest 'ArkeMoyoInstalled.exe'
try {
    if (-not (Test-Path -LiteralPath (Join-Path $dest 'portable.txt') -PathType Leaf)) { throw 'Settings isolation marker missing' }
    if ((Get-FileHash $exe).Hash -ne (Get-FileHash stage/ArkeMoyo.exe).Hash) { throw 'Installed executable differs from tested build' }
    $command = (Get-Item -LiteralPath "$classes\$progId\shell\open\command").GetValue('')
    if ($command -ne ('"{0}" "%1"' -f $exe)) { throw "ZIP launch command mismatch: $command" }
    $with = Get-Item -LiteralPath "$classes\.zip\OpenWithProgids"
    if ($with.GetValueNames() -notcontains $progId) { throw 'ZIP Open With registration missing' }
    $reg = Get-Item -LiteralPath 'HKCU:\Software\RegisteredApplications'
    if ($reg.GetValueNames() -notcontains 'Arke Moyo ZIP (Installed)') { throw 'Windows application registration missing' }
    if ((ZipDefault) -ne $before) { throw 'Setup changed the ZIP default' }
} finally {
    $uninstall = Join-Path $dest 'unins000.exe'
    $p = Start-Process -FilePath $uninstall -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -WindowStyle Hidden -PassThru -Wait
    if ($p.ExitCode -ne 0) { throw "Uninstall exited with $($p.ExitCode)" }
}
if (Test-Path -LiteralPath $exe) { throw 'Uninstaller left the application executable' }
if (Test-Path -LiteralPath "$classes\$progId") { throw 'Uninstaller left the ZIP ProgID' }
if ((Test-Path -LiteralPath "$classes\.zip\OpenWithProgids") -and ((Get-Item -LiteralPath "$classes\.zip\OpenWithProgids").GetValueNames() -contains $progId)) { throw 'Uninstaller left the Open With entry' }
if ((ZipDefault) -ne $before) { throw 'Uninstall changed the ZIP default' }
Write-Output 'Install/uninstall, binary integrity, and ZIP association checks passed.'
