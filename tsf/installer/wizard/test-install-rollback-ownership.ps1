param([string]$Worker = (Join-Path $PSScriptRoot '../trial/Install.ps1'))
$ErrorActionPreference='Stop'
$root=Join-Path ([IO.Path]::GetTempPath()) ('KongStrokeInstallFixture-'+[guid]::NewGuid())
$null=[IO.Directory]::CreateDirectory($root)
try {
    Copy-Item -LiteralPath $Worker -Destination (Join-Path $root 'Install.ps1')
    $common=@'
$TrialRoot=Join-Path $PSScriptRoot "$FixtureCase-app"
$TrialPrefs=Join-Path $PSScriptRoot "$FixtureCase-prefs"
$TrialArp=Join-Path $PSScriptRoot "$FixtureCase-arp"
$TrialCom=Join-Path $PSScriptRoot "$FixtureCase-com"
$TrialClsid='{00000000-0000-0000-0000-000000000000}'
$TrialFiles=@()
$TraditionalSlots=@()
function Enter-TrialAdmin { return $true }
function Assert-TrialDesktopOwner {}
function Enter-TrialMaintenance {
    if($FixtureCase -eq 'busy'){throw 'Fixture maintenance already running'}
    $m=[Threading.Mutex]::new($false)
    if(!$m.WaitOne(0)){throw 'Fixture mutex problem'}
    return $m
}
function Test-TrialRebootPending { return $FixtureCase -eq 'queued' }
function New-TrialLaunchTransaction {}
function Undo-TrialLaunchLinks {}
function Complete-TrialLaunchLinks { param($Links,[switch]$Commit,[switch]$RollbackVerified) }
function Get-WinUserLanguageList {return @()}
function Get-InputOverride {return 'fixture-language'}
function Get-InputSignature {return 'fixture-input'}
function New-Item {
    param([string]$ItemType,[string]$Path)
    if($Path -ne $TrialRoot){throw 'Unexpected fixture creation'}
    # Model a directory creation refusal after another installer left its state.
    $null=[IO.Directory]::CreateDirectory($TrialRoot)
    [IO.File]::WriteAllText($TrialPrefs,'foreign-learning-counts')
    [IO.File]::WriteAllText($TrialArp,'foreign-uninstall-record')
    throw 'Simulated directory creation refusal'
}
function Remove-TrialPreferences { [IO.File]::Delete($TrialPrefs) }
function Remove-TrialFiles {throw 'Must not remove a directory this worker did not create'}
'@
    [IO.File]::WriteAllText((Join-Path $root 'TrialCommon.ps1'),$common)
    $install=Join-Path $root 'Install.ps1'
    $FixtureCase='race'
    $failure=$null
    try{& $install -NoPrompt}catch{$failure=$_.Exception.Message}
    if($failure -notmatch 'Simulated directory creation refusal'){throw "Unexpected race fixture result: $failure"}
    foreach($item in @(@('race-prefs','foreign-learning-counts'),@('race-arp','foreign-uninstall-record'))){
        $p=Join-Path $root $item[0]
        if(!(Test-Path -LiteralPath $p -PathType Leaf) -or [IO.File]::ReadAllText($p) -cne $item[1]){throw "Rollback changed an unowned record: $($item[0])"}
    }
    'PASS: refused directory creation preserves foreign preferences and uninstall record'
    $FixtureCase='busy'
    $failure=$null
    try{& $install -NoPrompt}catch{$failure=$_.Exception.Message}
    if($failure -ne 'Fixture maintenance already running' -or (Test-Path -LiteralPath (Join-Path $root 'busy-app'))){throw "Busy maintenance was not rejected before mutation: $failure"}
    'PASS: busy maintenance rejects the install before any mutation'
    $FixtureCase='queued'
    & $install -NoPrompt -Wizard
    if($LASTEXITCODE -ne 3010 -or (Test-Path -LiteralPath (Join-Path $root 'queued-app'))){throw 'Queued cleanup must stop install even when the directory no longer exists'}
    'PASS: queued cleanup prevents recreating the directory before reboot'
} finally {
    Remove-Item -LiteralPath $root -Recurse -Force
}
