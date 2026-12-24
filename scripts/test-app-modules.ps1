#Requires -Version 7.0
[CmdletBinding()]
param([ValidateRange(1024, 65535)][int]$Port = 49513)

$ErrorActionPreference = 'Stop'
$bin = Join-Path $env:LOCALAPPDATA 'SpacetimeDB/bin/2.19.0'
$server = $null
$uri = "http://127.0.0.1:$Port"
if (Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue) {
    throw 'Choose an unused loopback port. Never reuse a running database.'
}
$temp = [IO.Directory]::CreateTempSubdirectory('crabtime-app-test-').FullName
$saved = @{}
foreach ($key in 'CRABTIME_DATABASE','CRABTIME_SPACETIME_URI','CRABTIME_LAB_ADMIN',
    'CRABTIME_LAB_OPERATORS','CRABTIME_ADMIN_TOKEN','CRABTIME_LAB_OPERATOR_TOKEN') {
    $saved[$key] = [Environment]::GetEnvironmentVariable($key)
}
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    & cargo build --locked --release -p crabtime-server --target wasm32-unknown-unknown
    if ($LASTEXITCODE) { throw 'Server build failed' }
    $server = Start-Process (Join-Path $bin 'spacetimedb-standalone.exe') -PassThru -NoNewWindow `
        -ArgumentList "start --listen-addr 127.0.0.1:${Port} --in-memory --data-dir `"$temp`" --jwt-pub-key-path `"$temp/jwt.pub`" --jwt-priv-key-path `"$temp/jwt.key`" --non-interactive" `
        -RedirectStandardOutput (Join-Path $temp 'server.log') -RedirectStandardError (Join-Path $temp 'server.err')
    $deadline = [DateTime]::UtcNow.AddSeconds(20)
    while (!(Get-NetTCPConnection -LocalPort $Port -OwningProcess $server.Id -State Listen -ErrorAction SilentlyContinue)) {
        if ($server.HasExited -or [DateTime]::UtcNow -ge $deadline) { throw 'Test database failed to start' }
        Start-Sleep -Milliseconds 150
    }
    $admin = Invoke-RestMethod -NoProxy -Method Post "$uri/v1/identity"
    $operator = Invoke-RestMethod -NoProxy -Method Post "$uri/v1/identity"
    $env:CRABTIME_LAB_ADMIN = $admin.identity
    $env:CRABTIME_LAB_OPERATORS = $operator.identity
    $env:CRABTIME_ADMIN_TOKEN = $admin.token
    $env:CRABTIME_LAB_OPERATOR_TOKEN = $operator.token
    $env:CRABTIME_SPACETIME_URI = $uri
    $tests = @{
        'crabtime-contention-test' = 'module_contention_and_snapshot_growth'
        'crabtime-modules-test' = 'modules_enforce_visibility_types_concurrency_and_rollback'
        'crabtime-workbench-test' = 'workbench_coordinates_roles_conflicts_and_rollback'
        'crabtime-shared-draft-test' = 'shared_draft_permissions_merge_review_and_publish'
        'crabtime-dynamic-lab-test' = 'dynamic_lab_revision_and_permissions'
    }
    foreach ($database in $tests.Keys) {
        $env:CRABTIME_DATABASE = $database
        & (Join-Path $bin 'spacetimedb-cli.exe') publish $database --server $uri --anonymous --no-config `
            --bin-path target/wasm32-unknown-unknown/release/crabtime_server.wasm --delete-data=never --yes=skip-login
        if ($LASTEXITCODE) { throw "Failed to install $database" }
        & cargo test --locked --release -p crabtime-stdb-client --test dynamic_lab $tests[$database] -- --ignored --exact --nocapture
        if ($LASTEXITCODE) { throw "Failed: $database" }
    }
} finally {
    if ($server -and !$server.HasExited) { $server.Kill(); $server.WaitForExit() }
    foreach ($key in $saved.Keys) { [Environment]::SetEnvironmentVariable($key, $saved[$key]) }
    Pop-Location
    [IO.Directory]::Delete($temp, $true)
}
