param([Parameter(Mandatory=$true)][string]$Workers,[Parameter(Mandatory=$true)][string]$OldDll,[Parameter(Mandatory=$true)][string]$NewDll,[Parameter(Mandatory=$true)][string]$Launcher,[switch]$FromVersioned,[string]$PreviousRelease,[string]$NextRelease='10.5.22')
$ErrorActionPreference='Stop'
. ([scriptblock]::Create([IO.File]::ReadAllText((Join-Path $Workers 'TrialCommon.ps1'))))
function Check([bool]$value,[string]$why){if(!$value){throw $why}}
$key='Software\KongStroke_UpdateFixture_'+[guid]::NewGuid().ToString('N')
$area=Join-Path $env:TEMP ([IO.Path]::GetFileName($key))
$root=Join-Path $area 'app';$stage=Join-Path $area 'stage'
$oldVersion=if($PreviousRelease){$PreviousRelease}elseif($FromVersioned){'10.5.12'}else{'10.5.9'}
$newVersion=$NextRelease
Check ($oldVersion -match '^10\.5\.[0-9]{1,6}$' -and $newVersion -match '^10\.5\.[0-9]{1,6}$' -and [version]$oldVersion -lt [version]$newVersion) 'Use two supported ascending fixture versions'
$oldName=if($FromVersioned){"hk_stroke_tsf-$oldVersion.dll"}else{'hk_stroke_tsf.dll'}
$before=Join-Path $root $oldName;$target=Join-Path $root "hk_stroke_tsf-$newVersion.dll"
$hive=[Microsoft.Win32.Registry]::CurrentUser
$com=$null;$profile=$null;$arp=$null;$prefs=$null;$held=$null;$loaded=[intptr]::Zero
try{
    $core=Join-Path $Workers 'UpdateCore.ps1'
    Check (Test-Path -LiteralPath $core) 'Missing in-place update worker'
    . ([scriptblock]::Create([IO.File]::ReadAllText($core)))
    [void][IO.Directory]::CreateDirectory($root);[void][IO.Directory]::CreateDirectory($stage)
    # Real WScript links, inside the fixture directory rather than the user's Start Menu or Startup.
    $TrialRoot=$root
    $TrialShortcut=Join-Path $area 'settings.lnk';$TrialStartup=Join-Path $area 'startup.lnk'
    $TrialSettingsCmd=Join-Path $root 'Settings.cmd';$TrialSettingsExe=Join-Path $root 'KongStrokeSettings.exe'
    [IO.File]::WriteAllText($TrialSettingsCmd,'@exit /b 0')
    [IO.File]::Copy($Launcher,(Join-Path $stage 'KongStrokeSettings.exe'))
    $link=Open-TrialLink $TrialShortcut
    $link.TargetPath=$TrialSettingsCmd;$link.WorkingDirectory=$root;$link.WindowStyle=7;$link.Save()
    $legacyHash=(Get-FileHash -LiteralPath $TrialShortcut).Hash
    foreach($name in 'Settings.ps1','TrialCommon.ps1','Uninstall.ps1','README.md'){
        [IO.File]::WriteAllText((Join-Path $root $name),'old '+$name)
        [IO.File]::WriteAllText((Join-Path $stage $name),'new '+$name)
    }
    foreach($name in 'ProfileIcon.ps1','ProfilePen.ico','ProfileLight.ico'){
        [IO.File]::Copy((Join-Path $Workers $name),(Join-Path $stage $name))
    }
    [IO.File]::Copy($OldDll,$before)
    [IO.File]::Copy($NewDll,(Join-Path $stage 'hk_stroke_tsf.dll'))
    $original=(Get-FileHash -LiteralPath $before).Hash
    $com=$hive.CreateSubKey($key+'\Com');$profile=$hive.CreateSubKey($key+'\Profile');$arp=$hive.CreateSubKey($key+'\Arp');$prefs=$hive.CreateSubKey($key+'\Prefs')
    $com.SetValue('',$before);$profile.SetValue('IconFile',$before);$profile.SetValue('IconIndex',0);$profile.SetValue('Enable',1)
    $arp.SetValue('DisplayVersion',$oldVersion);$prefs.SetValue('ModeShortcut',2);$prefs.SetValue('StrokeLayout',1);$prefs.SetValue('LearnCommonCharacters',0)
    $counts=$prefs.CreateSubKey('CommonCharacterCountsV1');try{$counts.SetValue('fixture-count',12)}finally{$counts.Dispose()}
    Add-Type -Namespace KSFixture -Name Native -MemberDefinition '[System.Runtime.InteropServices.DllImport("kernel32", CharSet=System.Runtime.InteropServices.CharSet.Unicode, SetLastError=true)] public static extern System.IntPtr LoadLibraryEx(string path, System.IntPtr file, uint flags); [System.Runtime.InteropServices.DllImport("kernel32")] public static extern bool FreeLibrary(System.IntPtr module);'
    $loaded=[KSFixture.Native]::LoadLibraryEx($before,[intptr]::Zero,0x1100)
    Check ($loaded -ne [intptr]::Zero) 'Windows did not load the old module'
    $held=[IO.File]::Open($before,'Open','Read','Read')
    $failure=$null
    $readonly=$hive.OpenSubKey($key+'\Arp')
    try{Invoke-TrialInPlaceUpdate $root $stage $newVersion $com $profile $readonly -RegisterLaunchLinks}catch{$failure=$_.Exception.Message}finally{$readonly.Dispose()}
    Check ($failure -like '*rollback verified*') ('Registry denial must exercise verified rollback: '+$failure)
    Check ($com.GetValue('') -eq $before -and $profile.GetValue('IconFile') -eq $before -and $arp.GetValue('DisplayVersion') -eq $oldVersion) 'Rollback did not preserve all three settings'
    Check ([IO.File]::ReadAllText((Join-Path $root 'Uninstall.ps1')) -eq 'old Uninstall.ps1') 'Rollback failed to restore old scripts'
    Check (!(Test-Path -LiteralPath $target)) 'Rollback left an unused staged DLL installed'
    Check (!(Test-Path -LiteralPath (Join-Path $root 'ProfileLight.ico'))) 'Rollback left the newly staged brand installed'
    Check (!(Test-Path -LiteralPath $TrialSettingsExe) -and !(Test-Path -LiteralPath $TrialStartup) -and (Get-FileHash -LiteralPath $TrialShortcut).Hash -eq $legacyHash) 'Rollback did not restore original launch registration'
    Invoke-TrialInPlaceUpdate $root $stage $newVersion $com $profile $arp -RegisterLaunchLinks
    Check ($com.GetValue('') -eq $target -and $profile.GetValue('IconFile') -eq $target -and $arp.GetValue('DisplayVersion') -eq $newVersion) 'New path or version not recorded'
    Check ($profile.GetValue('Enable') -eq 1 -and $profile.GetValue('IconIndex') -eq 0 -and $prefs.GetValue('ModeShortcut') -eq 2 -and $prefs.GetValue('StrokeLayout') -eq 1 -and $prefs.GetValue('LearnCommonCharacters') -eq 0) 'A user preference or profile flag changed'
    $counts=$prefs.OpenSubKey('CommonCharacterCountsV1');try{Check ($counts.GetValue('fixture-count') -eq 12) 'Learned counts were changed'}finally{$counts.Dispose()}
    Check ((Test-TrialLink $TrialShortcut) -and (Test-OwnedStartup) -and (Get-FileHash -LiteralPath $TrialSettingsExe).Hash -eq (Get-FileHash -LiteralPath $Launcher).Hash) 'New launcher or owned links did not verify'
    Check ((Get-FileHash -LiteralPath $before).Hash -eq $original -and (Get-FileHash -LiteralPath $target).Hash -eq (Get-FileHash -LiteralPath $NewDll).Hash) 'The old module changed, or the new module does not match'
    Check ([IO.File]::ReadAllText((Join-Path $root 'Uninstall.ps1')) -eq 'new Uninstall.ps1') 'Next uninstall still uses the obsolete worker'
    $light=Join-Path $root 'ProfileLight.ico'
    Check (Test-Path -LiteralPath $light) 'Update did not install the supplied light artwork'
    $profile.SetValue('IconFile',$light)
    Invoke-TrialInPlaceUpdate $root $stage $newVersion $com $profile $arp -RegisterLaunchLinks
    Check ($profile.GetValue('IconFile') -eq $light) 'Update must preserve a selected external brand'
    $newLoaded=[KSFixture.Native]::LoadLibraryEx($target,[intptr]::Zero,0x1100)
    Check ($newLoaded -ne [intptr]::Zero -and $newLoaded -ne $loaded) 'Windows could not map the new DLL alongside the still-loaded old DLL'
    [void][KSFixture.Native]::FreeLibrary($newLoaded)
    Invoke-TrialInPlaceUpdate $root $stage $newVersion $com $profile $arp -RegisterLaunchLinks
    $failure=$null
    try{Invoke-TrialInPlaceUpdate $root $stage $oldVersion $com $profile $arp}catch{$failure=$_.Exception.Message}
    Check ($failure -like '*downgrade*') 'Older update must be rejected'
    $com.SetValue('',(Join-Path $area 'foreign.dll'))
    $failure=$null
    try{Invoke-TrialInPlaceUpdate $root $stage $newVersion $com $profile $arp}catch{$failure=$_.Exception.Message}
    Check ($failure -like '*foreign*') 'Foreign COM path must be rejected'
    Check (Test-TrialDeletionQueue @(("\??\$target"),'') $root) 'Uninstall queue must recognize a versioned DLL'
    Check (!(Test-TrialDeletionQueue @(("\??\$target"),("\??\$target.backup")) $root)) 'A queued rename is not queued deletion'
    "PASS ${oldVersion} -> ${newVersion}: old native DLL held open, new DLL loaded side-by-side, preferences preserved, rollback verified, retry and downgrade guarded"
}finally{
    if($held){$held.Dispose()}
    if($loaded -ne [intptr]::Zero){[void][KSFixture.Native]::FreeLibrary($loaded)}
    foreach($k in $prefs,$arp,$profile,$com){if($k){$k.Dispose()}}
    $hive.DeleteSubKeyTree($key,$false)
    if([IO.Directory]::Exists($area)){[IO.Directory]::Delete($area,$true)}
}
