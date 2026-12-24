#Requires -Version 7.0
[CmdletBinding()]
param([string]$Notes = 'Local CrabTime development release.',
      [string]$VisualBaseline,
      [string]$WasmOpt,
      [string]$Chrome = 'target/tools/chrome-win64/chrome.exe')

$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$publisher = & (Join-Path $PSScriptRoot 'crabtime-dev-publisher.ps1')
$site = 'http://127.0.0.1:8080/'
$feed = Join-Path $repo 'apps/web/dist/release.json'
$revision = 1
if (Test-Path -LiteralPath $feed) {
    $current = (Get-Content -Raw -LiteralPath $feed | ConvertFrom-Json).manifest | ConvertFrom-Json
    if ($current.site -ne $site -or $current.revision -ge [uint32]::MaxValue) {
        throw 'The local web root is already assigned to a different channel, or its revision range is exhausted.'
    }
    $revision = [uint32]($current.revision + 1)
}

$target = Join-Path $repo 'target'
$null = New-Item -ItemType Directory -Path $target -Force
$notesFile = Join-Path $target ('dev-release-notes-' + [Guid]::NewGuid().ToString('N') + '.txt')
try {
    [IO.File]::WriteAllText($notesFile, $Notes)
    & (Join-Path $PSScriptRoot 'stage-release.ps1') -Revision $revision -Site $site `
        -CertificateThumbprint $publisher.Thumbprint -NotesFile $notesFile `
        -Database 'crabtime-journal' -JournalEndpoint 'http://127.0.0.1:3100' `
        -Development -LocalWebRoot -VisualBaseline $VisualBaseline -Chrome $Chrome -WasmOpt $WasmOpt
} finally {
    if (Test-Path -LiteralPath $notesFile) { Remove-Item -LiteralPath $notesFile }
}
