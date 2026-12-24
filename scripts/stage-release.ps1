#Requires -Version 7.0
[CmdletBinding(DefaultParameterSetName='Signed')]
param(
    [Parameter(Mandatory)][ValidateRange(1, 4294967295)][uint32]$Revision,
    [Parameter(Mandatory)][uri]$Site,
    [Parameter(Mandatory)][string]$NotesFile,
    [Parameter(Mandatory, ParameterSetName='Signed')]
    [ValidatePattern('^[a-fA-F0-9]{40}$')][string]$CertificateThumbprint,
    [Parameter(Mandatory, ParameterSetName='WebOnly')][switch]$WebOnly,
    [uri]$JournalEndpoint = 'http://127.0.0.1:3100',
    [ValidatePattern('^[a-z0-9][a-z0-9-]*$')][string]$Database = 'crabtime-journal',
    [string]$Channel = 'release-channel',
    [switch]$Development,
    [switch]$LocalWebRoot,
    [string]$VisualBaseline,
    [string]$Chrome = 'target/tools/chrome-win64/chrome.exe',
    [string]$WasmBindgen,
    [string]$WasmOpt,
    [string]$SdkBin
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$target = Join-Path $repo 'target'
if ($Channel -notmatch '^[a-zA-Z0-9][a-zA-Z0-9-]*$') { throw 'Channel must be a directory name under target/.' }
if (!$Site.IsAbsoluteUri -or ($Site.Scheme -ne 'https' -and !($Site.Scheme -eq 'http' -and $Site.IsLoopback)) `
    -or $Site.UserInfo -or $Site.Query -or $Site.Fragment) {
    throw 'Give the HTTPS address of the release site, or a loopback HTTP address for development.'
}
if ($LocalWebRoot -and (!$Development -or $Site.AbsoluteUri -ne 'http://127.0.0.1:8080/')) {
    throw 'The existing web root can only be activated by the local development channel on port 8080.'
}
$notes = (Get-Content -Raw -LiteralPath $NotesFile).Trim()
if (!$notes -or [Text.Encoding]::UTF8.GetByteCount($notes) -gt 2000) {
    throw 'Release notes must contain between 1 and 2000 UTF-8 bytes.'
}
if (!$WasmBindgen) {
    $tool = Get-Command wasm-bindgen -ErrorAction SilentlyContinue
    $WasmBindgen = if ($tool) { $tool.Source } else { Join-Path $target 'after-dark-tools/bin/wasm-bindgen.exe' }
}
$WasmBindgen = (Resolve-Path -LiteralPath $WasmBindgen).Path
if ((& $WasmBindgen --version) -ne 'wasm-bindgen 0.2.130') { throw 'Use the pinned wasm-bindgen CLI 0.2.130.' }
$cargo = if ($env:CARGO_HOME -and (Test-Path "$env:CARGO_HOME/bin/cargo.exe")) {
    "$env:CARGO_HOME/bin/cargo.exe"
} else { (Get-Command cargo).Source }

function Invoke-BuildTool($Tool, $Arguments) {
    & $Tool @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$([IO.Path]::GetFileName($Tool)) failed (exit $LASTEXITCODE)." }
}

function New-PackageLogo([int]$Size, [string]$Path) {
    $bitmap = [Drawing.Bitmap]::new($Size, $Size)
    $paint = [Drawing.Graphics]::FromImage($bitmap)
    $night = [Drawing.Color]::FromArgb(0x10, 0x09, 0x17)
    $purple = [Drawing.Color]::FromArgb(0x51, 0x31, 0x53)
    $pink = [Drawing.Color]::FromArgb(0xff, 0x78, 0xb0)
    $mint = [Drawing.Color]::FromArgb(0xa5, 0xf4, 0xd9)
    $brush = [Drawing.Drawing2D.LinearGradientBrush]::new([Drawing.Rectangle]::new(0, 0, $Size, $Size), $purple, $night, [single]135)
    $ink = [Drawing.SolidBrush]::new($pink)
    $eyes = [Drawing.SolidBrush]::new($mint)
    $unit = $Size / 16
    try {
        $paint.FillRectangle($brush, 0, 0, $Size, $Size)
        foreach ($r in @(
            @(4,7,8,4), @(5,6,6,1), @(2,5,2,3), @(12,5,2,3),
            @(3,8,2,1), @(11,8,2,1), @(3,10,2,2), @(11,10,2,2),
            @(5,11,1,2), @(10,11,1,2)
        )) {
            $paint.FillRectangle($ink, [single]($r[0]*$unit), [single]($r[1]*$unit), [single]($r[2]*$unit), [single]($r[3]*$unit))
        }
        $paint.FillRectangle($eyes, [single](6*$unit), [single](7*$unit), [single]$unit, [single]$unit)
        $paint.FillRectangle($eyes, [single](9*$unit), [single](7*$unit), [single]$unit, [single]$unit)
        $bitmap.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
    } finally {
        $eyes.Dispose(); $ink.Dispose(); $brush.Dispose(); $paint.Dispose(); $bitmap.Dispose()
    }
}

$certificate = $null
$pin = $null
if (!$WebOnly) {
    $certificate = Get-Item -LiteralPath "Cert:\CurrentUser\My\$CertificateThumbprint"
    if (!$certificate.HasPrivateKey -or $certificate.NotAfter -le (Get-Date)) {
        throw 'The signing certificate must have an accessible private key and must not be expired.'
    }
    $pin = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($certificate.RawData)).ToLowerInvariant()
    if (!$SdkBin) {
        $bins = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits/10/bin'
        $SdkBin = Get-ChildItem $bins -Directory |
            Where-Object { (Test-Path (Join-Path $_.FullName 'x64/makeappx.exe')) -and (Test-Path (Join-Path $_.FullName 'x64/signtool.exe')) } |
            Sort-Object { [version]$_.Name } -Descending |
            Select-Object -First 1 |
            ForEach-Object { Join-Path $_.FullName 'x64' }
    }
    if (!$SdkBin -or !(Test-Path (Join-Path $SdkBin 'signtool.exe')) -or !(Test-Path (Join-Path $SdkBin 'makeappx.exe'))) {
        throw 'Install the Windows SDK packaging tools or supply -SdkBin.'
    }
}

$channelRoot = if ($LocalWebRoot) { Join-Path $repo 'apps/web/dist' } else { Join-Path $target $Channel }
$versionDir = Join-Path $channelRoot "releases/$Revision"
$work = Join-Path $target ('release-stage-' + [Guid]::NewGuid().ToString('N'))
$envKeys = 'CARGO_TARGET_DIR','CRABTIME_RELEASE_REVISION','CRABTIME_RELEASE_ORIGIN',
    'CRABTIME_RELEASE_SIGNER_SHA256','CRABTIME_RELEASE_TRACK','CRABTIME_DATABASE','CRABTIME_SPACETIME_URI'
$previous = @{}
foreach ($key in $envKeys) { $previous[$key] = [Environment]::GetEnvironmentVariable($key, 'Process') }
$null = New-Item -ItemType Directory -Path $channelRoot,(Join-Path $channelRoot 'releases') -Force
$lockName = if ($LocalWebRoot) { 'local-web-release' } else { $Channel }
$lock = [IO.File]::Open((Join-Path $target "$lockName.lock"), 'OpenOrCreate', 'ReadWrite', 'None')
Push-Location $repo
try {
    if (Test-Path -LiteralPath $versionDir) { throw 'Revision directories are immutable. Choose a higher revision.' }
    $head = Join-Path $channelRoot 'release.json'
    if (Test-Path -LiteralPath $head) {
        $prior = Get-Content -LiteralPath $head -Raw | ConvertFrom-Json
        $current = $prior.manifest | ConvertFrom-Json
        if ($current.revision -ge $Revision) { throw 'Release revisions must increase.' }
        if ($current.site -ne $Site.AbsoluteUri) { throw 'Do not change the origin of an existing release channel.' }
        if ($WebOnly -and $current.windows_x64) {
            throw 'Do not replace a signed desktop release with a web-only release on the same channel.'
        }
        if ($certificate -and $current.windows_x64) {
            Add-Type -AssemblyName System.Security.Cryptography.Pkcs
            $content = [Security.Cryptography.Pkcs.ContentInfo]::new([Text.Encoding]::UTF8.GetBytes($prior.manifest))
            $priorSignature = [Security.Cryptography.Pkcs.SignedCms]::new($content, $true)
            $priorSignature.Decode([Convert]::FromBase64String($prior.signature))
            $priorSignature.CheckSignature($true)
            if ($priorSignature.SignerInfos.Count -ne 1 -or $priorSignature.SignerInfos[0].Certificate.Thumbprint -ne $certificate.Thumbprint) {
                throw 'Existing Windows clients are pinned to another certificate. Use its signing key or start a new channel.'
            }
        }
    }
    $web = Join-Path $work 'version/web'
    $null = New-Item -ItemType Directory -Path $web -Force
    # Run the host suites before signing or changing the release build environment.
    Invoke-BuildTool $cargo @('test', '--locked', '--release', '--workspace', '--quiet')
    $env:CARGO_TARGET_DIR = Join-Path $target 'release-build'
    $env:CRABTIME_RELEASE_REVISION = [string]$Revision
    $env:CRABTIME_RELEASE_ORIGIN = $Site.AbsoluteUri
    $env:CRABTIME_RELEASE_SIGNER_SHA256 = $pin
    $env:CRABTIME_RELEASE_TRACK = if ($Development) { 'dev' } else { 'release' }
    $env:CRABTIME_DATABASE = $Database
    $env:CRABTIME_SPACETIME_URI = $JournalEndpoint.AbsoluteUri.TrimEnd('/')
    Invoke-BuildTool $cargo @('build', '--locked', '-p', 'crabtime-web', '--release', '--target', 'wasm32-unknown-unknown')
    Invoke-BuildTool $WasmBindgen @('--target', 'web', '--no-typescript', '--out-dir', $web, '--out-name', 'crabtime',
        (Join-Path $env:CARGO_TARGET_DIR 'wasm32-unknown-unknown/release/crabtime_web.wasm'))
    if ($WasmOpt) {
        & (Join-Path $PSScriptRoot 'optimize-web.ps1') -Web $web -WasmOpt $WasmOpt
    }
    Copy-Item -LiteralPath 'assets/fonts/license.txt' -Destination $web

    $windows = $null
    if (!$WebOnly) {
        Invoke-BuildTool $cargo @('build', '--locked', '-p', 'crabtime-desktop', '--release', '--target', 'x86_64-pc-windows-msvc')
        $packageRoot = Join-Path $work 'msix-input'
        $logos = Join-Path $packageRoot 'Assets'
        $null = New-Item -ItemType Directory -Path $logos -Force
        Add-Type -AssemblyName System.Drawing
        New-PackageLogo 44 (Join-Path $logos 'Tile44.png')
        New-PackageLogo 150 (Join-Path $logos 'Tile150.png')
        New-PackageLogo 50 (Join-Path $logos 'StoreLogo.png')
        $exe = Join-Path $env:CARGO_TARGET_DIR 'x86_64-pc-windows-msvc/release/crabtime-desktop.exe'
        Copy-Item -LiteralPath $exe -Destination (Join-Path $packageRoot 'crabtime-desktop.exe')
        $setup = Join-Path $work 'version/CrabTimeSetup.exe'
        Copy-Item -LiteralPath $exe -Destination $setup
        $version = "1.$($Revision -shr 16).$($Revision -band 65535).0"
        $manifest = Get-Content 'packaging/windows/AppxManifest.xml' -Raw
        $manifest = $manifest.Replace('@@PUBLISHER@@', [Security.SecurityElement]::Escape($certificate.Subject))
        $manifest = $manifest.Replace('@@VERSION@@', $version)
        $manifest = $manifest.Replace('@@PACKAGE@@', $(if ($Development) { 'CrabTime.Journal.Dev' } else { 'CrabTime.Journal' }))
        $manifest = $manifest.Replace('@@DISPLAY_NAME@@', $(if ($Development) { 'CrabTime Dev' } else { 'CrabTime' }))
        [IO.File]::WriteAllText((Join-Path $packageRoot 'AppxManifest.xml'), $manifest)
        $msix = Join-Path $work 'version/CrabTime.msix'
        Invoke-BuildTool (Join-Path $SdkBin 'makeappx.exe') @('pack', '/d', $packageRoot, '/p', $msix)
        foreach ($file in @($msix, $setup)) {
            Invoke-BuildTool (Join-Path $SdkBin 'signtool.exe') @('sign', '/fd', 'SHA256', '/sha1', $CertificateThumbprint, $file)
        }
        [IO.File]::WriteAllBytes((Join-Path $work 'version/CrabTimePublisher.cer'), $certificate.RawData)
        $windows = @{
            bytes = (Get-Item -LiteralPath $msix).Length
            sha256 = (Get-FileHash -LiteralPath $msix -Algorithm SHA256).Hash.ToLowerInvariant()
        }
    }

    $payload = @{ schema = 1; revision = $Revision; site = $Site.AbsoluteUri; notes = $notes; windows_x64 = $windows } | ConvertTo-Json -Compress
    $seal = ''
    if ($certificate) {
        Add-Type -AssemblyName System.Security.Cryptography.Pkcs
        $content = [Security.Cryptography.Pkcs.ContentInfo]::new([Text.Encoding]::UTF8.GetBytes($payload))
        $cms = [Security.Cryptography.Pkcs.SignedCms]::new($content, $true)
        $signer = [Security.Cryptography.Pkcs.CmsSigner]::new($certificate)
        $signer.IncludeOption = [Security.Cryptography.X509Certificates.X509IncludeOption]::EndCertOnly
        $signer.DigestAlgorithm = [Security.Cryptography.Oid]::new('2.16.840.1.101.3.4.2.1')
        $cms.ComputeSignature($signer, $true)
        $cms.CheckSignature($true)
        $seal = [Convert]::ToBase64String($cms.Encode())
    }
    $envelope = @{ manifest = $payload; signature = $seal } | ConvertTo-Json -Compress -Depth 4
    if ([Text.Encoding]::UTF8.GetByteCount($envelope) -gt 32768) { throw 'Release envelope exceeds the client limit.' }
    $stagedIndex = Join-Path $work 'index.html'
    $stagedHead = Join-Path $work 'release.json'
    Copy-Item -LiteralPath 'apps/web/index.html' -Destination $stagedIndex
    [IO.File]::WriteAllText($stagedHead, $envelope)
    # Gate before moving either the immutable version or the active manifest.
    if ($VisualBaseline) {
        $evidence = Join-Path $target ('visual-release-' + [guid]::NewGuid().ToString('N'))
        $null = New-Item -ItemType Directory -Path $evidence
        $captures = Join-Path $evidence 'captures'
        "Visual verification evidence: $evidence"
        Invoke-BuildTool node @('scripts/capture-verification.mjs', $Chrome, $web, $captures, $stagedIndex)
        Invoke-BuildTool $cargo @('run','--release','--locked','--quiet','-p','crabtime-verify','--',
            'compare','scripts/visual-suite.json',$VisualBaseline,$captures,(Join-Path $evidence 'diff'))
        $inputs = (Get-Content -LiteralPath (Join-Path $captures 'inputs.json') -Raw | ConvertFrom-Json -AsHashtable).inputs
        foreach ($name in '/', '/crabtime.js', '/crabtime_bg.wasm') {
            $asset = if ($name -eq '/') { $stagedIndex } else { Join-Path $web $name.Substring(1) }
            if ((Get-FileHash -LiteralPath $asset -Algorithm SHA256).Hash -ne $inputs[$name]) {
                throw "The staged web asset $name no longer matches the visual evidence."
            }
        }
    }
    [IO.Directory]::Move((Join-Path $work 'version'), $versionDir)
    [IO.File]::Move($stagedIndex, (Join-Path $channelRoot 'index.html'), $true)
    [IO.File]::Move($stagedHead, $head, $true)
    if ($LocalWebRoot) {
        "Activated local development release $Revision at $Site. Nothing was uploaded."
    } else {
        "Staged release $Revision in $channelRoot. Nothing was published."
    }
    if (!$WebOnly) {
        "First-time Windows installer: releases/$Revision/CrabTimeSetup.exe"
        "Public certificate SHA-256 (verify out of band before trusting): $pin"
    }
} finally {
    Pop-Location
    $lock.Dispose()
    foreach ($key in $envKeys) { [Environment]::SetEnvironmentVariable($key, $previous[$key], 'Process') }
    if (Test-Path -LiteralPath $work) { Remove-Item -LiteralPath $work -Recurse -Force }
}
