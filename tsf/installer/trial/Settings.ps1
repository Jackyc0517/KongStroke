[CmdletBinding()]
param([switch]$LoadOnly,[string]$SupportDirectory)
$ErrorActionPreference='Stop'
# Resolve this in the script body: Windows PowerShell -File does not always
# populate $PSScriptRoot when evaluating parameter defaults.
if([string]::IsNullOrWhiteSpace($SupportDirectory)){$SupportDirectory=$PSScriptRoot}
Add-Type -AssemblyName PresentationFramework
. ([scriptblock]::Create([IO.File]::ReadAllText((Join-Path $SupportDirectory 'ProfileIcon.ps1'))))

function Read-Appearance([string]$Key) {
    $r=[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($Key)
    $theme=0; $size=22; $style=0; $animation=0; $glass=0; $material=0; $strokeLayout=0; $modeShortcut=0; $learn=1
    if($null -ne $r){
        try {
            $v=$r.GetValue('Appearance'); if($v -is [int] -and $v -in 0,1,2){$theme=$v}
            $v=$r.GetValue('FontSize'); if($v -is [int] -and $v -ge 16 -and $v -le 32){$size=$v}
            $v=$r.GetValue('Style'); if($v -is [int] -and $v -eq 1){$style=1}
            $v=$r.GetValue('Animation'); if($v -is [int] -and $v -in 0,1,2){$animation=$v}
            $v=$r.GetValue('Glass'); if($v -is [int] -and $v -eq 1){$glass=1}
            $v=$r.GetValue('GlassMaterial'); if($v -is [int] -and $v -eq 1){$material=1}
            $v=$r.GetValue('StrokeLayout'); if($v -is [int] -and $v -eq 1){$strokeLayout=1}
            $v=$r.GetValue('ModeShortcut'); if($v -is [int] -and $v -in 1,2,3){$modeShortcut=$v}
            $v=$r.GetValue('LearnCommonCharacters',1); $learn=[int]($v -is [int] -and $v -eq 1)

        } finally {$r.Dispose()}
    }
    [pscustomobject]@{Theme=$theme;Size=$size;Style=$style;Animation=$animation;Glass=$glass;GlassMaterial=$material;StrokeLayout=$strokeLayout;ModeShortcut=$modeShortcut;LearnCommonCharacters=$learn}
}
function Write-Appearance([string]$Key,[ValidateRange(0,2)][int]$Theme,[ValidateRange(16,32)][int]$Size,[ValidateRange(0,1)][int]$Style,[ValidateRange(0,2)][int]$Animation=0,[ValidateRange(0,1)][int]$Glass=0,[ValidateRange(0,1)][int]$Material=0,[ValidateRange(0,1)][int]$StrokeLayout=0,[ValidateRange(0,3)][int]$ModeShortcut=0,[ValidateRange(0,1)][int]$LearnCommonCharacters=1) {
    $r=[Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($Key)
    try {
        foreach($entry in @{Appearance=$Theme;FontSize=$Size;Style=$Style;Animation=$Animation;Glass=$Glass;GlassMaterial=$Material;StrokeLayout=$StrokeLayout;ModeShortcut=$ModeShortcut;LearnCommonCharacters=$LearnCommonCharacters}.GetEnumerator()){
            $r.SetValue($entry.Key,$entry.Value,[Microsoft.Win32.RegistryValueKind]::DWord)
            if($r.GetValue($entry.Key) -ne $entry.Value){throw 'Appearance readback failed'}
        }
    } finally {$r.Dispose()}
}
function Test-InstalledShortcutContext([string]$Key,[string]$ScriptDirectory) {
    if($Key -ine 'Software\HKStrokeTrial'){return $false}
    $programFiles=[Environment]::GetFolderPath('ProgramFiles')
    if(!$programFiles -or $ScriptDirectory -ine (Join-Path $programFiles 'HongKongStrokeTrial')){return $false}
    $arp=[Microsoft.Win32.Registry]::LocalMachine.OpenSubKey('SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\HongKongStrokeTrial')
    if(!$arp){return $false}
    try{return ($arp.GetValue('InstallLocation') -ieq $ScriptDirectory)}finally{$arp.Dispose()}
}
function Invoke-InstalledShortcutSync([string]$Key,[string]$ScriptDirectory) {
    if(!(Test-InstalledShortcutContext $Key $ScriptDirectory)){return}
    $helper=Join-Path $ScriptDirectory 'KongStrokeSettings.exe'
    $process=Start-Process -FilePath $helper -ArgumentList '--sync-shortcut' -Wait -PassThru -ErrorAction Stop
    try{if($process.ExitCode -ne 0){throw "Shortcut synchronization failed (exit $($process.ExitCode))."}}
    finally{$process.Dispose()}
}
function Read-KongStrokeInstalledVersion([string]$Directory) {
    $base=[Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine','Registry64')
    try {
        $app=$base.OpenSubKey('SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\HongKongStrokeTrial')
        if(!$app){return}
        try {
            if($app.GetValue('InstallLocation') -ieq $Directory){
                $value=$app.GetValue('DisplayVersion')
                if($value -is [string] -and $value -cmatch '\A(?:0|[1-9][0-9]{0,5})(?:\.(?:0|[1-9][0-9]{0,5})){2}\z'){return $value}
            }
        }finally{$app.Dispose()}
    }finally{$base.Dispose()}
}
function Resolve-KongStrokeRelease([string]$Installed,[string]$Json) {
    $pattern='(?:0|[1-9][0-9]{0,5})(?:\.(?:0|[1-9][0-9]{0,5})){2}'
    if($Installed -cnotmatch "\A$pattern\z" -or !$Json.TrimStart().StartsWith('{')){throw 'Invalid installed version or release response.'}
    $data=ConvertFrom-Json -InputObject $Json -ErrorAction Stop
    $tag=$data.tag_name
    if($tag -isnot [string] -or $tag -cnotmatch "\Av$pattern\z" -or $data.draft -isnot [bool] -or $data.draft -or $data.prerelease -isnot [bool] -or $data.prerelease){throw 'Not an official stable KongStroke release.'}
    $remote=$tag.Substring(1)
    $cmp=([version]$remote).CompareTo([version]$Installed)
    $state=if($cmp -gt 0){'Available'}elseif($cmp -eq 0){'Current'}else{'LocalNewer'}
    # Ignore every URL in the response; only the locally validated tag enters this URL.
    $url=if($cmp -gt 0){'https://github.com/Jackyc0517/KongStroke/releases/tag/'+$tag}
    [pscustomobject]@{State=$state;Latest=$remote;Url=$url}
}
function Start-KongStrokeUpdateRequest {
    Add-Type -AssemblyName System.Net.Http
    $handler=[Net.Http.HttpClientHandler]::new()
    $handler.AllowAutoRedirect=$false
    $handler.UseCookies=$false
    $handler.UseDefaultCredentials=$false
    # Do not inherit a Windows proxy that could authenticate as the user.
    $handler.UseProxy=$false
    $client=[Net.Http.HttpClient]::new($handler,$true)
    try {
        $client.Timeout=[timespan]::FromSeconds(8)
        $client.MaxResponseContentBufferSize=262144
        $client.DefaultRequestHeaders.UserAgent.ParseAdd('KongStroke-UpdateCheck')
        $client.DefaultRequestHeaders.Accept.ParseAdd('application/vnd.github+json')
        $client.DefaultRequestHeaders.Add('X-GitHub-Api-Version','2022-11-28')
        $task=$client.GetAsync('https://api.github.com/repos/Jackyc0517/KongStroke/releases/latest')
        [pscustomobject]@{Client=$client;Task=$task}
    }catch{$client.Dispose();throw}
}
function Receive-KongStrokeUpdate($Task,[string]$Installed) {
    $response=$Task.GetAwaiter().GetResult()
    try {
        if([int]$response.StatusCode -ne 200){throw 'GitHub update check failed.'}
        Resolve-KongStrokeRelease $Installed ($response.Content.ReadAsStringAsync().GetAwaiter().GetResult())
    }finally{$response.Dispose()}
}
function Clear-CommonCharacterData([string]$Key) {
    $mutex=[Threading.Mutex]::new($false,'Local\KongStroke.CommonChars.V1'); $held=$false
    try{
        try{$held=$mutex.WaitOne(1500)}catch [Threading.AbandonedMutexException]{$held=$true}
        if(!$held){throw 'Learning preferences are busy.'}
        $r=[Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($Key)
        try{
            $r.SetValue('LearnCommonCharacters',0,[Microsoft.Win32.RegistryValueKind]::DWord)
            if($r.GetValue('LearnCommonCharacters') -ne 0){throw 'Learning preference did not verify.'}
            $r.DeleteSubKeyTree('CommonCharacterCountsV1',$false)
            $check=$r.OpenSubKey('CommonCharacterCountsV1'); if($check){$check.Dispose(); throw 'Learning data was not cleared.'}
        }finally{$r.Dispose()}
    }finally{if($held){$mutex.ReleaseMutex()};$mutex.Dispose()}
}
function Export-AppearancePreview([Windows.Window]$Window,[string]$Destination) {
    $Window.UpdateLayout()
    $target=$Window.Content
    $bitmap=[Windows.Media.Imaging.RenderTargetBitmap]::new([int][Math]::Ceiling($target.ActualWidth),[int][Math]::Ceiling($target.ActualHeight),96,96,[Windows.Media.PixelFormats]::Pbgra32)
    $bitmap.Render($target)
    $encoder=[Windows.Media.Imaging.PngBitmapEncoder]::new()
    $encoder.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
    $stream=[IO.File]::Open($Destination,[IO.FileMode]::CreateNew)
    try{$encoder.Save($stream)}finally{$stream.Dispose()}
}
function Connect-KongStrokeUpdateControls($Window,[string]$Installed,[scriptblock]$BeginUpdate,[scriptblock]$OpenRelease) {
    if(!$BeginUpdate){$BeginUpdate=${function:Start-KongStrokeUpdateRequest}}
    if(!$OpenRelease){$OpenRelease={param([string]$Url) Start-Process -FilePath $Url -ErrorAction Stop}}
    $receive=${function:Receive-KongStrokeUpdate}
    $check=$Window.FindName('CheckUpdate');$open=$Window.FindName('OpenRelease');$later=$Window.FindName('LaterUpdate')
    $status=$Window.FindName('UpdateStatus')
    $Window.FindName('InstalledVersion').Text=if($Installed){"目前版本 $Installed"}else{'未能確認目前版本'}
    $idle='只會喺你撳掣嗰陣連 GitHub 檢查。'
    $failed='暫時無法檢查更新。請檢查連線後再試。'
    $status.Text=$idle
    $state=[pscustomobject]@{Request=$null;Url=$null}
    # Check completion on the UI dispatcher; never wait for a pending network task on it.
    $timer=[Windows.Threading.DispatcherTimer]::new()
    $timer.Interval=[timespan]::FromMilliseconds(100)
    $deadline=[Diagnostics.Stopwatch]::new()
    $dismiss={
        $state.Url=$null;$open.Visibility='Collapsed';$later.Visibility='Collapsed'
    }.GetNewClosure()
    $discard={
        param($Request)
        $Request.Client.Dispose()
        if($Request.Task.Status -eq 'RanToCompletion'){$Request.Task.GetAwaiter().GetResult().Dispose()}
    }.GetNewClosure()
    $timer.Add_Tick({
        $request=$state.Request
        if(!$request){return}
        if(!$request.Task.IsCompleted){
            # DNS can outlast HttpClient.Timeout on Windows. End the UI wait separately.
            if($deadline.Elapsed.TotalSeconds -lt 8){return}
            $timer.Stop();$state.Request=$null
            $status.Text='檢查更新逾時，請稍後再試。';$check.IsEnabled=$true
            & $discard $request
            return
        }
        $timer.Stop();$state.Request=$null
        try {
            $result=& $receive $request.Task $Installed
            switch($result.State){
                'Current' {$status.Text="你已使用最新版本（$($result.Latest)）。"}
                'LocalNewer' {$status.Text="你嘅版本比公開版（$($result.Latest)）新，唔使降級。"}
                'Available' {
                    $status.Text="有新版：$($result.Latest)。"
                    $state.Url=$result.Url;$open.Visibility='Visible';$later.Visibility='Visible'
                }
            }
        }catch{$status.Text=$failed}
        finally{$request.Client.Dispose();$check.IsEnabled=$true}
    }.GetNewClosure())
    $check.Add_Click({
        if($state.Request){return}
        & $dismiss
        if(!$Installed){$status.Text='未能確認目前版本，暫時無法檢查更新。';return}
        $status.Text='正在檢查更新…';$check.IsEnabled=$false
        $deadline.Restart()
        try{$state.Request=& $BeginUpdate;$timer.Start()}
        catch{$status.Text=$failed;$check.IsEnabled=$true}
    }.GetNewClosure())
    $open.Add_Click({
        if($state.Url){
            try{& $OpenRelease $state.Url}catch{$status.Text='未能開啟 GitHub，請稍後再試。'}
        }
    }.GetNewClosure())
    $later.Add_Click({& $dismiss;$status.Text=$idle}.GetNewClosure())
    $Window.Add_Closed({
        $timer.Stop()
        $request=$state.Request;$state.Request=$null;$state.Url=$null
        if($request){& $discard $request}
    }.GetNewClosure())
}
function New-AppearanceWindow([string]$Key,[string]$AssetDirectory,[scriptblock]$ReadBrand,[scriptblock]$SaveBrand,
    [scriptblock]$BeginUpdate,[scriptblock]$OpenRelease,[string]$UpdateInstalledVersion) {
    if(!$UpdateInstalledVersion){
        try{$UpdateInstalledVersion=Read-KongStrokeInstalledVersion $AssetDirectory}
        catch{$UpdateInstalledVersion=''} # Missing version metadata must not stop Settings from opening.
    }
    $file=Join-Path $AssetDirectory 'SourceHanSansHC-Regular.otf'
    if(!(Test-Path -LiteralPath $file -PathType Leaf)){throw 'SourceHanSansHC-Regular.otf missing'}
    $uri=[uri]::new($file)
    $family=[Windows.Media.FontFamily]::new($uri,'./#Source Han Sans HC')
    $typeface=[Windows.Media.Typeface]::new($family,[Windows.FontStyles]::Normal,[Windows.FontWeights]::Normal,[Windows.FontStretches]::Normal)
    $face=$null
    if(!$typeface.TryGetGlyphTypeface([ref]$face) -or $face.FamilyNames.Values -notcontains 'Source Han Sans HC' -or !$face.CharacterToGlyphMap.ContainsKey(131209)){throw 'Preview could not load private Source Han Sans HC'}
    $current=Read-Appearance $Key
    if(!$ReadBrand){$ReadBrand=${function:Use-InstalledBrand}}
    if(!$SaveBrand){
        $writer=${function:Save-InstalledBrand}
        $parts=foreach($n in @('Get-ProfileBrand','Set-ProfileBrand','Use-InstalledBrand')){
            $def=(Get-Command -Name $n -CommandType Function).ScriptBlock.ToString(); "function $n {`n$def`n}"
        }
        $definitions=$parts -join "`n"
        $SaveBrand={param([int]$Style) & $writer $Style $definitions $ReadBrand}.GetNewClosure()
    }
    $brandAvailable=$true
    try{$initialBrand=& $ReadBrand}catch{$brandAvailable=$false;$initialBrand=0}
    if($initialBrand -notin 0,1,2){$brandAvailable=$false;$initialBrand=0}
    $window=[Windows.Markup.XamlReader]::Parse(@'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml" Title="港筆 — 設定" Width="552" SizeToContent="Height" MaxHeight="{Binding Source={x:Static SystemParameters.WorkArea}, Path=Height}" ResizeMode="NoResize" WindowStartupLocation="CenterScreen" FontFamily="Microsoft JhengHei UI" FontSize="14" Background="#FFF7F8FA" UseLayoutRounding="True" TextOptions.TextFormattingMode="Display">
  <Window.Resources>
    <Style TargetType="TextBlock"><Setter Property="Foreground" Value="#FF232934"/></Style>
    <Style TargetType="ComboBox"><Setter Property="Height" Value="32"/><Setter Property="VerticalContentAlignment" Value="Center"/><Setter Property="Padding" Value="7,2"/></Style>
    <Style TargetType="Button"><Setter Property="Height" Value="34"/><Setter Property="MinWidth" Value="76"/><Setter Property="Padding" Value="11,3"/></Style>
  </Window.Resources>
  <ScrollViewer VerticalScrollBarVisibility="Auto" HorizontalScrollBarVisibility="Disabled">
  <StackPanel Margin="26,16,26,16">
    <StackPanel Orientation="Horizontal">
      <Image x:Name="BrandLogo" Width="26" Height="26" Margin="0,0,7,0"/>
      <TextBlock Text="港筆  /  KongStroke" FontSize="12" Foreground="#FF435570" VerticalAlignment="Center"/>
    </StackPanel>
    <TextBlock Text="輸入及外觀" FontSize="26" FontWeight="SemiBold" Margin="0,3,0,4"/>
    <Border Background="#FFFFFFFF" BorderBrush="#FFE0E3E8" BorderThickness="1" CornerRadius="12" Padding="16,10" Margin="0,8,0,0">
      <Grid>
        <Grid.ColumnDefinitions><ColumnDefinition Width="142"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
        <Grid.RowDefinitions><RowDefinition Height="38"/><RowDefinition Height="38"/><RowDefinition Height="Auto"/><RowDefinition Height="42"/><RowDefinition Height="Auto"/><RowDefinition Height="42"/><RowDefinition Height="Auto"/><RowDefinition Height="Auto"/></Grid.RowDefinitions>
        <TextBlock Text="筆劃鍵位" VerticalAlignment="Center"/>
        <ComboBox x:Name="InputLayout" Grid.Column="1" AutomationProperties.Name="筆劃鍵位">
          <ComboBoxItem Content="UIOJKL（標準）"/><ComboBoxItem Content="JKLUIO（上下兩行反轉）"/>
        </ComboBox>
        <TextBlock Text="中英文切換鍵" Grid.Row="1" VerticalAlignment="Center"/>
        <ComboBox x:Name="ModeShortcut" Grid.Row="1" Grid.Column="1" AutomationProperties.Name="中英文切換鍵">
          <ComboBoxItem Content="關閉"/><ComboBoxItem Content="左 Shift（單撳）"/><ComboBoxItem Content="右 Shift（單撳）"/><ComboBoxItem Content="左 Alt + 反引號（`）"/>
        </ComboBox>
        <TextBlock x:Name="LayoutHelp" Grid.Row="2" Grid.ColumnSpan="2" FontSize="12" Foreground="#FF515969" TextWrapping="Wrap" Margin="0,3,0,0"/>
        <TextBlock Text="工作列港筆圖示" Grid.Row="3" VerticalAlignment="Center"/>
        <Grid Grid.Row="3" Grid.Column="1">
          <Grid.ColumnDefinitions><ColumnDefinition Width="*"/><ColumnDefinition Width="Auto"/></Grid.ColumnDefinitions>
          <ComboBox x:Name="TaskbarIcon" AutomationProperties.Name="工作列港筆圖示"><ComboBoxItem Content="深藍鍵帽（原有圖示）"/><ComboBoxItem Content="筆（單字）"/><ComboBoxItem Content="淺色鍵帽"/></ComboBox>
          <Border Grid.Column="1" Width="46" Height="28" Margin="8,0,0,0" Background="#FFEAF1FC" CornerRadius="6"><StackPanel Orientation="Horizontal" HorizontalAlignment="Center" VerticalAlignment="Center"><Image x:Name="TaskbarPreviewBrand" Width="15" Height="15"/><TextBlock x:Name="TaskbarPreview" FontSize="13" Foreground="#FF234E80"/><TextBlock x:Name="ModeExample" Text="中" Margin="5,0,0,0" FontSize="13"/></StackPanel></Border>
        </Grid>
        <TextBlock x:Name="TaskbarRefreshHint" Grid.Row="4" Grid.ColumnSpan="2" Margin="0,2,0,8" FontSize="12" Foreground="#FF515969" TextWrapping="Wrap" Text="只更改港筆標誌，「中／英」模式不受影響。儲存後如仍顯示舊圖示，請先切換到另一個輸入法再切回港筆；如仍未更新，請登出 Windows 再登入，無需重新啟動電腦。"/>
        <TextBlock Text="常用字學習" Grid.Row="5" VerticalAlignment="Center"/>
        <Grid Grid.Row="5" Grid.Column="1">
          <Grid.ColumnDefinitions><ColumnDefinition Width="*"/><ColumnDefinition Width="Auto"/></Grid.ColumnDefinitions>
          <CheckBox x:Name="Learn" Content="依照選字次數排序" VerticalAlignment="Center" AutomationProperties.Name="常用字學習：依照選字次數排序"/>
          <Button x:Name="ClearLearning" Grid.Column="1" Content="清除字頻" Margin="8,0,0,0" AutomationProperties.Name="清除字頻"/>
        </Grid>
        <TextBlock Grid.Row="6" Grid.ColumnSpan="2" Margin="0,4,0,0" FontSize="12" Foreground="#FF515969" TextWrapping="Wrap" Text="取消勾選只會停止統計並保留已記錄的字頻；「清除字頻」會刪除統計並同時停用學習。還原外觀預設不會改動這個選擇。"/>
        <TextBlock Grid.Row="7" Grid.ColumnSpan="2" FontSize="12" Foreground="#FF515969" TextWrapping="Wrap" Text="打頭幾筆選字都可以學；全碼候選仍然優先。只在本機儲存已上屏單字及總次數，不記句子或按鍵，不上傳。"/>
      </Grid>
    </Border>
    <Border Background="#FFFFFFFF" BorderBrush="#FFE0E3E8" BorderThickness="1" CornerRadius="12" Margin="0,16,0,12" Padding="16">
      <StackPanel>
        <TextBlock Text="即時預覽" FontWeight="SemiBold" FontSize="13" Margin="0,0,0,9"/>
        <Grid Height="77" Background="#FFF1F3F6" ClipToBounds="True">
          <Grid x:Name="GlassScene" Visibility="Collapsed" IsHitTestVisible="False" Margin="-16">
            <Grid.Effect><BlurEffect Radius="20"/></Grid.Effect>
            <Grid.Background>
              <LinearGradientBrush StartPoint="0,0.7" EndPoint="1,0.25">
                <GradientStop Color="#FF6A9DDA" Offset="0.35"/>
                <GradientStop Color="#FFF2BEB0" Offset="0.35"/>
                <GradientStop Color="#FFF2BEB0" Offset="0.68"/>
                <GradientStop Color="#FF8ABDAF" Offset="0.68"/>
              </LinearGradientBrush>
            </Grid.Background>
          </Grid>
          <Border x:Name="Preview" HorizontalAlignment="Center" VerticalAlignment="Center" Padding="2" BorderThickness="1" CornerRadius="12" ClipToBounds="True">
            <StackPanel>
              <TextBlock x:Name="Preedit" Visibility="Collapsed" Margin="9,2,8,5" Text="丨乛一丨                         1 / 2" FontSize="11"/>
              <StackPanel x:Name="Candidates" Orientation="Horizontal"/>
            </StackPanel>
          </Border>
        </Grid>
      </StackPanel>
    </Border>
    <Border Background="#FFFFFFFF" BorderBrush="#FFE0E3E8" BorderThickness="1" CornerRadius="12" Padding="16">
      <Grid>
        <Grid.ColumnDefinitions><ColumnDefinition Width="142"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
        <Grid.RowDefinitions><RowDefinition Height="42"/><RowDefinition Height="42"/><RowDefinition Height="42"/><RowDefinition Height="42"/><RowDefinition Height="Auto"/></Grid.RowDefinitions>
        <TextBlock Text="候選列大小" VerticalAlignment="Center"/>
        <ComboBox x:Name="Size" Grid.Column="1" AutomationProperties.Name="候選列大小">
          <ComboBoxItem Content="細" Tag="18"/><ComboBoxItem Content="標準" Tag="22"/><ComboBoxItem Content="大" Tag="28"/>
        </ComboBox>
        <TextBlock Text="主題" Grid.Row="1" VerticalAlignment="Center"/>
        <ComboBox x:Name="Theme" Grid.Row="1" Grid.Column="1" AutomationProperties.Name="主題">
          <ComboBoxItem Content="跟隨 Windows"/><ComboBoxItem Content="淺色"/><ComboBoxItem Content="深色"/>
        </ComboBox>
        <TextBlock Text="版面" Grid.Row="2" VerticalAlignment="Center"/>
        <ComboBox x:Name="LayoutChoice" Grid.Row="2" Grid.Column="1" AutomationProperties.Name="候選列版面">
          <ComboBoxItem Content="簡潔單列"/><ComboBoxItem Content="顯示筆劃及頁碼"/>
        </ComboBox>
        <TextBlock Text="候選列動畫" Grid.Row="3" VerticalAlignment="Center"/>
        <Grid Grid.Row="3" Grid.Column="1">
          <Grid.ColumnDefinitions><ColumnDefinition Width="*"/><ColumnDefinition Width="Auto"/></Grid.ColumnDefinitions>
          <ComboBox x:Name="AnimationChoice" AutomationProperties.Name="候選列動畫">
            <ComboBoxItem Content="淡入淡出"/><ComboBoxItem Content="彈入彈出"/><ComboBoxItem Content="關閉"/>
          </ComboBox>
          <Button x:Name="Play" Grid.Column="1" Content="試播" Margin="8,0,0,0"/>
        </Grid>
        <TextBlock Text="背景" Grid.Row="4" Margin="0,7,0,0"/>
        <StackPanel Grid.Row="4" Grid.Column="1" Margin="0,7,0,0">
          <CheckBox x:Name="Glass" Content="啟用毛玻璃"/>
          <ComboBox x:Name="GlassMaterial" Margin="0,6,0,2" AutomationProperties.Name="毛玻璃材質">
            <ComboBoxItem Content="柔霧（較易睇字）"/><ComboBoxItem Content="通透（露出更多背景）"/>
          </ComboBox>
          <TextBlock Text="上方以色塊模擬磨砂；實際候選列由 Windows 合成，不支援時用實色。" FontSize="11" Foreground="#FF515969" TextWrapping="Wrap" Margin="0,5,0,0"/>
        </StackPanel>
      </Grid>
    </Border>
    <Border BorderBrush="#FFD9E0E9" BorderThickness="0,1,0,0" Margin="0,12,0,0" Padding="0,10,0,0">
      <StackPanel>
        <Grid>
          <Grid.ColumnDefinitions><ColumnDefinition Width="*"/><ColumnDefinition Width="Auto"/></Grid.ColumnDefinitions>
          <TextBlock x:Name="InstalledVersion" FontWeight="SemiBold" VerticalAlignment="Center"/>
          <Button x:Name="CheckUpdate" Grid.Column="1" Content="檢查更新" ToolTip="手動連接 GitHub 檢查公開版本，不會下載或安裝。"/>
        </Grid>
        <TextBlock x:Name="UpdateStatus" FontSize="12" Foreground="#FF515969" TextWrapping="Wrap" Margin="0,5,0,0"/>
        <StackPanel Orientation="Horizontal" HorizontalAlignment="Right" Margin="0,4,0,0">
          <Button x:Name="LaterUpdate" Content="稍後" Visibility="Collapsed" Margin="0,0,8,0"/>
          <Button x:Name="OpenRelease" Content="前往 GitHub 下載" Visibility="Collapsed"/>
        </StackPanel>
      </StackPanel>
    </Border>
    <TextBlock x:Name="Status" Text="儲存後，下次顯示候選列就會套用。" Foreground="#FF515969" FontSize="12" Margin="0,12,0,10" TextWrapping="Wrap"/>
    <Grid>
      <Button x:Name="Reset" HorizontalAlignment="Left" Content="還原預設"/>
      <StackPanel Orientation="Horizontal" HorizontalAlignment="Right">
        <Button x:Name="Cancel" Content="取消" IsCancel="True" Margin="0,0,8,0"/>
        <Button x:Name="Save" Content="儲存" IsDefault="True" Background="#FFDBEAFE" Foreground="#FF15386A" FontWeight="SemiBold"/>
      </StackPanel>
    </Grid>
  </StackPanel>
  </ScrollViewer>
</Window>
'@)
    Connect-KongStrokeUpdateControls $window $UpdateInstalledVersion $BeginUpdate $OpenRelease
    $iconFile=Join-Path $AssetDirectory 'KongStroke.ico'
    if(Test-Path -LiteralPath $iconFile -PathType Leaf){
        $stream=[IO.MemoryStream]::new([IO.File]::ReadAllBytes($iconFile))
        try{
            $decoder=[Windows.Media.Imaging.IconBitmapDecoder]::new($stream,[Windows.Media.Imaging.BitmapCreateOptions]::None,[Windows.Media.Imaging.BitmapCacheOption]::OnLoad)
            $frame=$decoder.Frames | Where-Object PixelWidth -eq 32 | Select-Object -First 1
            if(!$frame){$frame=$decoder.Frames[0]}
            $frame.Freeze()
            $window.Icon=$frame
            $window.FindName('BrandLogo').Source=$frame
        }finally{$stream.Dispose()}
    }
    $sizeChoice=$window.FindName('Size');$themeChoice=$window.FindName('Theme');$layoutChoice=$window.FindName('LayoutChoice')
    $preview=$window.FindName('Preview');$row=$window.FindName('Candidates');$preedit=$window.FindName('Preedit');$status=$window.FindName('Status')
    $glassScene=$window.FindName('GlassScene')
    $material=$window.FindName('GlassMaterial')
    $inputLayout=$window.FindName('InputLayout');$modeShortcut=$window.FindName('ModeShortcut');$layoutHelp=$window.FindName('LayoutHelp')
    $inputLayout.SelectedIndex=$current.StrokeLayout;$modeShortcut.SelectedIndex=$current.ModeShortcut
    $taskbarIcon=$window.FindName('TaskbarIcon');$taskbarPreview=$window.FindName('TaskbarPreview')
    $learn=$window.FindName('Learn');$clearLearning=$window.FindName('ClearLearning')
    $taskbarPreview.FontFamily=$family
    $previewBrand=$window.FindName('TaskbarPreviewBrand');$originalBrand=$window.Icon
    $lightFile=Join-Path $AssetDirectory 'ProfileLight.ico'
    $lightBrand=$null
    if(Test-Path -LiteralPath $lightFile -PathType Leaf){
        $stream=[IO.MemoryStream]::new([IO.File]::ReadAllBytes($lightFile))
        try{
            $decoder=[Windows.Media.Imaging.IconBitmapDecoder]::new($stream,[Windows.Media.Imaging.BitmapCreateOptions]::None,[Windows.Media.Imaging.BitmapCacheOption]::OnLoad)
            $lightBrand=$decoder.Frames | Where-Object PixelWidth -eq 16 | Select-Object -First 1
            if(!$lightBrand){throw 'The packaged light icon has no 16px frame.'}
            $lightBrand.Freeze()
        }finally{$stream.Dispose()}
    }
    if(!$lightBrand){$brandAvailable=$false}
    $taskbarIcon.SelectedIndex=$initialBrand;$taskbarIcon.IsEnabled=$brandAvailable
    $taskbarIcon.ToolTip=if($brandAvailable){'只改港筆標誌；中／英模式會照常顯示。'}else{'未能確認已安裝的港筆，暫不能更改工作列標誌。'}
    $learn.IsChecked=[bool]$current.LearnCommonCharacters
    $drawTaskbar={
        $taskbarPreview.Text=if($taskbarIcon.SelectedIndex -eq 1){'筆'}else{''}
        $previewBrand.Visibility=if($taskbarIcon.SelectedIndex -eq 1){'Collapsed'}else{'Visible'}
        $previewBrand.Source=if($taskbarIcon.SelectedIndex -eq 2){$lightBrand}else{$originalBrand}
    }.GetNewClosure()
    $taskbarIcon.Add_SelectionChanged($drawTaskbar); & $drawTaskbar
    $clearData=${function:Clear-CommonCharacterData}
    $clearLearning.Add_Click({
        if([Windows.MessageBox]::Show($window,'清除已學習的常用字次數，並關閉學習？此操作不能還原。','清除字頻',[Windows.MessageBoxButton]::YesNo,[Windows.MessageBoxImage]::Warning,[Windows.MessageBoxResult]::No) -ne [Windows.MessageBoxResult]::Yes){return}
        try{& $clearData $Key; $learn.IsChecked=$false; $status.Text='已清除本機字頻並停止學習。'}catch{$status.Text='未能清除字頻。';$status.ToolTip=$_.Exception.Message}
    }.GetNewClosure())
    $showKeys={
        $layoutHelp.Text=if($inputLayout.SelectedIndex -eq 1){'J K L = 橫、豎、撇　｜　U I O = 點、折、萬用一筆'}else{'U I O = 橫、豎、撇　｜　J K L = 點、折、萬用一筆'}
    }.GetNewClosure()
    $inputLayout.Add_SelectionChanged($showKeys)
    & $showKeys
    $animationChoice=$window.FindName('AnimationChoice');$play=$window.FindName('Play');
    $glass=$window.FindName('Glass');$save=$window.FindName('Save');$cancel=$window.FindName('Cancel');$reset=$window.FindName('Reset')
    $sizeIndex=0
    foreach($item in $sizeChoice.Items){if([int]$item.Tag -eq $current.Size){break};$sizeIndex++}
    if($sizeIndex -eq $sizeChoice.Items.Count){
        $item=[Windows.Controls.ComboBoxItem]::new();$item.Tag=[string]$current.Size;$item.Content="自訂（$($current.Size)）"; [void]$sizeChoice.Items.Add($item)
    }
    $sizeChoice.SelectedIndex=$sizeIndex;$themeChoice.SelectedIndex=$current.Theme;$layoutChoice.SelectedIndex=$current.Style;$animationChoice.SelectedIndex=$current.Animation
    $glass.IsChecked=$current.Glass -eq 1
    $material.SelectedIndex=$current.GlassMaterial
    $rim=[Windows.Media.LinearGradientBrush]::new()
    $rim.StartPoint=[Windows.Point]::new(0,0);$rim.EndPoint=[Windows.Point]::new(0,1)
    $rim.GradientStops.Add([Windows.Media.GradientStop]::new([Windows.Media.Color]::FromArgb(158,255,255,255),0))
    $rim.GradientStops.Add([Windows.Media.GradientStop]::new([Windows.Media.Color]::FromArgb(36,255,255,255),.48))
    $rim.GradientStops.Add([Windows.Media.GradientStop]::new([Windows.Media.Color]::FromArgb(64,255,255,255),1));$rim.Freeze()
    $sample=[Windows.Controls.TextBlock]::new();$converter=[Windows.Media.BrushConverter]::new()
    $draw={
        $s=[int]$sizeChoice.SelectedItem.Tag
        $autoDark=0 -eq (Get-ItemPropertyValue -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' -Name AppsUseLightTheme -ErrorAction SilentlyContinue)
        $dark=$themeChoice.SelectedIndex -eq 2 -or ($themeChoice.SelectedIndex -eq 0 -and $autoDark)
        $hc=[Windows.SystemParameters]::HighContrast
        $bg=if($dark){'#25262A'}else{'#FBFBFC'}; $line=if($dark){'#44464C'}else{'#DBDCE0'}
        $showGlass=($glass.IsChecked -eq $true) -and !$hc
        $glassScene.Visibility=if($showGlass){'Visible'}else{'Collapsed'}
        $material.IsEnabled=$showGlass
        if($showGlass){
            $alpha=if($material.SelectedIndex -eq 1){36}else{74}
            $bg=('#{0:X2}{1}' -f $alpha,$bg.Substring(1))
        }
        $ink=if($dark){'#F4F4F7'}else{'#1B1C20'};$quiet=if($dark){'#D5D6DB'}else{'#4B4E55'}
        $preview.Background=if($hc){[Windows.SystemColors]::WindowBrush}else{$converter.ConvertFromInvariantString($bg)}
        $preview.BorderBrush=if($hc){[Windows.SystemColors]::WindowTextBrush}elseif($showGlass){$rim}else{$converter.ConvertFromInvariantString($line)}
        $color=if($hc){[Windows.SystemColors]::WindowTextBrush}else{$converter.ConvertFromInvariantString($ink)}
        $muted=if($hc){$color}else{$converter.ConvertFromInvariantString($quiet)}
        $selectedBG=if($hc){[Windows.SystemColors]::HighlightBrush}else{$converter.ConvertFromInvariantString('#1262D8')}
        $onSelected=if($hc){[Windows.SystemColors]::HighlightTextBrush}else{[Windows.Media.Brushes]::White}
        $preedit.Foreground=$muted;$preedit.Visibility=if($layoutChoice.SelectedIndex -eq 1){'Visible'}else{'Collapsed'}
        $row.Height=$s+10
        $row.Children.Clear()
        $glyphs=@('中','冇','嘅','𠂉','緕','廣','體')
        for($i=0;$i -lt $glyphs.Count;$i++){
            $cell=[Windows.Controls.Border]::new();$cell.Width=$s+20;$cell.CornerRadius=[Windows.CornerRadius]::new(9)
            if($i -eq 0){$cell.Background=$selectedBG}
            $pair=[Windows.Controls.StackPanel]::new();$pair.Orientation='Horizontal';$pair.HorizontalAlignment='Center';$pair.VerticalAlignment='Center'
            $no=[Windows.Controls.TextBlock]::new();$no.Text=[string]($i+1);$no.FontFamily=[Windows.Media.FontFamily]::new('Segoe UI');$no.FontSize=10;$no.VerticalAlignment='Center';$no.Margin=[Windows.Thickness]::new(0,0,4,0)
            $glyph=if($i -eq 0){$sample}else{[Windows.Controls.TextBlock]::new()}
            if($glyph.Parent){[void]$glyph.Parent.Children.Remove($glyph)}
            $glyph.Text=$glyphs[$i];$glyph.FontFamily=$family;$glyph.FontSize=$s;$glyph.VerticalAlignment='Center'
            if($i -eq 0){$no.Foreground=$onSelected;$glyph.Foreground=$onSelected}else{$no.Foreground=$muted;$glyph.Foreground=$color}
            [void]$pair.Children.Add($no);[void]$pair.Children.Add($glyph);$cell.Child=$pair;[void]$row.Children.Add($cell)
        }
        $pager=[Windows.Controls.TextBlock]::new();$pager.Text="▴`n▾";$pager.FontFamily=[Windows.Media.FontFamily]::new('Segoe UI');$pager.FontSize=9;$pager.LineHeight=8;$pager.Width=22;$pager.TextAlignment='Center';$pager.VerticalAlignment='Center';$pager.Foreground=$muted
        [void]$row.Children.Add($pager)
    }.GetNewClosure()
    foreach($selector in @($sizeChoice,$themeChoice,$layoutChoice)){$selector.Add_SelectionChanged($draw)}
    $glass.Add_Checked($draw);$glass.Add_Unchecked($draw)
    $material.Add_SelectionChanged($draw)
    $motion=[Windows.Media.TranslateTransform]::new()
    $preview.RenderTransform=$motion
    $play.Add_Click({
        $p=$animationChoice.SelectedIndex
        $preview.BeginAnimation([Windows.UIElement]::OpacityProperty,$null)
        $motion.BeginAnimation([Windows.Media.TranslateTransform]::YProperty,$null)
        if($p -eq 2 -or ![Windows.SystemParameters]::ClientAreaAnimation){return}
        $pop=$p -eq 1
        $opacity=[Windows.Media.Animation.DoubleAnimationUsingKeyFrames]::new()
        $offset=[Windows.Media.Animation.DoubleAnimationUsingKeyFrames]::new()
        $frames=if($pop){@(@(0,1,0),@(55,0,-6),@(220,0,-6),@(235,.88,-6),@(269,1,1),@(295,1,0))}else{@(@(0,1,0),@(26,.85,0),@(52,.50,0),@(79,.15,0),@(105,0,0),@(275,0,0),@(276,.28,0),@(312,.40,0),@(348,.64,0),@(384,.89,0),@(421,1,0))}
        foreach($f in $frames){
            $key=[Windows.Media.Animation.KeyTime]::FromTimeSpan([timespan]::FromMilliseconds($f[0]))
            $opacity.KeyFrames.Add([Windows.Media.Animation.LinearDoubleKeyFrame]::new($f[1],$key))
            $offset.KeyFrames.Add([Windows.Media.Animation.LinearDoubleKeyFrame]::new($f[2],$key))
        }
        $preview.BeginAnimation([Windows.UIElement]::OpacityProperty,$opacity)
        if($pop){$motion.BeginAnimation([Windows.Media.TranslateTransform]::YProperty,$offset)}
    }.GetNewClosure())
    $animationChoice.Add_SelectionChanged({
        $preview.BeginAnimation([Windows.UIElement]::OpacityProperty,$null)
        $motion.BeginAnimation([Windows.Media.TranslateTransform]::YProperty,$null)
    }.GetNewClosure())
    $reset.Add_Click({$sizeChoice.SelectedIndex=1;$themeChoice.SelectedIndex=0;$layoutChoice.SelectedIndex=0;$animationChoice.SelectedIndex=0;$glass.IsChecked=$false;$material.SelectedIndex=0;$inputLayout.SelectedIndex=0;$modeShortcut.SelectedIndex=0;if($brandAvailable){$taskbarIcon.SelectedIndex=0};$status.Text='已還原外觀預覽；常用字學習的選擇不變。撳「儲存」先會套用。'}.GetNewClosure())
    $cancel.Add_Click({$window.Close()}.GetNewClosure())
    $persist=${function:Write-Appearance}
    $sync=${function:Invoke-InstalledShortcutSync}
    $scriptDirectory=$PSScriptRoot
    $save.Add_Click({
        # Save the per-user choices first so a cancelled or refused
        # administrator prompt can never discard a privacy decision.
        try {
            & $persist $Key $themeChoice.SelectedIndex ([int]$sizeChoice.SelectedItem.Tag) $layoutChoice.SelectedIndex $animationChoice.SelectedIndex ([int][bool]$glass.IsChecked) $material.SelectedIndex $inputLayout.SelectedIndex $modeShortcut.SelectedIndex ([int][bool]$learn.IsChecked)
        }
        catch { $status.Text='未能儲存設定。'; $status.ToolTip=$_.Exception.Message; return }
        try { & $sync $Key $scriptDirectory }
        catch {
            $status.Text='個人設定已儲存，但未能即時套用切換鍵；請撳「儲存」重試。'
            $status.ToolTip=$_.Exception.Message
            return
        }
        if($brandAvailable -and $taskbarIcon.SelectedIndex -ne $initialBrand){
            try {
                & $SaveBrand $taskbarIcon.SelectedIndex
                $initialBrand=$taskbarIcon.SelectedIndex
                $window.Close()
            }
            catch {
                $status.Text='其餘設定已儲存，但未能更改工作列港筆圖示。'
                $status.ToolTip=$_.Exception.Message
            }
            return
        }
        $window.Close()
    }.GetNewClosure())
    & $draw
    [pscustomobject]@{Window=$window;Size=$sizeChoice;Theme=$themeChoice;Layout=$layoutChoice;Glass=$glass;Material=$material;Animation=$animationChoice;Play=$play;Preview=$preview;Sample=$sample;PreviewFont='Source Han Sans HC';InputLayout=$inputLayout;ModeShortcut=$modeShortcut;Learn=$learn;TaskbarIcon=$taskbarIcon;TaskbarPreview=$taskbarPreview;ClearLearning=$clearLearning;Reset=$reset;Save=$save;Cancel=$cancel}
}
if(!$LoadOnly){
    $ui=New-AppearanceWindow -Key 'Software\HKStrokeTrial' -AssetDirectory $PSScriptRoot
    [void]$ui.Window.ShowDialog()
}
