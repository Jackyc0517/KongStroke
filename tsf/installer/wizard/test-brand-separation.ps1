param(
    [Parameter(Mandatory=$true)][string]$Installer,
    [Parameter(Mandatory=$true)][string]$Payload,
    [Parameter(Mandatory=$true)][string]$AppIcon,
    [Parameter(Mandatory=$true)][Alias('TaskbarIcon')][string]$ProfileIcon,
    [string]$Uninstaller
)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
. (Join-Path $Payload 'Settings.ps1') -LoadOnly
function Require([bool]$condition,[string]$message){if(!$condition){throw $message}}
function Assert-ExecutableIcon([string]$File,[string]$Expected,[string]$Label){
    $actual=[Drawing.Icon]::ExtractAssociatedIcon($File)
    Require ($null -ne $actual) "$Label has no Windows icon"
    $reference=[Drawing.Icon]::new($Expected,$actual.Width,$actual.Height)
    $a=$actual.ToBitmap();$b=$reference.ToBitmap()
    try {
        for($y=0;$y -lt $a.Height;$y++){
            for($x=0;$x -lt $a.Width;$x++){
                Require ($a.GetPixel($x,$y).ToArgb() -eq $b.GetPixel($x,$y).ToArgb()) "$Label icon differs from its expected artwork"
            }
        }
    }finally{$a.Dispose();$b.Dispose();$actual.Dispose();$reference.Dispose()}
}
function Pixel-Bytes($Bitmap){
    $bgra=[Windows.Media.Imaging.FormatConvertedBitmap]::new($Bitmap,[Windows.Media.PixelFormats]::Bgra32,$null,0)
    $stride=$bgra.PixelWidth*4
    $bytes=[byte[]]::new($stride*$bgra.PixelHeight)
    $bgra.CopyPixels($bytes,$stride,0)
    [Convert]::ToBase64String($bytes)
}
Assert-ExecutableIcon $Installer $AppIcon 'Installer'
if($Uninstaller){Assert-ExecutableIcon $Uninstaller $AppIcon 'Uninstaller'}
Assert-ExecutableIcon (Join-Path $Payload 'hk_stroke_tsf.dll') $ProfileIcon 'TSF profile'
Require ((Get-FileHash -LiteralPath (Join-Path $Payload 'KongStroke.ico')).Hash -eq (Get-FileHash -LiteralPath $AppIcon).Hash) 'Installed settings/Start/Apps icon must match the supplied artwork'
$stream=[IO.MemoryStream]::new([IO.File]::ReadAllBytes($AppIcon))
try{
    $decoder=[Windows.Media.Imaging.IconBitmapDecoder]::new($stream,[Windows.Media.Imaging.BitmapCreateOptions]::None,[Windows.Media.Imaging.BitmapCacheOption]::OnLoad)
    $reference=$decoder.Frames | Where-Object PixelWidth -eq 32 | Select-Object -First 1
    $key='Software\KongStroke_BrandFixture_'+[guid]::NewGuid().ToString('N')
    $ui=New-AppearanceWindow $key $Payload
    try {
        $expected=Pixel-Bytes $reference
        Require ((Pixel-Bytes $ui.Window.Icon) -ceq $expected) 'Settings window icon differs from the supplied artwork'
        Require ((Pixel-Bytes $ui.Window.FindName('BrandLogo').Source) -ceq $expected) 'Settings header icon differs from the supplied artwork'
        Require (!$ui.Window.FindName('TaskbarIcon')) 'Icon picker must stay removed'
    }finally{$ui.Window.Close()}
}finally{$stream.Dispose()}
'PASS: expected artwork for the installer, Settings and fixed TSF profile; no icon picker'
