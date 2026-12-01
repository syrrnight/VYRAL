param(
    [string]$WixDirectory
)

$ErrorActionPreference = 'Stop'
$appRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$manifest = Join-Path $appRoot 'Cargo.toml'
$manifestText = Get-Content -LiteralPath $manifest -Raw
$versionMatch = [regex]::Match($manifestText, '(?m)^version\s*=\s*"([^"]+)"')
if (-not $versionMatch.Success) {
    throw 'Could not read the desktop app version from Cargo.toml.'
}
$version = $versionMatch.Groups[1].Value
if ($version -notmatch '^(?<product>\d+\.\d+\.\d+)(?:-nightly\.\d+)?$') {
    throw "Unsupported desktop release version '$version'."
}
$productVersion = $Matches.product

if (-not $WixDirectory) {
    $WixDirectory = $env:WIX3_HOME
}
if (-not $WixDirectory) {
    $WixDirectory = Join-Path ${env:ProgramFiles(x86)} 'WiX Toolset v3.14\bin'
}
if (-not (Test-Path -LiteralPath (Join-Path $WixDirectory 'candle.exe'))) {
    throw 'Set WIX3_HOME or pass -WixDirectory to a WiX Toolset 3.14 bin folder.'
}

$binDir = Join-Path $appRoot 'target\release'
& cargo build --locked --release --manifest-path $manifest
if ($LASTEXITCODE -ne 0) {
    throw "cargo build failed with exit code $LASTEXITCODE."
}

$objDir = Join-Path $appRoot 'target\wix'
New-Item -ItemType Directory -Force -Path $objDir | Out-Null
$wixobj = Join-Path $objDir 'aveu.wixobj'
$msi = Join-Path $appRoot "target\aveu-setup-$version.msi"

& (Join-Path $WixDirectory 'candle.exe') -nologo -arch x64 "-dVersion=$productVersion" "-dBinDir=$binDir" "-dAppRoot=$appRoot" -out $wixobj (Join-Path $PSScriptRoot 'aveu.wxs')
if ($LASTEXITCODE -ne 0) {
    throw "WiX candle failed with exit code $LASTEXITCODE."
}
& (Join-Path $WixDirectory 'light.exe') -nologo -out $msi $wixobj
if ($LASTEXITCODE -ne 0) {
    throw "WiX light failed with exit code $LASTEXITCODE."
}

Get-Item -LiteralPath $msi | Select-Object FullName, Length
