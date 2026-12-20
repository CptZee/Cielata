$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$archive = $null
try {
    $parent = Get-Process -Id $env:CIELATA_PARENT -ErrorAction SilentlyContinue
    if ($parent -and !$parent.WaitForExit(30000)) { throw 'Cielata is still open.' }
    $archive = [IO.Path]::GetTempFileName()
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -UseBasicParsing -Uri $env:CIELATA_DOWNLOAD -OutFile $archive -TimeoutSec 300
    $installer = [scriptblock]::Create($env:CIELATA_INSTALLER)
    & $installer -Archive $archive -Sha256 $env:CIELATA_HASH -Installation $env:CIELATA_FOLDER
    Start-Process -FilePath (Join-Path $env:CIELATA_FOLDER 'cielata.exe') -WorkingDirectory $env:CIELATA_FOLDER -WindowStyle Normal
} catch {
    Add-Type -AssemblyName System.Windows.Forms
    [void][Windows.Forms.MessageBox]::Show(('Update could not finish. Reopen Cielata to retry. ' + $_.Exception.Message), 'Cielata')
    exit 1
} finally {
    if ($archive) { Remove-Item -LiteralPath $archive -ErrorAction SilentlyContinue }
}
