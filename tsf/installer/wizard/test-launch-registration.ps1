$ErrorActionPreference='Stop'
$workers=Join-Path (Split-Path $PSScriptRoot) 'trial'
$area=Join-Path ([IO.Path]::GetTempPath()) ('KongStroke-LaunchFixture-'+[guid]::NewGuid().ToString('N'))
function Check([bool]$condition,[string]$message){if(!$condition){throw $message}}
try {
    [void][IO.Directory]::CreateDirectory($area)
    # Only load the worker definitions. Never resolve or access the real Start Menu/Startup paths.
    $ast=[Management.Automation.Language.Parser]::ParseFile((Join-Path $workers 'TrialCommon.ps1'),[ref]$null,[ref]$null)
    foreach($def in $ast.EndBlock.Statements | Where-Object {$_ -is [Management.Automation.Language.FunctionDefinitionAst]}){. ([scriptblock]::Create($def.Extent.Text))}
    $TrialRoot=$area
    $TrialShortcut=Join-Path $area 'Settings.lnk'
    $TrialStartup=Join-Path $area 'Startup.lnk'
    $TrialSettingsCmd=Join-Path $area 'Settings.cmd'
    $TrialSettingsExe=Join-Path $area 'KongStrokeSettings.exe'
    # WScript COM is Windows-only. The adapter serializes fixtures onto the real filesystem;
    # ownership, staging, updates, removal, and rollback use the production worker.
    function Open-TrialLink([string]$Path) {
        $link=if([IO.File]::Exists($Path)){Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json}else{[pscustomobject]@{TargetPath='';Arguments='';WorkingDirectory='';IconLocation='';WindowStyle=1}}
        $link | Add-Member -NotePropertyName Path -NotePropertyValue $Path
        $link | Add-Member -MemberType ScriptMethod -Name Save -Value {
            if($script:denyStartup -and $this.Arguments -eq '--sync-shortcut'){throw 'Injected Startup write failure'}
            [IO.File]::WriteAllText($this.Path,($this | Select-Object TargetPath,Arguments,WorkingDirectory,IconLocation,WindowStyle | ConvertTo-Json -Compress))
        }
        $link
    }
    [IO.File]::WriteAllText($TrialSettingsExe,'fixture launcher bytes')
    $script:denyStartup=$true
    $failedClean=@(New-TrialLaunchTransaction)
    $failure=$null
    try{Set-TrialLaunchLinks $failedClean}catch{$failure=$_.Exception.Message;Undo-TrialLaunchLinks $failedClean;Complete-TrialLaunchLinks $failedClean -RollbackVerified}finally{$script:denyStartup=$false}
    Check ($failure -match 'Injected Startup write failure' -and !(Test-Path $TrialShortcut) -and !(Test-Path $TrialStartup)) 'Failed clean setup must leave neither link'
    $clean=New-TrialLaunchTransaction
    Set-TrialLaunchLinks $clean
    Complete-TrialLaunchLinks $clean -Commit
    Check ((Open-TrialLink $TrialShortcut).TargetPath -eq $TrialSettingsExe -and !(Open-TrialLink $TrialShortcut).Arguments) 'Clean Settings link must launch without arguments'
    Check ((Open-TrialLink $TrialStartup).TargetPath -eq $TrialSettingsExe -and (Open-TrialLink $TrialStartup).Arguments -ceq '--sync-shortcut') 'Login must run only the one-shot sync'
    Remove-OwnedShortcut
    Remove-OwnedStartup
    Check (!(Test-Path $TrialShortcut) -and !(Test-Path $TrialStartup)) 'Uninstall must remove both owned links'
    $legacy=Open-TrialLink $TrialShortcut
    $legacy.TargetPath=$TrialSettingsCmd;$legacy.WorkingDirectory=$TrialRoot;$legacy.WindowStyle=7;$legacy.Save()
    $original=[IO.File]::ReadAllText($TrialShortcut)
    $tx=New-TrialLaunchTransaction -Update
    $script:denyStartup=$true
    $failure=$null
    try{Set-TrialLaunchLinks $tx}catch{$failure=$_.Exception.Message;Undo-TrialLaunchLinks $tx;Complete-TrialLaunchLinks $tx -RollbackVerified}finally{$script:denyStartup=$false}
    Check ($failure -match 'Injected Startup write failure') 'Failure injection must hit the second link'
    Check ([IO.File]::ReadAllText($TrialShortcut) -ceq $original -and !(Test-Path $TrialStartup)) 'Failed update must restore the old link byte-for-byte and leave no Startup link'
    $tx=New-TrialLaunchTransaction -Update
    Set-TrialLaunchLinks $tx
    Complete-TrialLaunchLinks $tx -Commit
    Check (Test-OwnedShortcut) 'Migrated Settings link is not owned'
    Check ((Open-TrialLink $TrialShortcut).TargetPath -eq $TrialSettingsExe) 'Update did not migrate the legacy link'
    $beforeRetry=@(Get-FileHash -LiteralPath $TrialShortcut,$TrialStartup | ForEach-Object Hash)
    $retry=@(New-TrialLaunchTransaction -Update)
    Check ($retry.Count -eq 2 -and @($retry | Where-Object {!$_.Keep}).Count -eq 0) 'Retry must keep both current links available for rollback verification without rewriting either'
    Set-TrialLaunchLinks $retry
    Complete-TrialLaunchLinks $retry -Commit
    $afterRetry=@(Get-FileHash -LiteralPath $TrialShortcut,$TrialStartup | ForEach-Object Hash)
    Check (($beforeRetry -join ',') -ceq ($afterRetry -join ',')) 'Retry changed current link bytes'
    Check (@(Get-ChildItem -LiteralPath $area -Force | Where-Object {$_.Name.StartsWith('.')}).Count -eq 0) 'Temp links or backups were not cleaned'
    $foreign=Open-TrialLink $TrialStartup;$foreign.Arguments='--other';$foreign.Save()
    $failure=$null
    try{New-TrialLaunchTransaction -Update | Out-Null}catch{$failure=$_.Exception.Message}
    Check ($failure -match 'Startup') 'Update must reject the colliding foreign Startup link'
    Remove-OwnedStartup
    Check ((Open-TrialLink $TrialStartup).Arguments -ceq '--other') 'Uninstall must not remove a foreign Startup link'
    $foreign=Open-TrialLink $TrialShortcut;$foreign.WorkingDirectory=[IO.Path]::GetTempPath();$foreign.Save()
    Remove-OwnedShortcut
    Check (Test-Path -LiteralPath $TrialShortcut) 'Uninstall must not remove a foreign Settings link'
    'PASS launch registration: clean, legacy migration, rollback, ownership and uninstall cleanup'
}finally{if([IO.Directory]::Exists($area)){[IO.Directory]::Delete($area,$true)}}
