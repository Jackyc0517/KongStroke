param([Parameter(Mandatory=$true)][string]$Installer,[Parameter(Mandatory=$true)][string]$Evidence,[Parameter(Mandatory=$true)][string]$TypingFixture)
$ErrorActionPreference='Stop'
if([Security.Principal.WindowsIdentity]::GetCurrent().Name.Split('\')[-1] -ne 'WDAGUtilityAccount'){throw 'Sandbox only'}
function Check([bool]$ok,[string]$reason){if(!$ok){throw $reason}}
Check (Test-Path -LiteralPath $Installer -PathType Leaf) 'Single-file graphical installer not built'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms,System.Drawing
Add-Type -Namespace WizardQA -Name Native -MemberDefinition '[System.Runtime.InteropServices.DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr hWnd, out RECT rect); [System.Runtime.InteropServices.StructLayout(System.Runtime.InteropServices.LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }'
$exe=[System.IO.Path]::GetFullPath($Installer)
$root=Join-Path $env:ProgramFiles 'HongKongStrokeTrial'
$arp='HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\HongKongStrokeTrial'
$clsid='{2EDC4144-84A4-471B-AFB8-126EB0D4518B}'
$profile='0404:{2EDC4144-84A4-471B-AFB8-126EB0D4518B}{E9CFA3DB-F866-45AC-9399-A5B67D38CEC2}'
$shortcut=Join-Path ([Environment]::GetFolderPath('Programs')) ((-join (0x6E2F,0x7B46,0x8A2D,0x5B9A|ForEach-Object {[char]$_}))+'.lnk')
$startup=Join-Path ([Environment]::GetFolderPath('Startup','DoNotVerify')) 'KongStroke Shortcut Sync.lnk'
$com="HKLM:\SOFTWARE\Classes\CLSID\$clsid"
function Inputs([bool]$ExcludeTrial){
    $langs=Get-WinUserLanguageList
    $rows=@(foreach($l in $langs){[pscustomobject]@{Tag=$l.LanguageTag;Tips=@($l.InputMethodTips|Where-Object {!$ExcludeTrial -or $_ -ne $profile});Handwriting=$l.Handwriting;Spellchecking=$l.Spellchecking}})
    ConvertTo-Json -InputObject $rows -Depth 5 -Compress
}
function DefaultTip {[string](Get-WinDefaultInputMethodOverride).InputMethodTip}
function WaitFor([scriptblock]$Condition,[string]$Reason,[int]$Timeout=20){
    $timer=[Diagnostics.Stopwatch]::StartNew()
    do{$result=& $Condition;if($result){return $result};Start-Sleep -Milliseconds 200}while($timer.Elapsed.TotalSeconds -lt $Timeout)
    throw $Reason
}
function GetWindow([string]$Title){
    $rootElement=[Windows.Automation.AutomationElement]::RootElement
    $condition=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ClassNameProperty,'#32770')
    foreach($item in $rootElement.FindAll([Windows.Automation.TreeScope]::Children,$condition)){
        if(!$item.Current.IsOffscreen -and $item.Current.Name.Trim() -eq $Title){return $item}
    }
}
function FindButton($window,[string]$name){
    $desc=$window.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)
    foreach($e in $desc){if(($e.Current.Name -replace '\(&[A-Z]\)|&','').Trim() -eq $name -and $e.Current.ControlType -eq [Windows.Automation.ControlType]::Button -and $e.Current.IsEnabled -and !$e.Current.IsOffscreen){return $e}}
}
function ClickButton($window,[string]$name){
    $e=WaitFor {FindButton $window $name} "Button '$name' not available" 10
    $e.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function VisibleText($window){
    @($window.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition) | ForEach-Object {if(!$_.Current.IsOffscreen){$_.Current.Name}}) -join "`n"
}
function Shot($window,[string]$name){
    $rect=New-Object 'WizardQA.Native+RECT'
    Check ([WizardQA.Native]::GetWindowRect([IntPtr]$window.Current.NativeWindowHandle,[ref]$rect)) 'Cannot capture wizard bounds'
    $bitmap=[Drawing.Bitmap]::new($rect.Right-$rect.Left,$rect.Bottom-$rect.Top);$g=[Drawing.Graphics]::FromImage($bitmap)
    try{$g.CopyFromScreen($rect.Left,$rect.Top,0,0,$bitmap.Size);$bitmap.Save((Join-Path $Evidence $name),[Drawing.Imaging.ImageFormat]::Png)}finally{$g.Dispose();$bitmap.Dispose()}
}
function Log([string]$text){$text|Add-Content -LiteralPath (Join-Path $Evidence 'wizard-trace.txt')}
$before=Inputs $false;$default=DefaultTip
Check (!(Test-Path $root) -and !(Test-Path $com) -and !(Test-Path $arp) -and !(Test-Path $shortcut) -and !(Test-Path $startup)) 'Trial is already present'
$cancel=Start-Process -FilePath $exe -PassThru
$preview=WaitFor {GetWindow '港筆安裝精靈'} 'No wizard for cancellation test'
ClickButton $preview '取消'
Check ($cancel.WaitForExit(8000)) 'Cancel did not close setup'
Check (!(Test-Path $root) -and !(Test-Path $com) -and !(Test-Path $arp) -and (Inputs $false) -eq $before -and (DefaultTip) -eq $default) 'Cancel changed installation or input state'
$setup=Start-Process -FilePath $exe -PassThru
$w=WaitFor {GetWindow '港筆安裝精靈'} 'No interactive setup wizard'
Shot $w 'welcome.png'
ClickButton $w '下一步'
$null=WaitFor {FindButton $w '開始'} 'No installation confirmation page'
Check ((VisibleText $w) -notmatch 'Win\s*\+\s*Space') 'The ready page still advertises the shortcut'
Shot $w 'ready.png'
ClickButton $w '開始'
$null=WaitFor {FindButton $w '完成'} 'The GUI did not reach successful completion' 55
Check ((VisibleText $w) -notmatch 'Win\s*\+\s*Space') 'The finish page still advertises the shortcut'
Shot $w 'finished.png'
ClickButton $w '完成'
Check ($setup.WaitForExit(8000) -and $setup.ExitCode -eq 0) 'Installer did not exit successfully'
Check ((Test-Path $com) -and (Test-Path $arp) -and (Test-Path $shortcut)) 'Registration, Start menu shortcut or app entry missing'
$iconPath=Join-Path $root 'KongStroke.ico'
Check ((Get-ItemPropertyValue -LiteralPath $arp -Name DisplayName) -eq '港筆 (KongStroke)' -and (Get-ItemPropertyValue -LiteralPath $arp -Name DisplayVersion) -eq '10.5.22') 'App name or version mismatch'
$nativeStatus=& (Join-Path $root 'trial-setup.exe') status
Check ($LASTEXITCODE -eq 0 -and ($nativeStatus -contains 'trial_categories: keyboard=true ui_element=true immersive=true systray=true')) 'TSF compatibility categories or COM interfaces failed readback'
$link=(New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
$launcher=Join-Path $root 'KongStrokeSettings.exe'
Check ((Test-Path -LiteralPath $launcher -PathType Leaf) -and $link.TargetPath -ieq $launcher -and !$link.Arguments -and $link.WorkingDirectory -ieq $root) 'Settings link is not using the console-free launcher'
Check (Test-Path -LiteralPath $startup -PathType Leaf) 'The current user Startup link is missing'
$login=(New-Object -ComObject WScript.Shell).CreateShortcut($startup)
Check ($login.TargetPath -ieq $launcher -and $login.Arguments -ceq '--sync-shortcut' -and $login.WorkingDirectory -ieq $root) 'Startup link must run one-shot sync only'
Check ((Test-Path $iconPath -PathType Leaf) -and $link.IconLocation -eq ($iconPath+',0') -and (Get-ItemPropertyValue -LiteralPath $arp -Name DisplayIcon) -eq $iconPath) 'New icon is not installed or linked'
. (Join-Path $root 'Settings.ps1') -LoadOnly
$settings=New-AppearanceWindow 'Software\HKStrokeTrial' $root
Check ($settings.Glass.IsEnabled -and !$settings.Glass.IsChecked -and $settings.Window.Icon) 'Glass should be available, default off, and new settings icon loaded'
Check ($settings.Material.SelectedIndex -eq 0 -and !$settings.Material.IsEnabled) 'Soft is the default preset; the selector is disabled with glass off'
Check ($settings.Window.FindName('TaskbarIcon') -and $settings.Window.FindName('TaskbarRefreshHint') -and $settings.Window.Icon) 'The brand selector and its refresh hint must be present'
$settings.Window.Close()
Write-Appearance 'Software\HKStrokeTrial' 0 22 0 0 1 1
$glassSettings=Read-Appearance 'Software\HKStrokeTrial'
Check ($glassSettings.Glass -eq 1 -and $glassSettings.GlassMaterial -eq 1) 'Clear preset failed to save'

Check ((Inputs $false).Contains($profile) -and (DefaultTip) -eq $default) 'Trial missing or default input changed'
$without=Inputs $true
$hadChinese=@(($before|ConvertFrom-Json)|Where-Object {$_.Tag -in 'zh-TW','zh-Hant-TW'}).Count -gt 0
if($hadChinese){Check ($without -eq $before) 'Pre-existing language, TIP or preference changed'}
$env:PSModulePath="$env:WINDIR\System32\WindowsPowerShell\v1.0\Modules"
$powershell=Join-Path $env:WINDIR 'System32\WindowsPowerShell\v1.0\powershell.exe'
$sync=Start-Process -FilePath $login.TargetPath -ArgumentList $login.Arguments -PassThru
Check ($sync.WaitForExit(8000) -and $sync.ExitCode -eq 0) 'Startup helper did not complete one-shot sync successfully'
Start-Process -FilePath $shortcut
$settingsProcess=WaitFor {Get-Process -Name powershell -ErrorAction SilentlyContinue | Where-Object {$_.MainWindowTitle -eq '港筆 — 設定'} | Select-Object -First 1} 'Installed Start menu link did not open Settings'
[void]$settingsProcess.CloseMainWindow()
Check ($settingsProcess.WaitForExit(5000)) 'Settings did not close'
for($i=1;$i -le 2;$i++){
    & $powershell -NoProfile -STA -ExecutionPolicy Bypass -File $TypingFixture -TracePath (Join-Path $Evidence "typing-$i.txt") -RequireMove
    if(!$LASTEXITCODE){break}
}
Check ($LASTEXITCODE -eq 0) "Typing fixture failed: $LASTEXITCODE"
Log 'Interactive setup, settings and typing passed'
$value=Get-ItemPropertyValue -LiteralPath $arp -Name UninstallString
$uninstaller=Join-Path $root 'UninstallHKStroke.exe'
Check ($value -eq ('"'+$uninstaller+'"') -and (Test-Path $uninstaller)) 'The registered uninstaller is not a GUI EXE'
$iconLock=[IO.File]::Open($iconPath,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
try {
    $null=Start-Process -FilePath $uninstaller -PassThru
    $u=WaitFor {GetWindow '港筆卸載精靈'} 'No interactive uninstaller'
    Shot $u 'uninstall.png'
    ClickButton $u '卸載'
    $null=WaitFor {FindButton $u '完成'} 'GUI uninstall did not reach successful completion' 55
    Check ((VisibleText $u) -match '請重新啟動電腦') 'Locked-file uninstall must explicitly ask the user to restart'
    $radioType=[Windows.Automation.ControlType]::RadioButton
    $radios=$u.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty,$radioType))
    $now=@($radios | Where-Object {$_.Current.Name.Trim() -eq '立即重新啟動'})
    $later=@($radios | Where-Object {$_.Current.Name.Trim() -eq '稍後重新啟動'})
    Check ($now.Count -eq 1 -and $later.Count -eq 1) 'Uninstall must offer both restart choices'
    $selection=[Windows.Automation.SelectionItemPattern]::Pattern
    Check ($later[0].GetCurrentPattern($selection).Current.IsSelected -and !$now[0].GetCurrentPattern($selection).Current.IsSelected) 'Later must be the safe default'
    Shot $u 'uninstall-finished.png'
    ClickButton $u '完成'
    $null=WaitFor {!(GetWindow '港筆卸載精靈')} 'Uninstall wizard did not close'
    Check (Test-Path -LiteralPath $iconPath) 'Locked icon should remain until Windows can delete it'
} finally {$iconLock.Dispose()}
Check (!(Test-Path $com) -and !(Test-Path $arp) -and !(Test-Path $shortcut) -and !(Test-Path $startup) -and !(Test-Path $launcher) -and !(Test-Path 'HKCU:\Software\HKStrokeTrial')) 'Uninstall left COM, app entry, launcher, links or settings'
Check (!(Test-Path "HKLM:\SOFTWARE\Microsoft\CTF\TIP\$clsid") -and !(Test-Path "HKCU:\SOFTWARE\Microsoft\CTF\TIP\$clsid")) 'Uninstall left the TSF profile'
Check ((Inputs $false) -eq $before -and (DefaultTip) -eq $default) 'Original keyboards were not restored'
$pending=Test-Path $root
if($pending){
    $items=@(Get-ChildItem -LiteralPath $root -Force)
    Check ($items.Count -ge 1 -and !@($items | Where-Object {$_.PSIsContainer -or $_.Name -notin 'hk_stroke_tsf.dll','KongStroke.ico'}).Count) 'Unexpected residue after uninstall'
    $key=[Microsoft.Win32.Registry]::LocalMachine.OpenSubKey('SYSTEM\CurrentControlSet\Control\Session Manager')
    try{$queue=@($key.GetValue('PendingFileRenameOperations') | ForEach-Object {$_ -replace '^\*\d+',''})}finally{$key.Dispose()}
    foreach($item in $items){Check ("\??\$($item.FullName)" -in $queue) 'Locked file was not queued for reboot cleanup'}
    Check ("\??\$root" -in $queue) 'Install folder was not queued for reboot cleanup'
    $reinstall=Start-Process -FilePath $exe -ArgumentList '/S' -PassThru
    Check ($reinstall.WaitForExit(55000) -and $reinstall.ExitCode -eq 3010) 'Setup did not distinguish reboot pending from an installed version'
    Check (!(Test-Path $arp) -and (Test-Path $root) -and (Inputs $false) -eq $before) 'Blocked setup changed state'
}
Check $pending 'Lock fixture did not produce pending cleanup'
[pscustomobject]@{CancelLeavesNoChanges=$true;InteractiveSetup=$true;NoShortcutTip=$true;Typing=$true;Settings=$true;InteractiveUninstall=$true;ExplicitRestartNotice=$true;DefaultUnchanged=$true;OriginalInputListRestored=$true;LockedFilePending=$pending;BlockedRetryReturns3010=$true;InstallerHash=(Get-FileHash $Installer).Hash}|ConvertTo-Json -Compress|Set-Content (Join-Path $Evidence 'wizard-result.json')
