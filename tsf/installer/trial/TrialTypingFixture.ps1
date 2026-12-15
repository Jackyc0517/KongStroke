param([string]$EvidencePath, [string]$NextEvidencePath, [string]$TracePath, [switch]$Demo, [switch]$RequireMove, [string]$RarePath)
$ErrorActionPreference = 'Stop'
trap { if($TracePath){ $_ | Out-String | Add-Content -LiteralPath $TracePath }; exit 99 }
if ([Security.Principal.WindowsIdentity]::GetCurrent().Name.Split('\')[-1] -ne 'WDAGUtilityAccount') { exit 98 }
Add-Type -AssemblyName PresentationFramework, System.Windows.Forms, System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class StrokeFixture {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
  delegate bool Visitor(IntPtr handle,IntPtr arg);
  [DllImport("user32")] static extern bool EnumThreadWindows(uint id, Visitor fn, IntPtr arg);
  [DllImport("user32")] static extern IntPtr GetWindow(IntPtr hwnd,uint kind);
  [DllImport("user32")] static extern bool IsWindowVisible(IntPtr hwnd);
  [DllImport("user32")] static extern bool IsWindowEnabled(IntPtr hwnd);
  [DllImport("user32")] static extern bool GetWindowRect(IntPtr hwnd,out Rect rect);
  [DllImport("user32")] public static extern void keybd_event(byte key,byte scan,uint flags,UIntPtr extra);
  [DllImport("user32")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32")] public static extern bool SetForegroundWindow(IntPtr hwnd);
  [DllImport("user32")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd,IntPtr pid);
  [DllImport("user32")] public static extern bool AttachThreadInput(uint from,uint to,bool attach);
  [DllImport("kernel32")] public static extern uint GetCurrentThreadId();
  public static Rect? Tray(IntPtr owner) {
    Rect? found=null;
    EnumThreadWindows(GetCurrentThreadId(),delegate(IntPtr hwnd,IntPtr ignored){
      Rect bounds;
      if(GetWindow(hwnd,4)==owner && IsWindowVisible(hwnd) && !IsWindowEnabled(hwnd) && GetWindowRect(hwnd,out bounds)) { found=bounds; return false; }
      return true;
    }, IntPtr.Zero);
    return found;
  }
}
'@
function Wait-UI([int]$ms){$clock=[Diagnostics.Stopwatch]::StartNew();while($clock.ElapsedMilliseconds -lt $ms){[Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 14}}
function Key([byte]$vk,[bool]$up){$flag=if($up){2}else{0};[StrokeFixture]::keybd_event($vk,0,$flag,[UIntPtr]::Zero)}
function Tap([byte]$vk){ Key $vk $false; Key $vk $true; Wait-UI 180 }
function Switch-IME {Key 0x5b $false; try{Key 0x20 $false; Key 0x20 $true}finally{Key 0x5b $true};Wait-UI 650}
function Focus-Fixture {
    $fg=[StrokeFixture]::GetForegroundWindow()
    if($fg -ne $handle){
        $here=[StrokeFixture]::GetCurrentThreadId();$there=[StrokeFixture]::GetWindowThreadProcessId($fg,[IntPtr]::Zero)
        $attached=$there -and $here -ne $there -and [StrokeFixture]::AttachThreadInput($here,$there,$true)
        try { $null=[StrokeFixture]::SetForegroundWindow($handle);$null=$form.Activate() }
        finally { if($attached){$null=[StrokeFixture]::AttachThreadInput($here,$there,$false)} }
    }
    $null=$a.Focus();Wait-UI 300
}
function Trace([string]$name,$r){
    if($TracePath -and $r){ "$name $($r.Left),$($r.Top) $($r.Right-$r.Left)x$($r.Bottom-$r.Top)" | Add-Content -LiteralPath $TracePath }
}
function Shot([string]$FilePath){
    if(!$FilePath){return}
    Wait-UI 300
    $start=$form.PointToScreen([Windows.Point]::new(0,0))
    $end=$form.PointToScreen([Windows.Point]::new($form.ActualWidth,$form.ActualHeight))
    $size=[Drawing.Size]::new([int]($end.X-$start.X),[int]($end.Y-$start.Y))
    $img=[Drawing.Bitmap]::new($size.Width,$size.Height)
    $dc=[Drawing.Graphics]::FromImage($img)
    try {$dc.CopyFromScreen([Drawing.Point]::new([int]$start.X,[int]$start.Y),[Drawing.Point]::Empty,$size); $img.Save($FilePath,[Drawing.Imaging.ImageFormat]::Png)}
    finally {$dc.Dispose();$img.Dispose()}
}
$form=[Windows.Window]::new()
$form.Title=if($Demo){'HK Stroke trial typing fixture'}else{'HK Stroke position fixture'}
$form.Width=850;$form.Height=220;$form.WindowStartupLocation='CenterScreen';$form.Topmost=!$Demo
$panel=[Windows.Controls.StackPanel]::new();$panel.Margin=[Windows.Thickness]::new(18,14,18,12);$form.Content=$panel
$label=[Windows.Controls.TextBlock]::new();$label.FontSize=15;$label.Margin=[Windows.Thickness]::new(0,0,0,12)
$label.Text='Win+Space: Hong Kong Stroke   |   IKUI: strokes   |   Up/Down: page   |   Space: select   |   Esc: cancel'
$null=$panel.Children.Add($label)
$a=[Windows.Controls.TextBox]::new();$b=[Windows.Controls.TextBox]::new()
foreach($box in @($a,$b)){$box.FontSize=23;$box.Padding=[Windows.Thickness]::new(10,6,10,6);$box.Height=49;$box.Margin=[Windows.Thickness]::new(0,0,0,17);$null=$panel.Children.Add($box)}
$null=$a.Focus()
if($Demo){$null=$form.ShowDialog();exit 0}
$form.Show();$handle=([Windows.Interop.WindowInteropHelper]::new($form)).Handle
$prefix=[string][char]0x524d
$strokes=-join ([char]0x4e28,[char]0x4e5b,[char]0x4e00,[char]0x4e28)
$middle=[string][char]0x4e2d
try {
    Focus-Fixture
    if([StrokeFixture]::GetForegroundWindow() -ne $handle){exit 70}
    $found=$false
    for($i=0;$i -lt 8;$i++){
        $a.Text=$prefix;$a.SelectionStart=$a.Text.Length
        Tap 0x49
        if($a.Text -eq ($prefix+$strokes.Substring(0,1))){$found=$true;break}
        Tap 0x1b;Switch-IME
    }
    if(!$found){exit 71}
    $initial=[StrokeFixture]::Tray($handle)
    if($null -eq $initial){exit 72}
    Trace 'I' $initial
    $moves=0
    $i=1
    foreach($vk in @(0x4b,0x55,0x49,0x28,0x26,0x22,0x21,0x08,0x49)){
        Tap $vk
        if($vk -eq 0x08){$i--}elseif($vk -notin 0x21,0x22,0x26,0x28){$i++}
        if($a.Text -ne ($prefix+$strokes.Substring(0,$i))){
            if($TracePath){('Mismatch after {0:X2}: actual={1}; expected={2}' -f $vk,($a.Text.ToCharArray()|ForEach-Object {'{0:X4}' -f [int]$_}),($prefix+$strokes.Substring(0,$i))) | Add-Content -LiteralPath $TracePath}
            exit 73
        }
        $r=[StrokeFixture]::Tray($handle)
        if($null -eq $r){exit 74}
        Trace ('{0:X2}' -f $vk) $r
        if($r.Left -ne $initial.Left -or $r.Top -ne $initial.Top){$moves++}
    }
    Shot $EvidencePath
    if($moves){exit 80}
    Tap 0x28
    if($a.Text -ne ($prefix+$strokes)){exit 87}
    Shot $NextEvidencePath
    Tap 0x26
    if($a.Text -ne ($prefix+$strokes)){exit 88}
    if($RequireMove){
        $form.Left-=32
        Wait-UI 850
        $moved=[StrokeFixture]::Tray($handle)
        Trace 'window-move' $moved
        if(!$moved -or $moved.Left -ge ($initial.Left-10) -or $moved.Top -ne $initial.Top){exit 81}
    }
    Tap 0x20
    if($a.Text -ne ($prefix+$middle) -or [StrokeFixture]::Tray($handle)){exit 75}
    Tap 0x49
    $new=[StrokeFixture]::Tray($handle)
    Trace 'next-character' $new
    if(!$RequireMove -and (!$new -or $new.Left -le $initial.Left)){exit 76}
    Tap 0x1b
    if($a.Text -ne ($prefix+$middle) -or [StrokeFixture]::Tray($handle)){exit 77}
    Tap 0x49
    $null=$b.Focus();Wait-UI 450
    if($a.Text -ne ($prefix+$middle) -or $b.Text.Length -ne 0 -or [StrokeFixture]::Tray($handle)){exit 78}
    if($RarePath){
        $a.Clear(); Focus-Fixture
        if([StrokeFixture]::GetForegroundWindow() -ne $handle){exit 70}
        Tap 0x4f; Tap 0x55
        $rareTray=[StrokeFixture]::Tray($handle)
        if(!$rareTray -or $a.Text -ne (([string][char]0x4e3f)+([char]0x4e00))){exit 89}
        Trace 'rare-U+20089' $rareTray
        Shot $RarePath
        Tap 0x31
        if($a.Text -ne [char]::ConvertFromUtf32(0x20089) -or [StrokeFixture]::Tray($handle)){exit 90}
        $a.Clear()
        foreach($ch in 'KKJIOJJUOJOUUI'.ToCharArray()){Tap ([byte][char]$ch)}
        $rareTray=[StrokeFixture]::Tray($handle)
        if(!$rareTray){exit 91}
        Trace 'rare-U+7DD5' $rareTray
        Tap 0x31
        if($a.Text -ne ([string][char]0x7dd5) -or [StrokeFixture]::Tray($handle)){exit 92}
    }
    exit 0
} finally {$form.Close()}