param([Parameter(Mandatory=$true)][string]$Settings,[Parameter(Mandatory=$true)][string]$Assets)
$ErrorActionPreference='Stop'
. $Settings -LoadOnly
$key='Software\KongStroke_GlassFixture_'+[guid]::NewGuid().ToString('N')
function Require([bool]$condition,[string]$message){if(!$condition){throw $message}}
$before=Read-Appearance $key
Require ($before.Glass -eq 0 -and $before.GlassMaterial -eq 0) 'Fixture must start off with Soft as its default preset'
Require ($before.StrokeLayout -eq 0 -and $before.ModeShortcut -eq 0) 'The default must keep UIOJKL with the mode shortcut off'
Require (!$before.PSObject.Properties['TaskbarIcon']) 'The icon style preference must be removed'
$ui=New-AppearanceWindow $key $Assets
try {
    $panel=$ui.Window.FindName('Preview')
    $ui.Theme.SelectedIndex=1
    $ui.Glass.IsChecked=$false
    Require ($panel.Background.Color.A -eq 255) 'Off must render a solid surface'
    $ui.Glass.IsChecked=$true
    if([Windows.SystemParameters]::HighContrast){
        Require ($panel.Background.Color.A -eq 255) 'High contrast must remain opaque'
    } else {
        Require ($panel.Background.Color.A -gt 0 -and $panel.Background.Color.A -lt 255) 'Checking Glass must visibly change the preview immediately'
        $scene=$ui.Window.FindName('GlassScene')
        Require ($scene.Visibility -eq 'Visible' -and $scene.Effect -is [Windows.Media.Effects.BlurEffect]) 'Preview must blur a sample scene, not just tint the strip'
        $ui.Material.SelectedIndex=0
        $thick=$panel.Background.Color.A
        $ui.Material.SelectedIndex=1
        Require ($thick -eq 74 -and $panel.Background.Color.A -eq 36) 'Soft and Clear must preview their actual native tint values'
        Require ($ui.Sample.Foreground.Color.A -eq 255) 'Switching presets must not dim text'
        $ui.Theme.SelectedIndex=2
        Require ($panel.Background.Color.A -lt 255 -and $panel.Background.Color.R -lt 80) 'Dark glass must stay dark and translucent'
        $ui.Glass.IsChecked=$false
        Require ($panel.Background.Color.A -eq 255 -and $scene.Visibility -eq 'Collapsed') 'Uncheck must restore solid without a scene'
    }
    Require ($null -eq [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($key)) 'Preview must not create a preferences key'
    $ui.Glass.IsChecked=$true
    $ui.Material.SelectedIndex=1
    $ui.InputLayout.SelectedIndex=1
    $ui.ModeShortcut.SelectedIndex=2
    Require (!$ui.Window.FindName('TaskbarIcon') -and $ui.Window.Icon -and $ui.Window.FindName('BrandLogo').Source) 'Keep the fixed app icon and remove the style selector'
    $ui.Save.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Primitives.ButtonBase]::ClickEvent))
    $saved=Read-Appearance $key
    Require ($saved.Glass -eq 1 -and $saved.GlassMaterial -eq 1) 'Save must persist Clear'
    Require ($saved.StrokeLayout -eq 1 -and $saved.ModeShortcut -eq 2) 'Save must persist the flipped layout and Right Shift'
    $written=[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($key)
    try { Require ($null -eq $written.GetValue('TaskbarIcon')) 'Save must not write a taskbar icon preference' } finally {$written.Dispose()}
    $reopened=New-AppearanceWindow $key $Assets
    try {
        Require ($reopened.Glass.IsChecked -and $reopened.Material.SelectedIndex -eq 1) 'Clear must stay selected after reopening'
        Require ($reopened.InputLayout.SelectedIndex -eq 1 -and $reopened.ModeShortcut.SelectedIndex -eq 2) 'The input choices must reopen as saved'

        $reopened.Reset.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Primitives.ButtonBase]::ClickEvent))
        Require (!$reopened.Glass.IsChecked -and !$reopened.Material.IsEnabled -and $reopened.Material.SelectedIndex -eq 0) 'Reset must restore glass off and Soft'
        Require ($reopened.InputLayout.SelectedIndex -eq 0 -and $reopened.ModeShortcut.SelectedIndex -eq 0) 'Reset must preview standard layout and shortcut off'

        $reopened.Cancel.RaiseEvent([Windows.RoutedEventArgs]::new([Windows.Controls.Primitives.ButtonBase]::ClickEvent))
        Require ((Read-Appearance $key).GlassMaterial -eq 1) 'Cancel must not persist reset'
        Require ((Read-Appearance $key).StrokeLayout -eq 1 -and (Read-Appearance $key).ModeShortcut -eq 2) 'Cancel must not save reset input choices'

    } finally { if($reopened.Window.IsLoaded){$reopened.Window.Close()} }
    $legacy=[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($key,$true)
    try {
        $legacy.DeleteValue('GlassMaterial')
        $legacy.SetValue('GlassTransparency',75,[Microsoft.Win32.RegistryValueKind]::DWord)
        $existing=Read-Appearance $key
        Require ($existing.Glass -eq 1 -and $existing.GlassMaterial -eq 0) 'Legacy enabled glass must stay enabled and select Soft'
        $legacy.SetValue('GlassMaterial',99,[Microsoft.Win32.RegistryValueKind]::DWord)
        Require ((Read-Appearance $key).GlassMaterial -eq 0) 'Invalid material must fall back to Soft'
        Write-Appearance $key 0 22 0 0 0 1
        Require ((Read-Appearance $key).GlassMaterial -eq 1 -and (Read-Appearance $key).Glass -eq 0) 'Off must remember the last chosen preset'
        Require ($legacy.GetValue('GlassTransparency') -eq 75) 'Leave the legacy value alone for older builds'
    } finally {$legacy.Dispose()}
    'PASS: live WPF Soft/Clear preview, opaque text, save/reopen, reset/cancel, legacy and invalid values'
} finally {
    if($ui.Window.IsLoaded){$ui.Window.Close()}
    [Microsoft.Win32.Registry]::CurrentUser.DeleteSubKey($key,$false)
}
