param([ValidateSet("debug","release")] [string]$Profile="debug")
$ErrorActionPreference="Stop"
$destination=Join-Path $PSScriptRoot "target/$Profile"
$hash="9f7cb0c52e4e1297aa5ab2e33fe59273b81646a8d93b9361042d8d4c875d3af5"
$archive=Join-Path $PSScriptRoot "target/libmpv.7z"
$source="https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/mpv-dev-x86_64-20261210-git-afd386480c.7z"
New-Item -ItemType Directory -Force $destination | Out-Null
if (!(Test-Path -LiteralPath $archive)) {
    Invoke-WebRequest -Uri $source -OutFile $archive
}
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $hash) {
    throw "Unexpected libmpv archive checksum. Check the download before continuing."
}
tar.exe -xf $archive -C $destination libmpv-2.dll
if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath (Join-Path $destination 'libmpv-2.dll'))) {
    throw "Unable to unpack the Windows player library."
}
