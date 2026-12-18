#Requires -Version 7.0
[CmdletBinding()]
param([switch]$Create)

$ErrorActionPreference = 'Stop'
$subject = 'CN=CrabTime Development'
$friendly = 'CrabTime Development Release Signing'
$publishers = @(Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert | Where-Object {
    $_.Subject -eq $subject -and $_.FriendlyName -eq $friendly -and $_.HasPrivateKey
})
if ($publishers.Count -gt 1) {
    throw 'Multiple CrabTime Development signing keys found. Resolve the duplicate in your Personal certificate store; nothing was changed.'
}
$publisher = $publishers | Select-Object -First 1
if (!$publisher) {
    if (!$Create) {
        throw 'No CrabTime Development signer. Run .\scripts\crabtime-dev-publisher.ps1 -Create once to make your non-exportable signing key.'
    }
    $publisher = New-SelfSignedCertificate -Type CodeSigningCert -Subject $subject `
        -FriendlyName $friendly -CertStoreLocation 'Cert:\CurrentUser\My' `
        -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 `
        -KeyExportPolicy NonExportable -NotAfter (Get-Date).AddYears(2)
}
if ($publisher.NotBefore -gt (Get-Date) -or $publisher.NotAfter -le (Get-Date)) {
    throw 'The existing development certificate is not currently valid. Do not silently rotate a signer: existing installs require a deliberate new trust and installation step.'
}

if ($Create) {
    $target = Join-Path (Split-Path $PSScriptRoot -Parent) 'target'
    $null = New-Item -ItemType Directory -Path $target -Force
    $public = Join-Path $target 'CrabTimeDevPublisher.cer'
    [IO.File]::WriteAllBytes($public, $publisher.RawData)
    Write-Host "Public developer certificate: $public"
    Write-Host "SHA-256: $([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($publisher.RawData)))"
    Write-Host 'The private key stays in CurrentUser\My. Windows trust was not changed.'
}
$publisher
