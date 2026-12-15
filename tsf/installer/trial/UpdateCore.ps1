# Update transaction. The caller supplies only the verified app's paths and already-open registry keys.
function Invoke-TrialInPlaceUpdate([string]$Root,[string]$Stage,[string]$Release,
    [Microsoft.Win32.RegistryKey]$Com,[Microsoft.Win32.RegistryKey]$Profile,[Microsoft.Win32.RegistryKey]$Arp) {
    if($Release -cnotmatch '^10\.5\.[0-9]{1,6}$'){throw 'Unsupported update version.'}
    $version=[version]$Release
    $old=$Com.GetValue('');$oldIcon=$Profile.GetValue('IconFile');$oldRelease=$Arp.GetValue('DisplayVersion')
    if($oldRelease -isnot [string] -or $oldRelease -cnotmatch '^10\.5\.[0-9]{1,6}$' -or [version]$oldRelease -lt [version]'10.5.9'){throw 'This updater requires KongStroke 10.5.9 or later.'}
    if([version]$oldRelease -gt $version){throw 'Refusing an update that would downgrade KongStroke.'}
    $separateBrand=$oldIcon -iin @((Join-Path $Root 'ProfilePen.ico'),(Join-Path $Root 'ProfileLight.ico'))
    if($separateBrand){Assert-TrialRegularFile $oldIcon}
    foreach($path in @($old)+@($oldIcon|Where-Object {!$separateBrand})){
        if(!(Test-TrialDllPath $path $Root)){throw 'Refusing a foreign DLL path in the registered KongStroke profile.'}
        if([IO.Path]::GetFileName($path) -match '^hk_stroke_tsf-(10\.5\.[0-9]+)\.dll$' -and [version]$Matches[1] -gt $version){throw 'Refusing an update that would downgrade the active KongStroke DLL.'}
        Assert-TrialRegularFile $path
    }
    if($Com.GetValueKind('') -ne 'String' -or $Profile.GetValueKind('IconFile') -ne 'String' -or $Profile.GetValueKind('IconIndex') -ne 'DWord' -or $Profile.GetValue('IconIndex') -ne 0 -or $Arp.GetValueKind('DisplayVersion') -ne 'String'){throw 'Unexpected registry format for this KongStroke install.'}
    $target=Join-Path $Root "hk_stroke_tsf-$Release.dll"
    $source=Join-Path $Stage 'hk_stroke_tsf.dll'
    Assert-TrialRegularFile $source
    $sourceHash=(Get-FileHash -LiteralPath $source).Hash
    if(Test-Path -LiteralPath $target){
        Assert-TrialRegularFile $target
        if((Get-FileHash -LiteralPath $target).Hash -ne $sourceHash){throw 'This versioned DLL already exists with different contents.'}
    }
    $requiredFiles='Settings.ps1','TrialCommon.ps1','Uninstall.ps1','README.md'
    $files=$requiredFiles+@('ProfileIcon.ps1','ProfilePen.ico','ProfileLight.ico')
    $newIcon=if($separateBrand){$oldIcon}else{$target}
    $nonce=[guid]::NewGuid().ToString('N')
    $changes=@(foreach($name in $files){
        $from=Join-Path $Stage $name;$to=Join-Path $Root $name
        Assert-TrialRegularFile $from
        $exists=Test-Path -LiteralPath $to
        if($exists -or $name -in $requiredFiles){Assert-TrialRegularFile $to}
        $hash=(Get-FileHash -LiteralPath $from).Hash
        $originalHash=if($exists){(Get-FileHash -LiteralPath $to).Hash}else{$null}
        if($originalHash -ne $hash){[pscustomobject]@{
            Source=$from;Target=$to;Hash=$hash;OriginalHash=$originalHash;Existing=$exists;Backup=(Join-Path $Stage "$nonce.$name.bak");Incoming=(Join-Path $Stage "$nonce.$name.incoming");Applied=$false
        }}
    })
    $incomingDll=Join-Path $Stage "$nonce.dll.incoming"
    $createdDll=$false;$wroteCom=$false;$wroteIcon=$false;$wroteVersion=$false;$verified=$false
    try {
        if(!(Test-Path -LiteralPath $target)){
            [IO.File]::Copy($source,$incomingDll)
            if((Get-FileHash -LiteralPath $incomingDll).Hash -ne $sourceHash){throw 'Copied DLL does not match the package.'}
            [IO.File]::Move($incomingDll,$target)
            $createdDll=$true
        }
        foreach($change in $changes){
            [IO.File]::Copy($change.Source,$change.Incoming)
            if($change.Existing){[IO.File]::Replace($change.Incoming,$change.Target,$change.Backup)}else{[IO.File]::Move($change.Incoming,$change.Target)}
            $change.Applied=$true
            if((Get-FileHash -LiteralPath $change.Target).Hash -ne $change.Hash){throw 'An updated file did not verify.'}
        }
        if($Com.GetValue('') -cne $old -or $Profile.GetValue('IconFile') -cne $oldIcon -or $Arp.GetValue('DisplayVersion') -cne $oldRelease){throw 'KongStroke changed during update.'}
        if($old -ine $target){$Com.SetValue('',$target,'String');$wroteCom=$true}
        if($oldIcon -ine $newIcon){$Profile.SetValue('IconFile',$newIcon,'String');$wroteIcon=$true}
        if($oldRelease -cne $Release){$Arp.SetValue('DisplayVersion',$Release,'String');$wroteVersion=$true}
        if($Com.GetValue('') -ine $target -or $Profile.GetValue('IconFile') -ine $newIcon -or $Arp.GetValue('DisplayVersion') -cne $Release){throw 'The new DLL path or version did not verify.'}
        $verified=$true
    } catch {
        $failure=$_.Exception.Message
        try {
            if($wroteVersion){$Arp.SetValue('DisplayVersion',$oldRelease,'String')}
            if($wroteIcon){$Profile.SetValue('IconFile',$oldIcon,'String')}
            if($wroteCom){$Com.SetValue('',$old,'String')}
            for($i=$changes.Count-1;$i -ge 0;$i--){
                $c=$changes[$i]
                if($c.Applied){
                    if($c.Existing){
                        [IO.File]::Replace($c.Backup,$c.Target,$c.Incoming)
                        if((Get-FileHash -LiteralPath $c.Target).Hash -ne $c.OriginalHash){throw 'A restored file did not verify.'}
                    }else{
                        [IO.File]::Delete($c.Target)
                        if(Test-Path -LiteralPath $c.Target){throw 'A new file could not be removed.'}
                    }
                }
            }
            if($Com.GetValue('') -cne $old -or $Profile.GetValue('IconFile') -cne $oldIcon -or $Arp.GetValue('DisplayVersion') -cne $oldRelease){throw 'Original registry values did not verify.'}
            if($createdDll){
                # A host might have loaded it between switching the pointer and rolling it back.
                # Keep that unused file if locked; never enqueue deletion during an update.
                try{[IO.File]::Delete($target)}catch [IO.IOException]{}
            }
        }catch{throw "Update failed: $failure. Rollback needs attention: $($_.Exception.Message). Backups: $Stage"}
        throw "Update failed; rollback verified: $failure"
    } finally {
        foreach($c in $changes){
            try{[IO.File]::Delete($c.Incoming);if($verified){[IO.File]::Delete($c.Backup)}}catch{Write-Warning 'A temporary update file could not be removed.'}
        }
        try{[IO.File]::Delete($incomingDll)}catch{Write-Warning 'A temporary DLL copy could not be removed.'}
    }
}