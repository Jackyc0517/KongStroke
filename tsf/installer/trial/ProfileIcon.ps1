function Get-ProfileBrand($Profile,[string]$Original,[string]$Pen,[string]$Light) {
    if(!$Profile -or $Profile.GetValueKind('IconFile') -ne 'String' -or $Profile.GetValueKind('IconIndex') -ne 'DWord' -or $Profile.GetValue('IconIndex') -ne 0){throw 'Unexpected input profile icon format.'}
    $path=$Profile.GetValue('IconFile'); if($path -ieq $Original){return 0}; if($path -ieq $Pen){return 1}; if($path -ieq $Light){return 2}; throw 'Unexpected input profile icon path.'
}
function Set-ProfileBrand($Profile,[string]$Original,[string]$Pen,[ValidateRange(0,2)][int]$Style,[scriptblock]$Read=${function:Get-ProfileBrand},[string]$Light) {
    $prior=& $Read $Profile $Original $Pen $Light
    if($prior -eq $Style){return}
    $next=switch($Style){0{$Original};1{$Pen};2{$Light}}; $old=$Profile.GetValue('IconFile'); $changed=$false
    try{
        $Profile.SetValue('IconFile',$next,[Microsoft.Win32.RegistryValueKind]::String);$changed=$true
        if((& $Read $Profile $Original $Pen $Light) -ne $Style){throw 'Profile icon readback failed.'}
    }catch{
        if($changed){$Profile.SetValue('IconFile',$old,[Microsoft.Win32.RegistryValueKind]::String)}
        throw
    }
}
function Use-InstalledBrand([switch]$Write,[ValidateRange(0,2)][int]$Style=0) {
    $folder=Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'HongKongStrokeTrial'
    $pen=Join-Path $folder 'ProfilePen.ico'; $light=Join-Path $folder 'ProfileLight.ico'
    $ctf='SOFTWARE\Microsoft\CTF\TIP\{2EDC4144-84A4-471B-AFB8-126EB0D4518B}\LanguageProfile\0x00000404\{E9CFA3DB-F866-45AC-9399-A5B67D38CEC2}'
    $dll='SOFTWARE\Classes\CLSID\{2EDC4144-84A4-471B-AFB8-126EB0D4518B}\InprocServer32'
    $root=[Microsoft.Win32.RegistryKey]::OpenBaseKey([Microsoft.Win32.RegistryHive]::LocalMachine,[Microsoft.Win32.RegistryView]::Registry64)
    $key=$null;$com=$null;$lock=$null;$held=$false
    try{
        if($Write){
            $lock=[Threading.Mutex]::new($false,'Global\KongStrokeTrial-Maintenance-2EDC4144')
            try{$held=$lock.WaitOne(0)}catch [Threading.AbandonedMutexException]{$held=$true}
            if(!$held){throw 'KongStroke is being updated.'}
        }
        $com=$root.OpenSubKey($dll)
        if(!$com -or $com.GetValueKind('') -ne 'String' -or $com.GetValue('ThreadingModel') -ne 'Apartment'){throw 'Expected KongStroke COM registration is missing.'}
        $original=$com.GetValue('')
        if([IO.Path]::GetDirectoryName($original) -ine $folder -or [IO.Path]::GetFileName($original) -cnotmatch '^hk_stroke_tsf(?:-10\.5\.[0-9]{1,6})?\.dll$'){throw 'Unexpected KongStroke DLL path.'}
        $arp=$root.OpenSubKey('SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\HongKongStrokeTrial')
        try{
            if(!$arp -or $arp.GetValue('InstallLocation') -ine $folder -or $arp.GetValue('OwnerSid') -ne [Security.Principal.WindowsIdentity]::GetCurrent().User.Value){throw 'Use the original Windows installation account.'}
        }finally{if($arp){$arp.Dispose()}}
        $key=$root.OpenSubKey($ctf,[bool]$Write); if(!$key){throw 'Expected installed KongStroke profile is not accessible.'}
        foreach($p in @($folder,$original,$pen,$light)){
            $item=Get-Item -LiteralPath $p -Force -ErrorAction Stop
            if($item.Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Unexpected linked icon path.'}
        }
        if((Get-FileHash -LiteralPath $pen).Hash -ne '7B42FD171AA627E98729038622AEBA03644AAAE1D94D4197431B27C34441106A'){throw 'The installed Pen icon is not the packaged asset.'}
        if((Get-FileHash -LiteralPath $light).Hash -ne '495042088DD7A4234D774397CB285564F194A8DF6ABA3CE0BC55E97481F66FB4'){throw 'The installed light icon is not the packaged asset.'}
        if($Write){Set-ProfileBrand $key $original $pen $Style -Light $light}
        Get-ProfileBrand $key $original $pen $light
    }finally{if($key){$key.Dispose()};if($com){$com.Dispose()};$root.Dispose();if($held){$lock.ReleaseMutex()};if($lock){$lock.Dispose()}}
}
function Save-InstalledBrand([ValidateRange(0,2)][int]$Style,[string]$Definitions,[scriptblock]$ReadBack) {
    # The elevated process receives only fixed function bodies and a numeric choice.
    $script=("`$ErrorActionPreference='Stop'`n"+$Definitions+"`ntry { if((Use-InstalledBrand -Write -Style $Style) -ne $Style){exit 1};exit 0 } catch {exit 1}")
    $enc=[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($script))
    $child=Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -ArgumentList @('-NoProfile','-NonInteractive','-EncodedCommand',$enc) -Verb RunAs -WindowStyle Hidden -Wait -PassThru
    if($child.ExitCode -ne 0 -or (& $ReadBack) -ne $Style){throw 'Could not update or verify the KongStroke brand icon.'}
}