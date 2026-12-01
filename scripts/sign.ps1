<#
.SYNOPSIS
  Signs and timestamps tunekit.exe with Authenticode, then verifies the signature.

.DESCRIPTION
  Two ways to sign, depending on where the certificate lives:

  * A certificate in your Windows certificate store (an OV certificate on a USB
    token, or a cloud one such as Certum SimplySign that appears in the store
    while its desktop app is connected). Pass its thumbprint:
      pwsh scripts/sign.ps1 -Thumbprint 0123ABCD...

  * Azure Artifact Signing (formerly Trusted Signing). Pass the dlib from the
    Microsoft.ArtifactSigning.Client package and your metadata.json, and sign
    in first with `az login`:
      pwsh scripts/sign.ps1 -Dlib C:\tools\Azure.CodeSigning.Dlib.dll -Metadata .\metadata.json

  The signature uses SHA-256 and an RFC 3161 timestamp, so it stays valid after
  the certificate expires.

.PARAMETER Path
  The file to sign. Defaults to target\release\tunekit.exe.
#>
[CmdletBinding(DefaultParameterSetName = 'Store')]
param(
    [string]$Path = 'target\release\tunekit.exe',
    [Parameter(Mandatory, ParameterSetName = 'Store')][string]$Thumbprint,
    [Parameter(Mandatory, ParameterSetName = 'Azure')][string]$Dlib,
    [Parameter(Mandatory, ParameterSetName = 'Azure')][string]$Metadata,
    [string]$TimestampUrl
)
$ErrorActionPreference = 'Stop'

if (-not (Test-Path $Path)) { throw "Not found: $Path. Build first with: cargo build --release" }

function Find-SignTool {
    $cmd = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $found = Get-ChildItem $kits -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
        Where-Object { $_.Directory.Name -eq 'x64' } |
        Sort-Object { [version]$_.Directory.Parent.Name } -Descending -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if (-not $found) { throw 'signtool.exe not found. Install the Windows SDK (Signing Tools for Desktop Apps).' }
    $found.FullName
}

$signtool = Find-SignTool
$signArgs = @('sign', '/v', '/fd', 'SHA256', '/td', 'SHA256', '/d', 'TuneKit', '/du', 'https://github.com/Softhe/tunekit')

if ($PSCmdlet.ParameterSetName -eq 'Store') {
    $clean = ($Thumbprint -replace '[^0-9A-Fa-f]', '').ToUpper()
    $cert = Get-ChildItem Cert:\CurrentUser\My, Cert:\LocalMachine\My | Where-Object Thumbprint -eq $clean | Select-Object -First 1
    if (-not $cert) { throw "No certificate with thumbprint $clean in CurrentUser\My or LocalMachine\My." }
    if ($cert.Subject -eq $cert.Issuer) {
        Write-Warning 'This certificate is self-signed. Windows and SmartScreen will not trust it on other computers.'
    }
    if (-not $TimestampUrl) { $TimestampUrl = 'http://time.certum.pl' }
    $signArgs += @('/sha1', $clean, '/tr', $TimestampUrl)
} else {
    if (-not $TimestampUrl) { $TimestampUrl = 'http://timestamp.acs.microsoft.com' }
    $signArgs += @('/tr', $TimestampUrl, '/dlib', $Dlib, '/dmdf', $Metadata)
}

& $signtool @signArgs $Path
if ($LASTEXITCODE -ne 0) { throw "signtool sign failed ($LASTEXITCODE)" }
& $signtool verify /pa /v $Path
if ($LASTEXITCODE -ne 0) { throw "signtool verify failed ($LASTEXITCODE)" }

$hash = (Get-FileHash $Path -Algorithm SHA256).Hash
"Signed $Path`nSHA-256 $hash"
