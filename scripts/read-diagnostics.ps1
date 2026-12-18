#Requires -Version 7.0
[CmdletBinding()]
param(
    [switch]$Latest,
    [string[]]$Directory
)

$ErrorActionPreference = 'Stop'
if (!$Directory) {
    $Directory = @(Join-Path $env:LOCALAPPDATA 'CrabTime\Diagnostics')
    $Directory += @(Get-AppxPackage -Name 'CrabTime.Journal*' -ErrorAction SilentlyContinue |
        ForEach-Object { Join-Path $env:LOCALAPPDATA "Packages\$($_.PackageFamilyName)\LocalState\Diagnostics" })
}

# Only these known checkpoints are copied into the shareable report. Neither
# arbitrary JSON from disk nor whole Windows Event Log messages are forwarded.
$known = @(
    'started', 'opening_journal', 'journal_connected', 'journal_connection_failed',
    'downloading_update', 'update_bytes_verified', 'update_ready', 'update_staging_failed',
    'windows_trust_rejected', 'opening_installer', 'installer_open_failed',
    'installer_opened', 'panic', 'closed'
)
$paths = @(foreach ($folder in $Directory | Select-Object -Unique) {
    Get-ChildItem -LiteralPath $folder -File -Filter 'run-*.jsonl' -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -match '^run-\d{13}-\d+\.jsonl$' -and $_.Length -le 16384 }
})
$paths = $paths | Sort-Object Name -Descending
$faults = @(Get-WinEvent -LogName 'Application' -FilterXPath @"
*[System[Provider[@Name='Application Error'] and EventID=1000 and TimeCreated[timediff(@SystemTime) <= 604800000]]]
 [EventData[Data[@Name='AppName']='crabtime-desktop.exe' or Data[@Name='AppName']='CrabTimeSetup.exe']]
"@ -ErrorAction SilentlyContinue | ForEach-Object {
    $fields = @{}
    ([xml]$_.ToXml()).Event.EventData.Data | ForEach-Object { $fields[$_.Name] = $_.'#text' }
    try {
        [pscustomobject]@{
            pid = [Convert]::ToUInt32(($fields.ProcessId -replace '^0x',''), 16)
            started = [DateTime]::FromFileTimeUtc([Convert]::ToInt64(($fields.ProcessCreationTime -replace '^0x',''), 16))
            module = if ($fields.ModuleName -match '^[a-zA-Z0-9_.-]{1,80}$') { $fields.ModuleName }
            offset = if ($fields.FaultingOffset -match '^(0x)?[0-9a-fA-F]{1,16}$') { $fields.FaultingOffset }
            exception = if ($fields.ExceptionCode -match '^(0x)?[0-9a-fA-F]{1,8}$') { $fields.ExceptionCode }
        }
    } catch { }
})

$report = foreach ($path in $paths) {
    $records = @(Get-Content -LiteralPath $path.FullName -ErrorAction SilentlyContinue | ForEach-Object {
        try { ConvertFrom-Json -InputObject $_ -ErrorAction Stop } catch { } # A crash can interrupt the last line.
    } | Where-Object { $_.event -in $known -and $_.at_ms -is [long] })
    if (!$records.Count) { continue }
    $start = $records[0]
    if ($start.event -ne 'started' -or $start.schema -ne 1 -or $start.pid -notmatch '^\d{1,10}$' -or
        $start.mode -notin 'journal','reader','setup') { continue }
    try {
        $started = [DateTimeOffset]::FromUnixTimeMilliseconds($start.at_ms).UtcDateTime
        $pidNumber = [int]$start.pid
        if ($pidNumber -le 0) { continue }
    } catch { continue }
    $fault = $faults | Where-Object {
        $_.pid -eq $pidNumber -and [Math]::Abs(($_.started - $started).TotalSeconds) -lt 8
    } | Select-Object -First 1
    $closed = $records.event -contains 'closed'
    $panicSeen = $records.event -contains 'panic'
    $active = $false
    if (!$fault -and !$closed -and !$panicSeen) {
        $process = Get-Process -Id $pidNumber -ErrorAction SilentlyContinue
        if ($process) {
            try { $active = [Math]::Abs(($process.StartTime.ToUniversalTime() - $started).TotalSeconds) -lt 8 } catch { }
        }
    }
    $outcome = if ($fault) {'windows_fault'} elseif ($panicSeen) {'rust_panic_reported'} `
        elseif ($closed) {'closed'} elseif ($active) {'running'} else {'ended_without_close_marker'}
    if (!$Latest -and $outcome -in 'running','closed') { continue }
    [ordered]@{
        report_schema = 1
        release = if ($start.revision -match '^\d{1,10}$') { $start.revision }
        mode = $start.mode
        started_utc = $started.ToString('o')
        outcome = $outcome
        windows_fault = if ($fault) {
            @{ module = $fault.module; exception = $fault.exception; offset = $fault.offset }
        }
        checkpoints = @($records | Select-Object -Skip 1 | ForEach-Object {
            $checkpoint = [ordered]@{ event = $_.event; since_start_ms = $_.at_ms - $start.at_ms }
            if ($_.revision -match '^\d{1,10}$') { $checkpoint.revision = $_.revision }
            if ($_.code -match '^\d{1,10}$') { $checkpoint.code = '0x{0:X8}' -f [uint64]$_.code }
            if ($_.event -eq 'panic' -and $_.file -match '^[A-Za-z0-9_.-]{1,80}\.rs$') {
                $checkpoint.file = $_.file
                if ($_.line -match '^\d{1,10}$') { $checkpoint.line = $_.line }
            }
            $checkpoint
        })
    }
    break
}

if (!$report) {
    @{ report_schema = 1; outcome = 'no_matching_report' } | ConvertTo-Json
} else {
    $report | ConvertTo-Json -Depth 5
}
