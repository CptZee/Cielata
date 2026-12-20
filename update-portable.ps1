param(
    [Parameter(Mandatory)][string]$Archive,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$Sha256,
    [Parameter(Mandatory)][string]$Installation
)
$ErrorActionPreference = 'Stop'
$root = (Get-Item -LiteralPath $Installation).FullName
$exe = Join-Path $root 'cielata.exe'
if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Choose an existing Cielata folder.' }
if (Get-Process -Name cielata -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }) {
    throw 'Close Cielata in this folder before updating.'
}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$names = @('libmpv-2.dll','CREDITS.txt','cielata.exe')
$work = Join-Path $root ("update-" + [guid]::NewGuid())
$backup = Join-Path $work 'previous'
$null = New-Item -ItemType Directory -Path $backup -Force
$bundle = Join-Path $work 'release.zip'
Copy-Item -LiteralPath $Archive -Destination $bundle
if ((Get-FileHash -LiteralPath $bundle -Algorithm SHA256).Hash -ne $Sha256) {
    throw 'Checksum mismatch. Installation unchanged.'
}
$zip = [IO.Compression.ZipFile]::OpenRead($bundle)
try {
    foreach ($name in $names) {
        $entry = $zip.GetEntry($name)
        if (!$entry -or $entry.Length -lt 1 -or $entry.Length -gt 512MB) { throw "Invalid archive entry $name" }
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $work $name))
    }
} finally { $zip.Dispose() }
Remove-Item -LiteralPath $bundle
$installed = @()
try {
    foreach ($name in $names) {
        $dest = Join-Path $root $name
        $new = Join-Path $work $name
        if (Test-Path -LiteralPath $dest) {
            [IO.File]::Replace($new, $dest, (Join-Path $backup $name))
        } else {
            [IO.File]::Move($new, $dest)
        }
        $installed += $name
    }
} catch {
    foreach ($name in $installed) {
        $old = Join-Path $backup $name
        $dest = Join-Path $root $name
        if (Test-Path -LiteralPath $old) {
            [IO.File]::Replace($old, $dest, (Join-Path $work $name))
        } else {
            [IO.File]::Move($dest, (Join-Path $work $name))
        }
    }
    throw
}
Write-Output "Updated Cielata. Previous files saved in $backup"
