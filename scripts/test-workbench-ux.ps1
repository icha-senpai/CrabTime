#Requires -Version 7.0
# Compile a reader with no production endpoint or user profile. UI Automation
# invokes only controls belonging to that process. No mouse or global keys.
param([Parameter(Mandatory)][string]$OutputFile,[switch]$ColdStart)
$ErrorActionPreference='Stop'
if (Test-Path -LiteralPath $OutputFile) { throw 'Choose a new report file' }
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$root=Split-Path -Parent $PSScriptRoot
$dir=[IO.Directory]::CreateTempSubdirectory('crabtime-ux-').FullName
$saved=@{}
foreach($name in 'CRABTIME_DATABASE','CRABTIME_SPACETIME_URI','LOCALAPPDATA'){
    $saved[$name]=[Environment]::GetEnvironmentVariable($name)
}
$actions=[Collections.Generic.List[object]]::new()
function Find-Control([string]$Name,[string]$Kind='Button'){
    $deadline=[DateTime]::UtcNow.AddSeconds(8)
    do {
        $nodes=$window.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)
        foreach($node in $nodes){
            if($node.Current.Name -eq $Name -and $node.Current.ControlType.ProgrammaticName -eq "ControlType.$Kind"){
                return $node
            }
        }
        Start-Sleep -Milliseconds 80
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Missing $Kind $Name"
}
function Invoke-Control([string]$Name){
    $control=Find-Control $Name
    $control.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    $actions.Add($Name)
    Start-Sleep -Milliseconds 220
}
Push-Location $root
$proc=$null
try{
    $env:CRABTIME_DATABASE='crabtime-ux-test'
    $env:CRABTIME_SPACETIME_URI='http://127.0.0.1:49528'
    if(Get-NetTCPConnection -LocalPort 49528 -State Listen -ErrorAction SilentlyContinue){throw 'UX port occupied'}
    cargo build --locked --offline --release -p crabtime-desktop --target x86_64-pc-windows-msvc --quiet
    if($LASTEXITCODE){throw 'Desktop build failed'}
    $env:LOCALAPPDATA=$dir
    $proc=Start-Process target/x86_64-pc-windows-msvc/release/crabtime-desktop.exe -ArgumentList '--reader','--session-only' -PassThru
    $null=$proc.WaitForInputIdle(12000)
    Start-Sleep -Milliseconds 1200
    $proc.Refresh()
    if(!$proc.MainWindowHandle){throw 'No test window'}
    $window=[Windows.Automation.AutomationElement]::FromHandle($proc.MainWindowHandle)
    # Explicitly exercise window restoration: the foreground state seen by
    # AccessKit on first automation attachment can differ from GPUI's state.
    if(!$ColdStart){
        $pattern=$window.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern)
        $pattern.SetWindowVisualState([Windows.Automation.WindowVisualState]::Minimized)
        Start-Sleep -Milliseconds 300
        $pattern.SetWindowVisualState([Windows.Automation.WindowVisualState]::Normal)
        Start-Sleep -Milliseconds 500
    }
    foreach($name in 'Lab','Workbench','Settings','Paper','Contrast','Graphite','Workspace','Save arrangement','Restore saved','Home','Inventory'){
        Invoke-Control $name
    }
    if($window.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition) | Where-Object {$_.Current.Name -eq 'Confirm'}){
        Invoke-Control 'Confirm'
    }
    foreach($name in 'Data','Stock','Open Issue unit','Branch graph','Trace sample','Design','Run application','+ New record'){
        Invoke-Control $name
    }
    $field=Find-Control 'Name' 'Edit'
    $stock=Find-Control 'Stock' 'Edit'
    $deadline=[DateTime]::UtcNow.AddSeconds(3)
    while(!$field.Current.HasKeyboardFocus -and [DateTime]::UtcNow -lt $deadline){Start-Sleep -Milliseconds 100}
    $value=$stock.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value
    if(!$field.Current.HasKeyboardFocus -or $value -ne '0'){
        $active=[Windows.Automation.AutomationElement]::FocusedElement
        $where=if($active.Current.ProcessId -eq $proc.Id){$active.Current.Name}else{'other process'}
        throw "Expected Name focus and Stock 0. Name focused: $($field.Current.HasKeyboardFocus); Stock: $value; focus: $where"
    }
    foreach($name in 'Discard form','Exit application','Verify','Experience'){Invoke-Control $name}
    [pscustomobject]@{host='Windows x64 UI Automation';coldStart=[bool]$ColdStart;actions=$actions;firstField='Name';stock='0'} |
        ConvertTo-Json -Depth 4 | Out-File -LiteralPath $OutputFile -NoClobber
}finally{
    if($proc -and !$proc.HasExited){
        $null=$proc.CloseMainWindow()
        if(!$proc.WaitForExit(3000)){$proc.Kill();$proc.WaitForExit()}
    }
    foreach($name in $saved.Keys){[Environment]::SetEnvironmentVariable($name,$saved[$name])}
    Pop-Location
    [IO.Directory]::Delete($dir,$true)
}
