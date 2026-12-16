param([Parameter(Mandatory=$true)][string]$Package,[Parameter(Mandatory=$true)][string]$Evidence)
$ErrorActionPreference='Stop'
if([Security.Principal.WindowsIdentity]::GetCurrent().Name.Split('\')[-1] -ne 'WDAGUtilityAccount'){throw 'Sandbox only'}
function Check([bool]$ok,[string]$what){if(!$ok){throw $what}}
$root=Join-Path $env:ProgramFiles 'HongKongStrokeTrial'
$trial='0404:{2EDC4144-84A4-471B-AFB8-126EB0D4518B}{E9CFA3DB-F866-45AC-9399-A5B67D38CEC2}'
$key='HKLM:\SOFTWARE\Classes\CLSID\{2EDC4144-84A4-471B-AFB8-126EB0D4518B}'
$arp='HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\HongKongStrokeTrial'
$name=-join (0x6E2F,0x7B46,0x8A2D,0x5B9A | ForEach-Object {[char]$_})
$shortcut=Join-Path ([Environment]::GetFolderPath('Programs')) ($name+'.lnk')
function Snapshot {
    $languages=Get-WinUserLanguageList
    $rows=@(foreach($language in $languages){[pscustomobject]@{Language=$language.LanguageTag;Tips=@($language.InputMethodTips | Where-Object {$_ -ne $trial});Handwriting=$language.Handwriting;Spellchecking=$language.Spellchecking}})
    ConvertTo-Json -InputObject $rows -Depth 4 -Compress
}
function Count-Trial {
    $languages=Get-WinUserLanguageList
    @(foreach($language in $languages){foreach($tip in $language.InputMethodTips){if($tip -eq $trial){$tip}}}).Count
}
function Override { [string](Get-WinDefaultInputMethodOverride).InputMethodTip }
$before=Snapshot; $default=Override
Check (!(Test-Path $key) -and !(Test-Path $root) -and !(Test-Path $arp)) 'Trial already present; refusing to overwrite'
$entry=Join-Path $Package 'Install.ps1'
Check (Test-Path -LiteralPath $entry -PathType Leaf) 'No trial installer at package root'
& $entry -NoPrompt
Check (Test-Path $key) 'COM registration not installed'
Check (Test-Path $arp) 'Windows uninstall entry not installed'
Check (Test-Path -LiteralPath $shortcut) 'Settings shortcut missing'
Check ((Count-Trial) -eq 1) 'Exactly one trial TIP missing'
Check ((Override) -eq $default) 'Default input override changed'
if(@(($before | ConvertFrom-Json) | Where-Object {$_.Language -in 'zh-TW','zh-Hant-TW'}).Count){Check ((Snapshot) -eq $before) 'A pre-existing language or keyboard changed during install'}
$expected=Get-FileHash -LiteralPath (Join-Path $Package 'hk_stroke_tsf.dll')
Check ((Get-FileHash -LiteralPath (Join-Path $root 'hk_stroke_tsf.dll')).Hash -eq $expected.Hash) 'Installed DLL differs'
$wsh=New-Object -ComObject WScript.Shell
$launcher=Join-Path $root 'KongStrokeSettings.exe'
$startup=Join-Path ([Environment]::GetFolderPath('Startup','DoNotVerify')) 'KongStroke Shortcut Sync.lnk'
$link=$wsh.CreateShortcut($shortcut)
Check ($link.TargetPath -ieq $launcher -and !$link.Arguments -and $link.WorkingDirectory -ieq $root) 'Settings shortcut target wrong'
Check (Test-Path -LiteralPath $startup -PathType Leaf) 'Login shortcut missing'
$login=$wsh.CreateShortcut($startup)
Check ($login.TargetPath -ieq $launcher -and $login.Arguments -ceq '--sync-shortcut' -and $login.WorkingDirectory -ieq $root) 'Login shortcut command wrong'
$registered=$false
for($i=0;$i -lt 12;$i++){
    $status=& (Join-Path $root 'trial-setup.exe') status
    $registered=$LASTEXITCODE -eq 0 -and "${status}" -match 'com=true profile=true enabled=true'
    if($registered){break}; Start-Sleep -Milliseconds 300
}
Check $registered "TSF verify failed: $status (exit $LASTEXITCODE)"
$pwsh=Join-Path $env:WINDIR 'System32\WindowsPowerShell\v1.0\powershell.exe'
$title=$name.Insert(2,(' '+[char]0x2014+' '))
$existing=@(Get-Process -Name powershell -ErrorAction SilentlyContinue | ForEach-Object Id)
$p=$null
Start-Process -FilePath $shortcut
try {
    for($i=0;$i -lt 32;$i++){
        $p=Get-Process -Name powershell -ErrorAction SilentlyContinue | Where-Object {
            $_.Id -notin $existing -and $_.MainWindowHandle -ne 0 -and $_.MainWindowTitle -ceq $title
        } | Select-Object -First 1
        if($p){break};Start-Sleep -Milliseconds 250
    }
    Check ($null -ne $p) 'Installed Start Menu shortcut did not open a new Settings window'
} finally { if($p -and !$p.HasExited){[void]$p.CloseMainWindow(); if(!$p.WaitForExit(4000)){throw 'Installed settings did not close'}} }
. (Join-Path $root 'Settings.ps1') -LoadOnly
Write-Appearance 'Software\HKStrokeTrial' 2 28 0 1
Check ((Read-Appearance 'Software\HKStrokeTrial').Animation -eq 1) 'Trial preference save wrong path'
if(Test-Path (Join-Path $Package 'TrialTypingFixture.ps1')) {
    for($attempt=1;$attempt -le 2;$attempt++){
        & $pwsh -NoProfile -STA -ExecutionPolicy Bypass -File (Join-Path $Package 'TrialTypingFixture.ps1') -TracePath (Join-Path $Evidence "typing-$attempt.txt") -RequireMove
        if(!$LASTEXITCODE){break}
    }
    Check ($LASTEXITCODE -eq 0) "Installed trial typing fixture exit $LASTEXITCODE"
}
$uninstall=Join-Path $root 'Uninstall.ps1'; & $uninstall -NoPrompt
Check (!(Test-Path $key) -and !(Test-Path $arp) -and !(Test-Path $shortcut) -and !(Test-Path $startup) -and !(Test-Path $launcher) -and !(Test-Path 'HKCU:\Software\HKStrokeTrial')) 'Uninstall left registration, launcher, links or settings'
Check (!(Test-Path 'HKLM:\Software\Microsoft\CTF\TIP\{2EDC4144-84A4-471B-AFB8-126EB0D4518B}') -and !(Test-Path 'HKCU:\Software\Microsoft\CTF\TIP\{2EDC4144-84A4-471B-AFB8-126EB0D4518B}')) 'Uninstall left the TSF profile'
Check ((Count-Trial) -eq 0) 'Trial TIP remains after uninstall'
Check ((Snapshot) -eq $before -and (Override) -eq $default) 'Original keyboard list or default not restored'
$pending=$false
if(Test-Path $root){
    $left=@(Get-ChildItem -LiteralPath $root -Force)
    Check ($left.Count -eq 1 -and $left[0].Name -eq 'hk_stroke_tsf.dll') 'Unexpected installed files remain'
    $rk=[Microsoft.Win32.Registry]::LocalMachine.OpenSubKey('SYSTEM\CurrentControlSet\Control\Session Manager')
    try {$queued=[string[]]$rk.GetValue('PendingFileRenameOperations')} finally {$rk.Dispose()}
    $paths=@($queued | ForEach-Object {$_ -replace '^\*\d+',''})
    $pending="\??\$root\hk_stroke_tsf.dll" -in $paths -and "\??\$root" -in $paths
    Check $pending 'Locked DLL and install folder were not both queued for reboot cleanup'
}
[pscustomobject]@{Verified='install, settings, typing, uninstall'; SavedDefault=$default; InputLanguagesRestored=$true; RebootCleanupQueued=$pending; InstalledDllHash=$expected.Hash} | ConvertTo-Json -Compress | Set-Content -LiteralPath (Join-Path $Evidence 'lifecycle.json')
