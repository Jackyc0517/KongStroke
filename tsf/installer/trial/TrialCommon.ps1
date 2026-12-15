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
$TrialSettingsCmd=Join-Path $TrialRoot 'Settings.cmd'
$TrialFiles=@('hk_stroke_tsf.dll','trial-setup.exe','Settings.ps1','Settings.cmd','SourceHanSansHC-Regular.otf','OFL-SourceHanSans.txt','Uninstall.ps1','TrialCommon.ps1','ProfileIcon.ps1','ProfilePen.ico','ProfileLight.ico')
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
function Test-OwnedShortcut {
    if(!(Test-Path -LiteralPath $TrialShortcut)){return $false}
    (New-Object -ComObject WScript.Shell).CreateShortcut($TrialShortcut).TargetPath -eq $TrialSettingsCmd
}
function Remove-TrialPreferences([string]$Path=$TrialPrefs) {
    # The learned-character counts live in a child key, so the tree must be
    # removed recursively; a non-interactive worker cannot answer a prompt.
    if(!(Test-Path -LiteralPath $Path)){return}
    Remove-Item -LiteralPath $Path -Recurse -Force
    if(Test-Path -LiteralPath $Path){throw "The KongStroke settings folder could not be removed: $Path"}
}
function Remove-OwnedShortcut {
    if(Test-OwnedShortcut){Remove-Item -LiteralPath $TrialShortcut}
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
function Enter-TrialMaintenance {
    $mutex=[Threading.Mutex]::new($false,'Global\KongStrokeTrial-Maintenance-2EDC4144')
    try {
        try{$acquired=$mutex.WaitOne(0)}catch [Threading.AbandonedMutexException]{$acquired=$true}
        if(!$acquired){throw 'Another KongStroke update or uninstall is running.'}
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