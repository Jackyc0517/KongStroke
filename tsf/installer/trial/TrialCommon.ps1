# Shared by the trial installers; dot-sourced only.
$TrialRoot=Join-Path $env:ProgramFiles 'HongKongStrokeTrial'
$TrialClsid='{2EDC4144-84A4-471B-AFB8-126EB0D4518B}'
$TrialTip='0404:{2EDC4144-84A4-471B-AFB8-126EB0D4518B}{E9CFA3DB-F866-45AC-9399-A5B67D38CEC2}'
$TraditionalSlots=@('zh-TW','zh-Hant-TW')
$TrialCom="HKLM:\SOFTWARE\Classes\CLSID\$TrialClsid"
$TrialPrefs='HKCU:\Software\HKStrokeTrial'
$TrialArp='HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\HongKongStrokeTrial'
$TrialExe=Join-Path $TrialRoot 'trial-setup.exe'
$Ps64=Join-Path $env:WINDIR 'System32\WindowsPowerShell\v1.0\powershell.exe'
$TrialDisplay=-join (0x6E2F,0x7B46 | ForEach-Object {[char]$_})
$TrialSettingsName=$TrialDisplay+(-join (0x8A2D,0x5B9A | ForEach-Object {[char]$_}))
$TrialShortcut=Join-Path ([Environment]::GetFolderPath('Programs')) ($TrialSettingsName+'.lnk')
$TrialStartup=Join-Path ([Environment]::GetFolderPath('Startup','DoNotVerify')) 'KongStroke Shortcut Sync.lnk'
$TrialSettingsCmd=Join-Path $TrialRoot 'Settings.cmd'
$TrialSettingsExe=Join-Path $TrialRoot 'KongStrokeSettings.exe'
$TrialFiles=@('hk_stroke_tsf.dll','trial-setup.exe','Settings.ps1','Settings.cmd','KongStrokeSettings.exe','SourceHanSansHC-Regular.otf','OFL-SourceHanSans.txt','Uninstall.ps1','TrialCommon.ps1','ProfileIcon.ps1','ProfilePen.ico','ProfileLight.ico')
function Enter-TrialAdmin([string]$Script,[bool]$NoPrompt,[string]$ExpectedSid) {
    $identity=[Security.Principal.WindowsIdentity]::GetCurrent()
    $sid=$identity.User.Value
    if($ExpectedSid -and $ExpectedSid -ne $sid){throw 'Use an administrator account and approve as that same Windows user.'}
    $isAdmin=[Security.Principal.WindowsPrincipal]::new($identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    if(!$isAdmin){
        if($NoPrompt -or $ExpectedSid){throw 'Administrator permissions required.'}
        $p=Start-Process -FilePath $Ps64 -Verb RunAs -Wait -PassThru -ArgumentList ('-NoProfile -STA -ExecutionPolicy Bypass -File "{0}" -ExpectedSid {1}' -f $Script,$sid)
        if($p.ExitCode -ne 0){throw "The elevated action failed (exit $($p.ExitCode))."}
        return $false
    }
    if((-not [Environment]::Is64BitProcess) -or [Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString() -ne 'X64'){throw 'This trial is for Windows x64 only.'}
    return $true
}
function Assert-TrialDesktopOwner {
    if(!('HKStroke.ShellIdentity' -as [type])){
        Add-Type -Namespace HKStroke -Name ShellIdentity -MemberDefinition '[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern System.IntPtr GetShellWindow(); [System.Runtime.InteropServices.DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr window, out uint processId);'
    }
    $desktop=[HKStroke.ShellIdentity]::GetShellWindow()
    [uint32]$shellPid=0
    if(!$desktop -or ![HKStroke.ShellIdentity]::GetWindowThreadProcessId($desktop,[ref]$shellPid) -or !$shellPid){throw 'No interactive Windows desktop found.'}
    $shell=Get-CimInstance Win32_Process -Filter "ProcessId = $shellPid"
    $owner=Invoke-CimMethod -InputObject $shell -MethodName GetOwnerSid
    if($owner.ReturnValue -ne 0 -or $owner.Sid -ne [Security.Principal.WindowsIdentity]::GetCurrent().User.Value){throw 'Use your own administrator account. Approving with a different account will not install or remove this input method.'}
}
function Get-InputOverride { [string](Get-WinDefaultInputMethodOverride).InputMethodTip }
function Get-OtherInputs($List){
    foreach($lang in $List){[pscustomobject]@{Tag=$lang.LanguageTag;Tips=@($lang.InputMethodTips | Where-Object {$_ -ne $TrialTip});Handwriting=$lang.Handwriting;Spellchecking=$lang.Spellchecking}}
}
function Get-InputSignature($List) { ConvertTo-Json -InputObject @(Get-OtherInputs $List) -Depth 4 -Compress }
function Get-SignatureWithout($List,[string]$Tag) { ConvertTo-Json -InputObject @(Get-OtherInputs $List | Where-Object Tag -ne $Tag) -Depth 4 -Compress }
function Get-LooseInputSignature($List,[string[]]$LooseTags,[string[]]$AbsentTags){
    # Windows never leaves a language without an input method: a slot we emptied
    # is refilled with that language's default keyboard. Those slots are compared
    # by tag only, tags we deliberately dropped may be absent, and every other
    # slot must still match exactly.
    ConvertTo-Json -InputObject @(Get-OtherInputs $List | Where-Object {$AbsentTags -notcontains $_.Tag} | ForEach-Object {
        if($LooseTags -contains $_.Tag){$_.Tips='*';$_.Handwriting='*';$_.Spellchecking='*'}
        $_
    }) -Depth 4 -Compress
}
function Run-TrialSetup([string]$Action) {
    & $TrialExe $Action | Out-Host
    if($LASTEXITCODE){throw "Native TSF $Action failed."}
}
function Add-TrialInput {
    if(!('HKStroke.Input' -as [type])){
        Add-Type -Namespace HKStroke -Name Input -MemberDefinition '[System.Runtime.InteropServices.DefaultDllImportSearchPaths(System.Runtime.InteropServices.DllImportSearchPath.System32)] [System.Runtime.InteropServices.DllImport("input.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode, ExactSpelling=true)] [return:System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.Bool)] public static extern bool InstallLayoutOrTip(string tip, uint flags);'
    }
    # Zero flags adds only this TIP and never requests a default/clean install.
    if(![HKStroke.Input]::InstallLayoutOrTip($TrialTip,0)){throw 'Windows could not add the trial keyboard.'}
}
function Open-TrialLink([string]$Path) {
    (New-Object -ComObject WScript.Shell).CreateShortcut($Path)
}
function Test-TrialLink([string]$Path,[switch]$Startup,[switch]$AllowLegacy) {
    if(!(Test-Path -LiteralPath $Path)){return $false}
    $entry=Get-Item -LiteralPath $Path -Force
    if($entry.PSIsContainer -or ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint)){return $false}
    try{$link=Open-TrialLink $Path}catch{return $false}
    if($link.WorkingDirectory -ine $TrialRoot){return $false}
    if($Startup){return ($link.TargetPath -ieq $TrialSettingsExe -and $link.Arguments -ceq '--sync-shortcut')}
    return (!$link.Arguments -and ($link.TargetPath -ieq $TrialSettingsExe -or ($AllowLegacy -and $link.TargetPath -ieq $TrialSettingsCmd)))
}
function Test-OwnedShortcut {Test-TrialLink $TrialShortcut -AllowLegacy}
function Test-OwnedStartup {Test-TrialLink $TrialStartup -Startup}
function New-TrialLaunchTransaction([switch]$Update) {
    $nonce=[guid]::NewGuid().ToString('N')
    foreach($path in $TrialShortcut,$TrialStartup){
        $startup=$path -ieq $TrialStartup
        $label=if($startup){'Startup'}else{'Settings'}
        $exists=Test-Path -LiteralPath $path
        if($exists -and (!$Update -or !(Test-TrialLink $path -Startup:$startup -AllowLegacy))){throw "The $label link already exists and cannot be replaced safely."}
        if($Update -and !$startup -and !$exists){throw 'The KongStroke Settings link is missing.'}
        $keep=$exists -and (Test-TrialLink $path -Startup:$startup)
        $dir=[IO.Path]::GetDirectoryName($path)
        if(!(Test-Path -LiteralPath $dir -PathType Container)){throw "The current user's $label folder is missing."}
        # Never put an executable staging link directly in Startup: an interrupted
        # install must not leave a second item that Explorer can run at sign-in.
        $scratch=if($startup){Join-Path $dir ".$nonce.$label"}else{$null}
        $incomingDir=if($scratch){$scratch}else{$dir}
        [pscustomobject]@{
            Path=$path;Startup=$startup;Incoming=(Join-Path $incomingDir ".$nonce.$label.lnk");Backup=(Join-Path $dir ".$nonce.$label.bak")
            Scratch=$scratch;ScratchCreated=$false
            Original=if($exists){(Get-FileHash -LiteralPath $path).Hash}else{$null}
            Keep=$keep;Attempted=$false;Installed=$null
        }
    }
}
function Set-TrialLaunchLinks($Transaction) {
    Assert-TrialRegularFile $TrialSettingsExe
    foreach($entry in $Transaction){
        if($entry.Keep){continue}
        if($entry.Scratch){
            New-Item -Path $entry.Scratch -ItemType Directory | Out-Null
            $entry.ScratchCreated=$true
        }
        $link=Open-TrialLink $entry.Incoming
        $link.TargetPath=$TrialSettingsExe
        $link.WorkingDirectory=$TrialRoot
        $link.Arguments=if($entry.Startup){'--sync-shortcut'}else{''}
        $link.WindowStyle=1
        $icon=Join-Path $TrialRoot 'KongStroke.ico'
        if(!$entry.Startup -and (Test-Path -LiteralPath $icon -PathType Leaf)){$link.IconLocation=$icon+',0'}
        $link.Save()
        if(!(Test-TrialLink $entry.Incoming -Startup:$entry.Startup)){throw 'The staged KongStroke link failed validation.'}
        $entry.Installed=(Get-FileHash -LiteralPath $entry.Incoming).Hash
        if($entry.Original){
            if(!(Test-OwnedShortcut) -or (Get-FileHash -LiteralPath $entry.Path).Hash -ne $entry.Original){throw 'The KongStroke Settings link changed during update.'}
        }
        $entry.Attempted=$true
        if($entry.Original){[IO.File]::Replace($entry.Incoming,$entry.Path,$entry.Backup)}else{[IO.File]::Move($entry.Incoming,$entry.Path)}
        if(!(Test-TrialLink $entry.Path -Startup:$entry.Startup) -or (Get-FileHash -LiteralPath $entry.Path).Hash -ne $entry.Installed){throw 'The installed KongStroke link failed readback.'}
    }
}
function Undo-TrialLaunchLinks($Transaction) {
    $issues=@()
    for($i=$Transaction.Count-1;$i -ge 0;$i--){
        $entry=$Transaction[$i]
        try {
            Restore-TrialFile $entry.Path $entry.Original $entry.Installed $entry.Backup $entry.Attempted
        }catch{$issues+=@("$($entry.Path): $($_.Exception.Message); backup: $($entry.Backup)")}
    }
    if($issues.Count){throw ($issues -join '; ')}
}
function Complete-TrialLaunchLinks($Transaction,[switch]$Commit,[switch]$RollbackVerified) {
    if(!$Commit -and !$RollbackVerified){return}
    foreach($entry in $Transaction){
        if($entry.Keep){continue}
        try{
            if(!$entry.Scratch -or $entry.ScratchCreated){[IO.File]::Delete($entry.Incoming)}
            if($entry.ScratchCreated){[IO.Directory]::Delete($entry.Scratch)}
            Clear-TrialFileBackup $entry.Backup
        }catch{Write-Warning 'A temporary KongStroke link file could not be removed.'}
    }
}
function Remove-TrialPreferences([string]$Path=$TrialPrefs) {
    # The learned-character counts live in a child key, so the tree must be
    # removed recursively; a non-interactive worker cannot answer a prompt.
    if(!(Test-Path -LiteralPath $Path)){return}
    Remove-Item -LiteralPath $Path -Recurse -Force
    if(Test-Path -LiteralPath $Path){throw "The KongStroke settings folder could not be removed: $Path"}
}
function Remove-OwnedShortcut {
    if(Test-OwnedShortcut){Remove-Item -LiteralPath $TrialShortcut -Force}
}
function Remove-OwnedStartup {
    if(Test-OwnedStartup){Remove-Item -LiteralPath $TrialStartup -Force}
}
function Test-TrialDllPath([string]$Path,[string]$Root) {
    if(!$Path -or ![IO.Path]::IsPathRooted($Path)){return $false}
    if([IO.Path]::GetDirectoryName($Path) -ine $Root){return $false}
    return ([IO.Path]::GetFileName($Path) -match '^hk_stroke_tsf(?:-10\.5\.[0-9]{1,6})?\.dll$')
}
function Assert-TrialRegularFile([string]$Path) {
    $item=Get-Item -LiteralPath $Path -Force
    if($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw "Not a regular file: $Path"}
}
function Get-TrialFileHashOrAbsent([string]$Path) {
    try{$item=Get-Item -LiteralPath $Path -Force -ErrorAction Stop}
    catch [Management.Automation.ItemNotFoundException]{return $null}
    if($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw "Not a regular file: $Path"}
    (Get-FileHash -LiteralPath $Path -ErrorAction Stop).Hash
}
function Restore-TrialFile([string]$Path,[string]$Original,[string]$Installed,[string]$Backup,[bool]$Attempted) {
    $actual=[string](Get-TrialFileHashOrAbsent $Path)
    if($actual -ceq $Original){return} # includes a target that was and still is absent
    if(!$Attempted -or ($actual -and $actual -cne $Installed)){throw 'Unexpected target bytes; not overwriting or deleting them.'}

    if($Original){
        # ReplaceFile can move the old file to the backup before throwing (e.g. Win32 1177).
        # Only a byte-verified backup can restore it; leave that backup intact until rollback verifies.
        if((Get-TrialFileHashOrAbsent $Backup) -cne $Original){throw 'The original backup is missing or does not match.'}
        $restore=$Backup+'.restore'
        [IO.File]::Copy($Backup,$restore)
        try {
            if($actual){[IO.File]::Replace($restore,$Path,($Backup+'.discard'))}
            else{[IO.File]::Move($restore,$Path)}
        }catch{
            # The recovery operation can also report an error after changing files.
            if((Get-TrialFileHashOrAbsent $Path) -cne $Original){throw}
        }
    }else{
        [IO.File]::Delete($Path)
    }
    if([string](Get-TrialFileHashOrAbsent $Path) -cne $Original){throw 'Original bytes or absence did not verify.'}
}
function Clear-TrialFileBackup([string]$Backup) {
    foreach($path in $Backup,($Backup+'.restore'),($Backup+'.discard')){[IO.File]::Delete($path)}
}
function Enter-TrialMaintenance {
    $mutex=[Threading.Mutex]::new($false,'Global\KongStrokeTrial-Maintenance-2EDC4144')
    try {
        try{$acquired=$mutex.WaitOne(0)}catch [Threading.AbandonedMutexException]{$acquired=$true}
        if(!$acquired){throw 'Another KongStroke install, update or uninstall is running.'}
        return $mutex
    }catch{$mutex.Dispose();throw}
}
function Test-TrialDeletionQueue([string[]]$Entries,[string]$Root) {
    for($i=0;$i -lt $Entries.Count;$i+=2){
        # Windows can prefix a source with *1 and omit the final empty destination when read as REG_MULTI_SZ.
        $target=if($i+1 -lt $Entries.Count){$Entries[$i+1]}else{$null}
        $source=$Entries[$i] -replace '^\*\d+',''
        if(!$target -and $source.StartsWith('\??\')){
            $path=$source.Substring(4)
            if($path -ieq $Root -or $path -ieq (Join-Path $Root 'KongStroke.ico') -or (Test-TrialDllPath $path $Root)){return $true}
        }
    }
    return $false
}
function Test-TrialRebootPending {
    $key=[Microsoft.Win32.Registry]::LocalMachine.OpenSubKey('SYSTEM\CurrentControlSet\Control\Session Manager')
    if(!$key){return $false}
    try {Test-TrialDeletionQueue ([string[]]$key.GetValue('PendingFileRenameOperations')) $TrialRoot} finally {$key.Dispose()}
}
function Remove-TrialFiles([switch]$PermitReboot) {
    $queued=@()
    foreach($name in $TrialFiles){
        $file=Join-Path $TrialRoot $name
        if(!(Test-Path -LiteralPath $file)){continue}
        Assert-TrialRegularFile $file
        try{Remove-Item -LiteralPath $file -Force}
        catch {
            $fileBusy=$_.Exception -is [IO.IOException] -or $_.Exception -is [UnauthorizedAccessException]
            if(!$PermitReboot -or ($name -ne 'KongStroke.ico' -and !(Test-TrialDllPath $file $TrialRoot)) -or !$fileBusy){throw}
            if(!('HKStroke.Files' -as [type])){
                Add-Type -Namespace HKStroke -Name Files -MemberDefinition '[System.Runtime.InteropServices.DllImport("kernel32.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode, SetLastError=true)] private static extern bool MoveFileEx(string oldPath, string newPath, int flags); public static int ScheduleRemove(string path) { return MoveFileEx(path, null, 4) ? 0 : System.Runtime.InteropServices.Marshal.GetLastWin32Error(); }'
            }
            $code=[HKStroke.Files]::ScheduleRemove($file)
            if($code){throw "Could not schedule $name for deletion (Win32 $code)."}
            $queued+=@($name)
        }
    }
    $remaining=@(Get-ChildItem -LiteralPath $TrialRoot -Force)
    if(!$remaining.Count){Remove-Item -LiteralPath $TrialRoot}
    elseif($queued.Count -and !@($remaining|Where-Object {$_.PSIsContainer -or $_.Name -notin $queued}).Count){
        $code=[HKStroke.Files]::ScheduleRemove($TrialRoot)
        if($code){throw "Could not schedule the app directory for deletion (Win32 $code)."}
    }
    return ($queued.Count -gt 0)
}