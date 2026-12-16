param([Parameter(Mandatory=$true)][string]$Font,[string]$SettingsPath,[switch]$Live)
$ErrorActionPreference='Stop'
if(!$SettingsPath){$SettingsPath=Join-Path (Split-Path $PSScriptRoot) 'trial/Settings.ps1'}
function Check([bool]$Value,[string]$Message){if(!$Value){throw $Message}}
$root=Join-Path ([IO.Path]::GetTempPath()) ('KongStrokeCheckUi-'+[guid]::NewGuid())
$null=[IO.Directory]::CreateDirectory($root)
$window=$null
try {
    Copy-Item -LiteralPath $Font -Destination (Join-Path $root 'SourceHanSansHC-Regular.otf')
    . $SettingsPath -LoadOnly
    Check ((Get-Command New-AppearanceWindow).Parameters.ContainsKey('BeginUpdate')) 'Missing Settings update-control integration'
    Add-Type -AssemblyName System.Net.Http
    $data=[pscustomobject]@{Checks=0;Browser=0;Url='';Disposals=0;Completion=$null}
    $begin={
        $data.Checks++
        $data.Completion=[Threading.Tasks.TaskCompletionSource[Net.Http.HttpResponseMessage]]::new()
        $client=[pscustomobject]@{State=$data} | Add-Member -MemberType ScriptMethod -Name Dispose -Value {$this.State.Disposals++} -PassThru
        [pscustomobject]@{Client=$client;Task=$data.Completion.Task}
    }.GetNewClosure()
    $go={param($url) $data.Browser++;$data.Url=$url}.GetNewClosure()
    $ui=New-AppearanceWindow -Key ('Software\KongStrokeCheckFixture-'+[guid]::NewGuid()) -AssetDirectory $root -ReadBrand {0} -SaveBrand {} -BeginUpdate $begin -OpenRelease $go -UpdateInstalledVersion '10.5.18'
    $window=$ui.Window
    $check=$window.FindName('CheckUpdate');$open=$window.FindName('OpenRelease');$later=$window.FindName('LaterUpdate');$status=$window.FindName('UpdateStatus')
    Check ($check -and $open -and $later -and $status) 'Missing WPF update controls'
    function Click($Button){$Button.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Button]::ClickEvent,$Button))}
    function AdvanceUi {
        $frame=[Windows.Threading.DispatcherFrame]::new();$timer=[Windows.Threading.DispatcherTimer]::new()
        $timer.Interval=[timespan]::FromMilliseconds(400)
        $timer.Add_Tick({$timer.Stop();$frame.Continue=$false}.GetNewClosure())
        $timer.Start();[Windows.Threading.Dispatcher]::PushFrame($frame)
    }
    function CompleteRequest([int]$Code,[string]$Tag) {
        $message=[Net.Http.HttpResponseMessage]::new([Net.HttpStatusCode]$Code)
        $message.Content=[Net.Http.StringContent]::new(('{"tag_name":"{0}","draft":false,"prerelease":false}' -replace '\{0\}',$Tag))
        $data.Completion.SetResult($message)
        AdvanceUi
    }
    Check ($data.Checks -eq 0 -and $data.Browser -eq 0 -and $open.Visibility -eq 'Collapsed') 'Constructing Settings must not check for updates or open the browser'
    Click $check;Click $check
    Check (!$check.IsEnabled -and $data.Checks -eq 1 -and $data.Browser -eq 0) 'Check button must start one non-blocking request and never open the browser'
    CompleteRequest 200 'v10.5.21'
    Check ($check.IsEnabled -and $data.Browser -eq 0 -and $open.Visibility -eq 'Visible' -and $later.Visibility -eq 'Visible' -and $status.Text.Contains('10.5.21')) 'New release must require a second click'
    Click $open
    Check ($data.Url -ceq 'https://github.com/Jackyc0517/KongStroke/releases/tag/v10.5.21' -and $data.Browser -eq 1) 'Explicit action must open exactly the official release page'
    Click $later
    Check ($open.Visibility -eq 'Collapsed' -and $later.Visibility -eq 'Collapsed') 'Later must dismiss the release offer'
    Click $check;CompleteRequest 200 'v10.5.18';$current=$status.Text
    Check ($check.IsEnabled -and $open.Visibility -eq 'Collapsed' -and $current.Contains('10.5.18')) 'Current release should have status but no link'
    Click $check;CompleteRequest 200 'v10.5.15';$newer=$status.Text
    Check ($check.IsEnabled -and $open.Visibility -eq 'Collapsed' -and $newer.Contains('10.5.15') -and $newer -cne $current) 'Newer local build must distinguish status and avoid downgrade'
    Click $check;CompleteRequest 403 'v999.0.1'
    Check ($check.IsEnabled -and $open.Visibility -eq 'Collapsed' -and $status.Text -cne $newer -and $status.Text -cne $current -and !$status.Text.Contains('999.0.1')) 'Server failure must not become a release or a no-update status'
    Click $check
    $expired=$data.Completion
    $deadline=[Diagnostics.Stopwatch]::StartNew()
    while(!$check.IsEnabled -and $deadline.Elapsed.TotalSeconds -lt 11){AdvanceUi}
    Check ($check.IsEnabled -and $data.Disposals -eq 5 -and $open.Visibility -eq 'Collapsed') 'An unfinished request must expire and re-enable the button'
    $expired.SetCanceled();AdvanceUi
    Check ($open.Visibility -eq 'Collapsed' -and $data.Disposals -eq 5) 'A late request must not revive a dismissed result or dispose twice'
    Click $check;$window.Close();$window=$null
    Check ($data.Checks -eq 6 -and $data.Browser -eq 1 -and $data.Disposals -eq 6) 'Closing must dispose the in-flight request without opening the browser'
    'PASS: native WPF click, duplicate-click guard, all result states, explicit browser handoff, independent timeout and close cleanup; no network or browser in fixture'
    if($Live){
        # This explicit opt-in exercises the default HTTPS transport, but still never opens a browser.
        $window=(New-AppearanceWindow -Key ('Software\KongStrokeCheckFixture-'+[guid]::NewGuid()) -AssetDirectory $root -ReadBrand {0} -SaveBrand {} -OpenRelease $go -UpdateInstalledVersion '0.0.0').Window
        $check=$window.FindName('CheckUpdate');$open=$window.FindName('OpenRelease');$status=$window.FindName('UpdateStatus')
        Click $check
        $watch=[Diagnostics.Stopwatch]::StartNew()
        while(!$check.IsEnabled -and $watch.Elapsed.TotalSeconds -lt 12){AdvanceUi}
        Check ($check.IsEnabled -and $open.Visibility -eq 'Visible' -and $status.Text -match '[0-9]+\.[0-9]+\.[0-9]+' -and $data.Browser -eq 1) 'Live WPF request must report a public release without opening a browser'
        "PASS: native WPF Settings button checked live GitHub release ($($Matches[0])); no browser opened"
    }
}finally{
    if($window){$window.Close()}
    Remove-Item -LiteralPath $root -Recurse -Force
}
