#Requires -Version 7.0
[CmdletBinding()]
param(
    [ValidateRange(1024, 65535)]
    [int]$Port = 49403
)

$ErrorActionPreference = 'Stop'
$bin = Join-Path $env:LOCALAPPDATA 'SpacetimeDB/bin/2.19.0'
$cli = Join-Path $bin 'spacetimedb-cli.exe'
$standalone = Join-Path $bin 'spacetimedb-standalone.exe'
if (!(Test-Path -LiteralPath $cli) -or !(Test-Path -LiteralPath $standalone)) {
    throw 'Install SpaceTimeDB 2.19.0 before running this experiment.'
}
if (Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue) {
    throw "Port $Port is already in use. The test will not reuse an existing server."
}

$database = 'crabtime-native-handoff-test'
$uri = "http://127.0.0.1:$Port"
$temp = [IO.Directory]::CreateTempSubdirectory('crabtime-native-lab-').FullName
$server = $null
$testEnv = @(
    'CRABTIME_SPACETIME_URI', 'CRABTIME_DATABASE', 'CRABTIME_LAB_ADMIN', 'CRABTIME_LAB_OPERATORS',
    'CRABTIME_ADMIN_TOKEN', 'CRABTIME_LAB_OPERATOR_TOKEN', 'CRABTIME_NATIVE_CLI',
    'CRABTIME_NATIVE_CONFIG', 'CRABTIME_NATIVE_MODULES'
)
$saved = @{}
foreach ($name in $testEnv) { $saved[$name] = [Environment]::GetEnvironmentVariable($name) }
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    foreach ($phase in 'baseline', 'equipment-v1', 'equipment-v2', 'migrating') {
        $features = @(switch ($phase) {
            baseline { @('--no-default-features') }
            migrating { @('--features', 'equipment-migration') }
            default { @('--no-default-features', '--features', $phase) }
        })
        & cargo build --locked --release -p crabtime-server --target wasm32-unknown-unknown @features
        if ($LASTEXITCODE -ne 0) { throw "$phase module build failed." }
        Copy-Item 'target/wasm32-unknown-unknown/release/crabtime_server.wasm' (Join-Path $temp "$phase.wasm")
    }
    $server = Start-Process -FilePath $standalone -PassThru -NoNewWindow `
        -ArgumentList "start --listen-addr 127.0.0.1:${Port} --in-memory --data-dir `"$temp`" --jwt-pub-key-path `"$temp/jwt.pub`" --jwt-priv-key-path `"$temp/jwt.key`" --non-interactive" `
        -RedirectStandardOutput (Join-Path $temp 'server.log') `
        -RedirectStandardError (Join-Path $temp 'server.err')
    $deadline = [DateTime]::UtcNow.AddSeconds(15)
    while (!(Get-NetTCPConnection -LocalPort $Port -OwningProcess $server.Id -State Listen -ErrorAction SilentlyContinue)) {
        if ($server.HasExited -or [DateTime]::UtcNow -ge $deadline) {
            throw 'The disposable SpaceTimeDB server did not start.'
        }
        Start-Sleep -Milliseconds 150
    }
    $owner = Invoke-RestMethod -NoProxy -Method Post "$uri/v1/identity"
    $operator = Invoke-RestMethod -NoProxy -Method Post "$uri/v1/identity"
    $config = Join-Path $temp 'cli.toml'
    & $cli --config-path $config login --token $owner.token
    if ($LASTEXITCODE -ne 0) { throw 'Could not set the disposable CLI owner.' }
    $env:CRABTIME_LAB_ADMIN = $owner.identity
    $env:CRABTIME_LAB_OPERATORS = $operator.identity
    $env:CRABTIME_ADMIN_TOKEN = $owner.token
    $env:CRABTIME_LAB_OPERATOR_TOKEN = $operator.token
    $env:CRABTIME_SPACETIME_URI = $uri
    $env:CRABTIME_DATABASE = $database
    $env:CRABTIME_NATIVE_CLI = $cli
    $env:CRABTIME_NATIVE_CONFIG = $config
    $env:CRABTIME_NATIVE_MODULES = $temp
    & $cli --config-path $config publish $database --server $uri --bin-path (Join-Path $temp 'baseline.wasm') `
        --no-config --delete-data=never --yes=skip-login
    if ($LASTEXITCODE -ne 0) { throw 'Could not publish the disposable baseline.' }
    & cargo test --locked --release -p crabtime-stdb-client --test dynamic_lab `
        native_equipment_arrives_and_migrates_without_rebuilding_clients -- --ignored --exact
    if ($LASTEXITCODE -ne 0) { throw 'Native Lab integration test failed.' }
} finally {
    if ($server -and !$server.HasExited) {
        $server.Kill()
        $server.WaitForExit()
    }
    [IO.Directory]::Delete($temp, $true)
    foreach ($name in $testEnv) { [Environment]::SetEnvironmentVariable($name, $saved[$name]) }
    Pop-Location
}
