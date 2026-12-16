# Portable transaction regression. No Windows registry, shell, or host preferences are used.
param([string]$Workers=(Join-Path (Split-Path $PSScriptRoot) 'trial'))
$ErrorActionPreference='Stop'

class FixtureKey {
    [hashtable]$Values
    FixtureKey([hashtable]$values){$this.Values=$values}
    [object]GetValue([string]$name){return $this.Values[$name]}
    [string]GetValueKind([string]$name){if($this.Values[$name] -is [int]){return 'DWord'};return 'String'}
    [void]SetValue([string]$name,[object]$value,[string]$kind){$this.Values[$name]=$value}
}
class FixtureReplace {
    static [string]$Target
    static [string]$Mode
    static [string]$Incoming
    static [string]$Backup
    static [void]Replace([string]$incoming,[string]$target,[string]$backup){
        if($target -cne [FixtureReplace]::Target -or [FixtureReplace]::Backup){
            [IO.File]::Replace($incoming,$target,$backup)
            return
        }
        [FixtureReplace]::Incoming=$incoming
        [FixtureReplace]::Backup=$backup
        # ERROR_UNABLE_TO_MOVE_REPLACEMENT_2: the replaced file has been moved to the backup.
        [IO.File]::Move($target,$backup)
        if([FixtureReplace]::Mode -eq 'unexpected'){[IO.File]::WriteAllText($target,'foreign bytes')}
        if([FixtureReplace]::Mode -eq 'bad-backup'){[IO.File]::WriteAllText($backup,'corrupt backup bytes')}
        if([FixtureReplace]::Mode -eq 'replacement-present'){[IO.File]::Copy($incoming,$target)}
        throw [IO.IOException]::new('Injected Win32 1177 after moving original to backup',-2147023719)
    }
}
function Check([bool]$ok,[string]$message){if(!$ok){throw $message}}
function Load-FixtureWorker([string]$name){
    $errors=$null
    $ast=[Management.Automation.Language.Parser]::ParseFile((Join-Path $Workers $name),[ref]$null,[ref]$errors)
    if($errors){throw ($errors -join '; ')}
    # Load definitions only: do not even resolve the host's Programs or Startup paths.
    foreach($def in $ast.EndBlock.Statements | Where-Object {$_ -is [Management.Automation.Language.FunctionDefinitionAst]}){
        $text=$def.Extent.Text.Replace('[IO.File]::Replace(', '[FixtureReplace]::Replace(').Replace('[Microsoft.Win32.RegistryKey]', '[FixtureKey]')
        [scriptblock]::Create($text)
    }
}
foreach($def in (Load-FixtureWorker 'TrialCommon.ps1')+(Load-FixtureWorker 'UpdateCore.ps1')){. $def}
# WScript COM adapter; link payloads and the worker's ownership/staging/rollback are exercised on disk.
function Open-TrialLink([string]$Path){
    $link=if([IO.File]::Exists($Path)){Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json}else{[pscustomobject]@{TargetPath='';Arguments='';WorkingDirectory='';IconLocation='';WindowStyle=1}}
    $link | Add-Member -NotePropertyName Path -NotePropertyValue $Path
    $link | Add-Member -MemberType ScriptMethod -Name Save -Value {
        [IO.File]::WriteAllText($this.Path,($this | Select-Object TargetPath,Arguments,WorkingDirectory,IconLocation,WindowStyle | ConvertTo-Json -Compress))
    }
    $link
}

function Test-PartialReplace([string]$failureName,[string]$mode){
    $area=Join-Path ([IO.Path]::GetTempPath()) ('KongStroke-ReplaceFixture-'+[guid]::NewGuid().ToString('N'))
    try {
        $TrialRoot=Join-Path $area 'install';$stage=Join-Path $area 'stage';$links=Join-Path $area 'links'
        foreach($dir in $TrialRoot,$stage,$links){[void][IO.Directory]::CreateDirectory($dir)}
        $TrialShortcut=Join-Path $links 'Settings.lnk';$TrialStartup=Join-Path $links 'Startup.lnk'
        $TrialSettingsExe=Join-Path $TrialRoot 'KongStrokeSettings.exe';$TrialSettingsCmd=Join-Path $TrialRoot 'Settings.cmd'
        $oldDll=Join-Path $TrialRoot 'hk_stroke_tsf.dll';$newDll=Join-Path $TrialRoot 'hk_stroke_tsf-10.5.18.dll'
        $originals=@{};$missing=@($newDll,$TrialStartup)
        [IO.File]::WriteAllText($oldDll,'old DLL');$originals[$oldDll]=(Get-FileHash -LiteralPath $oldDll).Hash
        $legacy=Open-TrialLink $TrialShortcut
        $legacy.TargetPath=$TrialSettingsCmd;$legacy.WorkingDirectory=$TrialRoot;$legacy.WindowStyle=7;$legacy.Save()
        $originals[$TrialShortcut]=(Get-FileHash -LiteralPath $TrialShortcut).Hash
        foreach($name in 'hk_stroke_tsf.dll','Settings.ps1','TrialCommon.ps1','Uninstall.ps1','README.md','ProfileIcon.ps1','ProfilePen.ico','ProfileLight.ico','KongStrokeSettings.exe'){
            [IO.File]::WriteAllText((Join-Path $stage $name),"new $name")
            if($name -eq 'hk_stroke_tsf.dll'){continue}
            $file=Join-Path $TrialRoot $name
            if($name -in 'ProfilePen.ico','KongStrokeSettings.exe'){$missing+=@($file);continue}
            [IO.File]::WriteAllText($file,"old $name");$originals[$file]=(Get-FileHash -LiteralPath $file).Hash
        }
        $com=[FixtureKey]::new(@{''=$oldDll});$profile=[FixtureKey]::new(@{IconFile=$oldDll;IconIndex=0});$arp=[FixtureKey]::new(@{DisplayVersion='10.5.17'})
        $fault=if($failureName -eq 'Settings.lnk'){$TrialShortcut}else{Join-Path $TrialRoot $failureName}
        [FixtureReplace]::Target=$fault;[FixtureReplace]::Mode=$mode;[FixtureReplace]::Incoming=$null;[FixtureReplace]::Backup=$null
        $failure=$null
        try{Invoke-TrialInPlaceUpdate $TrialRoot $stage '10.5.18' $com $profile $arp -RegisterLaunchLinks}catch{$failure=$_.Exception.Message}
        Check ([FixtureReplace]::Backup -and $failure -match 'Injected Win32 1177') 'The injected file replacement must move the original and throw'
        if($mode -in 'unexpected','bad-backup'){
            Check ($failure -match 'Rollback needs attention' -and $failure -notmatch 'rollback verified') 'An unresolved path must not be called a verified rollback'
            if($mode -eq 'unexpected'){
                Check ([IO.File]::ReadAllText($fault) -ceq 'foreign bytes') 'Rollback must not overwrite an unexpected target'
                Check ((Get-FileHash -LiteralPath ([FixtureReplace]::Backup)).Hash -ceq $originals[$fault]) 'Original backup evidence was lost'
            }else{
                Check (!(Test-Path -LiteralPath $fault)) 'Rollback restored unverified backup bytes'
                Check ([IO.File]::ReadAllText([FixtureReplace]::Backup) -ceq 'corrupt backup bytes') 'Unverified backup evidence was lost'
            }
            Check ([IO.File]::Exists([FixtureReplace]::Incoming)) 'Incoming replacement evidence was lost'
            $originals.Remove($fault)
        }else{
            Check ($failure -match 'rollback verified') "Rollback should verify for a recoverable partial replacement: $failure"
            Check ([IO.File]::Exists($fault)) "Rollback reported verified but the original is missing: $failureName"
            Check (!(Test-Path -LiteralPath ([FixtureReplace]::Backup)) -and !(Test-Path -LiteralPath ([FixtureReplace]::Incoming))) 'Verified rollback left scratch evidence behind'
        }
        foreach($file in $originals.Keys){Check ([IO.File]::Exists($file) -and (Get-FileHash -LiteralPath $file).Hash -ceq $originals[$file]) "Original bytes did not verify: $file"}
        foreach($file in $missing){Check (!(Test-Path -LiteralPath $file)) "Originally absent path remains: $file"}
        Check ($com.GetValue('') -ceq $oldDll -and $profile.GetValue('IconFile') -ceq $oldDll -and $arp.GetValue('DisplayVersion') -ceq '10.5.17') 'Original registration did not verify'
        "PASS $failureName / $mode"
    }finally{if([IO.Directory]::Exists($area)){[IO.Directory]::Delete($area,$true)}}
}
$issues=@()
foreach($failureName in 'TrialCommon.ps1','Settings.lnk'){
    foreach($mode in 'original-moved','replacement-present','unexpected','bad-backup'){
        try{Test-PartialReplace $failureName $mode}catch{$issues+=@("$failureName / ${mode}: $($_.Exception.Message)")}
    }
}
if($issues.Count){throw ($issues -join "`n")}
