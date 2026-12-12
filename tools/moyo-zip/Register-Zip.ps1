# Adds the portable build to Open with. Does not change the default app.
param([string]$Exe = (Join-Path $PSScriptRoot 'ArkeMoyo.exe'), [switch]$Unregister)
$ErrorActionPreference = 'Stop'
$progId = 'Moyokurumi.ArkeZip'
$classes = 'HKCU:\Software\Classes'
$openWith = "$classes\.zip\OpenWithProgids"
$program = "$classes\$progId"
if ($Unregister) {
    if (Test-Path -LiteralPath $openWith) {
        Remove-ItemProperty -LiteralPath $openWith -Name $progId -ErrorAction SilentlyContinue
    }
    if (Test-Path -LiteralPath "$program\shell\open\command") {
        Remove-Item -LiteralPath "$program\shell\open\command"
        Remove-Item -LiteralPath "$program\shell\open"
        Remove-Item -LiteralPath "$program\shell"
        Remove-Item -LiteralPath $program
    }
    return
}
$path = (Get-Item -LiteralPath $Exe).FullName
if ([IO.Path]::GetFileName($path) -ne 'ArkeMoyo.exe') {
    throw 'Use the separate ArkeMoyo.exe build, not official arke.exe.'
}
$marker = Join-Path ([IO.Path]::GetDirectoryName($path)) 'portable.txt'
if (-not (Test-Path -LiteralPath $marker -PathType Leaf)) {
    throw 'portable.txt must be beside the executable to isolate settings from the official app.'
}
New-Item -Path "$program\shell\open\command" -Force | Out-Null
Set-Item -LiteralPath $program -Value 'Arke Moyo ZIP'
Set-Item -LiteralPath "$program\shell\open\command" -Value ('"{0}" "%1"' -f $path)
if (-not (Test-Path -LiteralPath $openWith)) {
    New-Item -Path $openWith -Force | Out-Null
}
New-ItemProperty -LiteralPath $openWith -Name $progId -PropertyType String -Value '' -Force | Out-Null
Write-Output 'Registered as an option. Choose it for .zip in Open with.'
