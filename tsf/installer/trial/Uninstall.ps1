[CmdletBinding()]
param([switch]$NoPrompt,[string]$ExpectedSid,[switch]$Wizard)
$ErrorActionPreference='Stop'
if($Wizard){$env:PSModulePath=Join-Path $PSHOME 'Modules'}
. (Join-Path $PSScriptRoot 'TrialCommon.ps1')
if($PSScriptRoot -ne $TrialRoot){throw 'Run the uninstaller from the installed location.'}
if(!(Enter-TrialAdmin $PSCommandPath $NoPrompt $ExpectedSid)){return}
if(!$NoPrompt){
    Write-Host 'Remove Hong Kong Stroke Trial and its appearance settings? Existing keyboards are preserved.'
    if((Read-Host 'Type YES to uninstall') -cne 'YES'){return}
}
$maintenance=Enter-TrialMaintenance
try {
if((Get-ItemPropertyValue -LiteralPath $TrialArp -Name InstallLocation) -ne $TrialRoot){throw 'Uninstall entry does not match the expected location.'}
$arpKey=Get-Item -LiteralPath $TrialArp
try{$ownerSid=$arpKey.GetValue('OwnerSid')}finally{$arpKey.Close()}
if($ownerSid){
    Assert-TrialDesktopOwner
    if($ownerSid -ne [Security.Principal.WindowsIdentity]::GetCurrent().User.Value){throw 'Sign into the Windows account that installed Hong Kong Stroke before uninstalling.'}
    $TrialFiles+=@('UninstallHKStroke.exe','README.md','KongStroke.ico')
}elseif($Wizard){throw 'This graphical uninstaller is not registered for the installed trial.'}
if(Test-Path "$TrialCom\InprocServer32"){
    $reg=Get-Item -LiteralPath "$TrialCom\InprocServer32"
    try{if(!(Test-TrialDllPath ($reg.GetValue('')) $TrialRoot)){throw 'Refusing to remove a foreign COM registration.'}}finally{$reg.Close()}
}
foreach($file in (Get-ChildItem -LiteralPath $TrialRoot -File -Filter 'hk_stroke_tsf-*.dll')){
    if(Test-TrialDllPath $file.FullName $TrialRoot){Assert-TrialRegularFile $file.FullName;$TrialFiles+=@($file.Name)}
}
$defaultBefore=Get-InputOverride
$before=Get-WinUserLanguageList
$langs=Get-WinUserLanguageList
$changed=$false
$prefs=[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\HKStrokeTrial')
$addedTag=$null
if($prefs){try {$addedTag=$prefs.GetValue('AddedLanguageTag')} finally {$prefs.Dispose()}}
$slot=$langs | Where-Object {$_.LanguageTag -eq $addedTag -and $_.InputMethodTips -contains $TrialTip} | Select-Object -First 1
foreach($lang in $langs){if($lang.InputMethodTips.Remove($TrialTip)){$changed=$true}}
$dropTag=''
if($slot -and $addedTag -in $TraditionalSlots -and !$slot.InputMethodTips.Count -and $langs.Count -gt 1){
    [void]$langs.Remove($slot);$changed=$true;$dropTag=$addedTag
}
# Windows never leaves a language without an input method, so any slot we emptied
# comes back with that language's default keyboard; those slots are compared by
# tag only and reported after the write.
$loose=@($langs | Where-Object {@($_.InputMethodTips).Count -eq 0} | ForEach-Object {$_.LanguageTag})
$dropped=@();if($dropTag){$dropped=@($dropTag)}
$expected=Get-LooseInputSignature $before $loose $dropped
if($changed){Set-WinUserLanguageList $langs -Force}
$read=Get-WinUserLanguageList
if(@($read | Where-Object {$_.InputMethodTips -contains $TrialTip}).Count -or (Get-LooseInputSignature $read $loose $dropped) -ne $expected){Set-WinUserLanguageList $before -Force;throw 'Windows did not preserve the other keyboards; no registration was removed.'}
if($defaultBefore -notlike "*$TrialClsid*" -and (Get-InputOverride) -ne $defaultBefore){Set-WinUserLanguageList $before -Force;throw 'Unexpected change to the default input method.'}
foreach($tag in ($loose+$dropped)){
    $now=$read | Where-Object {$_.LanguageTag -eq $tag} | Select-Object -First 1
    if(!$now){Write-Host "Windows removed the emptied $tag language slot.";continue}
    $refilled=@($now.InputMethodTips | Where-Object {$_ -ne $TrialTip})
    if($refilled.Count){Write-Host ("Windows added its default keyboard to the emptied $tag slot: " + ($refilled -join ', '))}
}
Run-TrialSetup 'unregister'
Remove-OwnedShortcut
Remove-OwnedStartup
Remove-TrialPreferences
$pending=Remove-TrialFiles -PermitReboot
Remove-Item -LiteralPath $TrialArp
if((Test-Path $TrialCom) -or (Test-Path $TrialArp) -or (Test-Path $TrialPrefs) -or (Test-OwnedShortcut) -or (Test-OwnedStartup)){throw 'Uninstall state did not verify.'}
if($pending){Write-Host 'Unregistered. Windows will remove the in-use DLL on the next restart.';if($Wizard){exit 3010}}
else{Write-Host 'Uninstalled. No restart was requested.'}
}finally{$maintenance.ReleaseMutex();$maintenance.Dispose()}