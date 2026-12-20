
[CmdletBinding()]
param([ValidatePattern('^[0-9A-Fa-f]{40}$')][string]$Thumbprint)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
function Protect-CielataBinary([string]$Path) {
    if (!$Thumbprint) { return }
    $tool = (Get-Command signtool.exe).Source
    & $tool sign /sha1 $Thumbprint /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $Path
    if ($LASTEXITCODE) {throw 'Signing failed'}
    & $tool verify /pa $Path
    if ($LASTEXITCODE) {throw 'Signature verification failed'}
}
cargo build --release --locked --offline
if ($LASTEXITCODE) {throw 'Release build failed'}
$mode = if ($Thumbprint) {'signed'} else {'unsigned'}
$out = Join-Path $PSScriptRoot "target/windows-$mode"
New-Item -ItemType Directory -Force -Path $out | Out-Null
Copy-Item -LiteralPath target/release/cielata.exe,target/debug/libmpv-2.dll,CREDITS.txt -Destination $out -Force
Protect-CielataBinary "$out/cielata.exe"
$zip = "$out/Cielata-Portable-x64.zip"
Compress-Archive -LiteralPath "$out/cielata.exe","$out/libmpv-2.dll","$out/CREDITS.txt" -DestinationPath $zip -Force
$setup = "$out/Cielata-Setup-x64.exe"
$csc = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
& $csc /nologo /target:winexe /platform:x64 /optimize+ /win32icon:assets/cielata.ico /reference:System.IO.Compression.dll /reference:System.IO.Compression.FileSystem.dll /reference:Microsoft.CSharp.dll /reference:System.Windows.Forms.dll "/resource:$zip,payload" "/out:$setup" Setup.cs
if ($LASTEXITCODE) {throw 'Installer build failed'}
Protect-CielataBinary $setup
$proc = Start-Process -FilePath $setup -ArgumentList '--self-test' -PassThru -Wait -WindowStyle Hidden
if ($proc.ExitCode) {throw 'Installer self-test failed'}
Get-FileHash -Algorithm SHA256 -LiteralPath $zip,$setup | ForEach-Object { "$($_.Hash)  $(Split-Path $_.Path -Leaf)" } | Set-Content "$out/SHA256SUMS.txt" -Encoding ascii
Get-Content "$out/SHA256SUMS.txt"