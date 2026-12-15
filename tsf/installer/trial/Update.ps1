[CmdletBinding()]
param([Parameter(Mandatory=$true)][string]$Release)
$ErrorActionPreference='Stop'
$env:PSModulePath=Join-Path $PSHOME 'Modules'
. (Join-Path $PSScriptRoot 'TrialCommon.ps1')
. (Join-Path $PSScriptRoot 'UpdateCore.ps1')
if(!(Enter-TrialAdmin $PSCommandPath $true '')){throw 'The update needs elevation.'}
Assert-TrialDesktopOwner

function Assert-ProtectedDirectory([string]$Path) {
    $dir=Get-Item -LiteralPath $Path -Force
    if(!$dir.PSIsContainer -or ($dir.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw 'KongStroke folders must be real local directories.'}
    $sid=[Security.Principal.SecurityIdentifier]
    $trusted=@('S-1-5-18','S-1-5-32-544','S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464')
    $acl=Get-Acl -LiteralPath $Path
    if($acl.GetOwner($sid).Value -notin $trusted){throw 'Unexpected ownership of a KongStroke folder.'}
    $writers=0x500D0156
    foreach($rule in $acl.GetAccessRules($true,$true,$sid)){
        if($rule.AccessControlType -eq 'Allow' -and ([int]$rule.FileSystemRights -band $writers) -and $rule.IdentityReference.Value -notin $trusted){
            if($rule.IdentityReference.Value -eq 'S-1-3-0' -and ($rule.PropagationFlags -band [Security.AccessControl.PropagationFlags]::InheritOnly)){continue}
            throw 'A KongStroke folder can be written by an untrusted account.'
        }
    }
}
$knownProgramFiles=[Environment]::GetFolderPath([Environment+SpecialFolder]::ProgramFiles)
if($TrialRoot -ine (Join-Path $knownProgramFiles 'HongKongStrokeTrial') -or [IO.Path]::GetDirectoryName($PSScriptRoot) -ine $knownProgramFiles -or $PSScriptRoot -ieq $TrialRoot){throw 'Run the packaged graphical updater.'}
$maintenance=Enter-TrialMaintenance
$arp=$null;$com=$null;$profile=$null
try {
    $lm=[Microsoft.Win32.Registry]::LocalMachine
    $arp=$lm.OpenSubKey('SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\HongKongStrokeTrial',$true)
    $com=$lm.OpenSubKey("SOFTWARE\Classes\CLSID\$TrialClsid\InprocServer32",$true)
    $profile=$lm.OpenSubKey("SOFTWARE\Microsoft\CTF\TIP\$TrialClsid\LanguageProfile\0x00000404\{E9CFA3DB-F866-45AC-9399-A5B67D38CEC2}",$true)
    if(!$arp -or !$com -or !$profile){throw 'No supported installed copy of KongStroke. Use the full installer if it is not installed.'}
    if($arp.GetValue('OwnerSid') -ne [Security.Principal.WindowsIdentity]::GetCurrent().User.Value -or $arp.GetValue('InstallLocation') -ine $TrialRoot -or $arp.GetValue('UninstallString') -ine ('"'+(Join-Path $TrialRoot 'UninstallHKStroke.exe')+'"') -or $com.GetValue('ThreadingModel') -ine 'Apartment'){throw 'Use the original administrator account with an intact KongStroke installation.'}
    if((Test-Path -LiteralPath "HKCU:\Software\Classes\CLSID\$TrialClsid") -or (Test-TrialRebootPending)){throw 'The current input method registration is not safe to update.'}
    Assert-ProtectedDirectory $knownProgramFiles
    Assert-ProtectedDirectory $PSScriptRoot
    Assert-ProtectedDirectory $TrialRoot
    if(!(Test-OwnedShortcut)){throw 'KongStroke settings shortcut is missing or does not match this installation.'}
    $langs=Get-WinUserLanguageList
    if(@(foreach($language in $langs){foreach($tip in $language.InputMethodTips){if($tip -eq $TrialTip){$tip}}}).Count -ne 1){throw 'KongStroke is not enabled exactly once for this Windows account.'}
    Invoke-TrialInPlaceUpdate $TrialRoot $PSScriptRoot $Release $com $profile $arp
    Write-Output 'Updated. Windows was not restarted and input preferences were not changed.'
}finally{
    foreach($reg in $profile,$com,$arp){if($reg){$reg.Dispose()}}
    $maintenance.ReleaseMutex();$maintenance.Dispose()
}
