#Requires -Version 7.0
[CmdletBinding()]
param(
    [ValidateRange(1024, 65535)]
    [int]$Port = 3000,
    [switch]$RestartCheck
)

$ErrorActionPreference = 'Stop'
$serverPath = Join-Path $env:LOCALAPPDATA 'SpacetimeDB/bin/2.19.0/spacetimedb-standalone.exe'
if (!(Test-Path -LiteralPath $serverPath -PathType Leaf)) {
    throw 'Install SpacetimeDB 2.19.0 before starting the test server.'
}
if (Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue) {
    throw "Port $Port is already in use. The test server will not reuse an existing server."
}

function Stop-TestServer($server) {
    # .NET calls also work in finally when the PowerShell pipeline is interrupted.
    if ($server -and !$server.HasExited) {
        try { $server.Kill() } catch [InvalidOperationException] {
            if (!$server.HasExited) { throw }
        }
        $server.WaitForExit()
    }
}

# Never open or remove a caller-supplied data directory. Even in-memory
# servers need somewhere to put their keys, logs, and cached programs.
$target = Join-Path (Split-Path -Parent $PSScriptRoot) 'target'
$data = [IO.Directory]::CreateDirectory((Join-Path $target "test-db-$([guid]::NewGuid())")).FullName
$storage = if ($RestartCheck) { '' } else { ' --in-memory' }
$server = $null
try {
    do {
        $server = Start-Process -FilePath $serverPath -PassThru -NoNewWindow `
            -ArgumentList "start --listen-addr 127.0.0.1:${Port}$storage --data-dir `"$data`" --jwt-pub-key-path `"$data\jwt.pub`" --jwt-priv-key-path `"$data\jwt.key`" --non-interactive" `
            -RedirectStandardOutput (Join-Path $data 'server.log') `
            -RedirectStandardError (Join-Path $data 'server.err')

        $deadline = [DateTime]::UtcNow.AddSeconds(15)
        while (!(Get-NetTCPConnection -LocalPort $Port -OwningProcess $server.Id -State Listen -ErrorAction SilentlyContinue)) {
            if ($server.HasExited) {
                $reason = Get-Content -LiteralPath (Join-Path $data 'server.err') -Raw
                throw "The test server exited before listening (exit $($server.ExitCode)). $reason"
            }
            if ([DateTime]::UtcNow -ge $deadline) {
                throw "The test server did not start listening on port $Port."
            }
            Start-Sleep -Milliseconds 150
        }

        Write-Host "Test server ready at http://127.0.0.1:$Port."
        if (!$RestartCheck) {
            $null = Read-Host 'Press Enter when finished to discard this test database'
            break
        }
        do {
            $choice = (Read-Host 'Type R to restart the test server, or press Enter to discard the test database').Trim()
        } while ($choice -notin '', 'R')
        if (!$choice) { break }

        Stop-TestServer $server
        Start-Sleep -Seconds 3
    } while ($true)
} finally {
    Stop-TestServer $server
    [IO.Directory]::Delete($data, $true)
}
