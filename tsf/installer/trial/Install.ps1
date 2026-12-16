[CmdletBinding()]
param([switch]$NoPrompt,[string]$ExpectedSid,[switch]$Wizard)
$ErrorActionPreference='Stop'
if($Wizard){$env:PSModulePath=Join-Path $PSHOME 'Modules'}
. (Join-Path $PSScriptRoot 'TrialCommon.ps1')
if(!(Enter-TrialAdmin $PSCommandPath $NoPrompt $ExpectedSid)){return}
if($Wizard){Assert-TrialDesktopOwner; $TrialFiles+=@('UninstallHKStroke.exe','README.md','KongStroke.ico')}
if(!$NoPrompt){
    Write-Host 'Install Hong Kong Stroke Trial and its Start menu settings? Existing keyboards and the default input method are preserved.'
    if((Read-Host 'Type YES to install') -cne 'YES'){return}
}
# Use the same lock as update and uninstall, including during preflight and rollback.
$maintenance=Enter-TrialMaintenance
try {
if($Wizard -and !(Test-Path -LiteralPath $TrialArp) -and !(Test-Path -LiteralPath $TrialCom) -and (Test-TrialRebootPending)){exit 3010}
if((Test-Path $TrialRoot) -or (Test-Path $TrialArp) -or (Test-Path $TrialCom) -or (Test-Path "HKCU:\Software\Classes\CLSID\$TrialClsid") -or (Test-Path "HKLM:\Software\Microsoft\CTF\TIP\$TrialClsid") -or (Test-Path "HKCU:\Software\Microsoft\CTF\TIP\$TrialClsid") -or (Test-Path $TrialPrefs)){throw 'Trial or its exact paths already exist. Uninstall the prior trial before reinstalling.'}
foreach($name in $TrialFiles){
    if(!(Test-Path -LiteralPath (Join-Path $PSScriptRoot $name) -PathType Leaf)){throw "Package file missing: $name"}
}
$before=Get-WinUserLanguageList
$defaultBefore=Get-InputOverride
$signature=Get-InputSignature $before
$addLanguage=-not @($before | Where-Object {$_.LanguageTag -in $TraditionalSlots}).Count
$launch=@(New-TrialLaunchTransaction)
$attemptedRegistration=$false
$attemptedLanguageWrite=$false
$started=$false
$prefsCreated=$false
$arpCreated=$false
$committed=$false
$rollbackVerified=$false
try {
    New-Item -ItemType Directory -Path $TrialRoot | Out-Null
    $started=$true
    foreach($name in $TrialFiles){Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination (Join-Path $TrialRoot $name)}
    $attemptedRegistration=$true
    Run-TrialSetup 'register'
    $langs=Get-WinUserLanguageList
    if((Get-InputSignature $langs) -ne $signature -or (Get-InputOverride) -ne $defaultBefore){throw 'Windows changed unrelated input settings during native registration.'}
    $attemptedLanguageWrite=$true
    Add-TrialInput
    $tips=@()
    for($attempt=0;$attempt -lt 8;$attempt++){
        $read=Get-WinUserLanguageList
        $tips=@(foreach($language in $read){foreach($tip in $language.InputMethodTips){if($tip -eq $TrialTip){$tip}}})
        if($tips.Count -eq 1){break}
        Start-Sleep -Milliseconds 500
    }
    if($tips.Count -ne 1){throw 'Windows did not list the newly enabled trial keyboard.'}
    if($addLanguage){
        $addedSlot=$read | Where-Object {$_.LanguageTag -in $TraditionalSlots -and $_.InputMethodTips -contains $TrialTip} | Select-Object -First 1
        if(!$addedSlot){throw 'New language slot missing.'}
        $actual=Get-SignatureWithout $read $addedSlot.LanguageTag
    }else{$actual=Get-InputSignature $read}
    if($actual -ne $signature -or (Get-InputOverride) -ne $defaultBefore){throw 'Input list or default changed unexpectedly; rolling back.'}
    New-Item -Path $TrialPrefs | Out-Null
    $prefsCreated=$true
    if($addLanguage){New-ItemProperty -LiteralPath $TrialPrefs -Name 'AddedLanguageTag' -Value $addedSlot.LanguageTag -PropertyType String | Out-Null}
    Set-TrialLaunchLinks $launch
    New-Item -Path $TrialArp | Out-Null
    $arpCreated=$true
    $uninstall='"{0}" -NoProfile -STA -ExecutionPolicy Bypass -File "{1}"' -f $Ps64,(Join-Path $TrialRoot 'Uninstall.ps1')
    if($Wizard){$uninstall='"'+(Join-Path $TrialRoot 'UninstallHKStroke.exe')+'"'}
    foreach($entry in @{DisplayName=($TrialDisplay+' (KongStroke)');DisplayVersion='10.5.22';InstallLocation=$TrialRoot;UninstallString=$uninstall}.GetEnumerator()){
        New-ItemProperty -LiteralPath $TrialArp -Name $entry.Key -Value $entry.Value -PropertyType String | Out-Null
    }
    foreach($name in 'NoModify','NoRepair'){New-ItemProperty -LiteralPath $TrialArp -Name $name -Value 1 -PropertyType DWord | Out-Null}
    if($Wizard){
        New-ItemProperty -LiteralPath $TrialArp -Name 'OwnerSid' -Value ([Security.Principal.WindowsIdentity]::GetCurrent().User.Value) -PropertyType String | Out-Null
        New-ItemProperty -LiteralPath $TrialArp -Name 'DisplayIcon' -Value (Join-Path $TrialRoot 'KongStroke.ico') -PropertyType String | Out-Null
    }
    if((Get-ItemPropertyValue -LiteralPath $TrialArp -Name UninstallString) -ne $uninstall){throw 'Uninstaller registration failed readback.'}
    $committed=$true
    Write-Host 'Installed. Select KongStroke from the taskbar input menu. Open its settings from the Start menu.'
} catch {
    $why=$_.Exception.Message
    try {
        $launchFailure=$null
        try{Undo-TrialLaunchLinks $launch}catch{$launchFailure=$_.Exception.Message}
        if($attemptedLanguageWrite){Set-WinUserLanguageList $before -Force}
        if($attemptedRegistration){Run-TrialSetup 'unregister'}
        if($prefsCreated -and (Test-Path -LiteralPath $TrialPrefs)){Remove-TrialPreferences}
        if($arpCreated -and (Test-Path -LiteralPath $TrialArp)){Remove-Item -LiteralPath $TrialArp -Recurse -Force}
        if($started){[void](Remove-TrialFiles)}
        if((Get-InputSignature (Get-WinUserLanguageList)) -ne $signature -or (Get-InputOverride) -ne $defaultBefore){throw 'Original input settings did not verify.'}
        if($launchFailure){throw $launchFailure}
        $rollbackVerified=$true
    } catch {throw "Install failed: $why. Rollback needs attention: $($_.Exception.Message)"}
    throw "Install failed; roll back verified: $why"
} finally {
    Complete-TrialLaunchLinks $launch -Commit:$committed -RollbackVerified:$rollbackVerified
}
} finally {
    try{$maintenance.ReleaseMutex()}finally{$maintenance.Dispose()}
}
