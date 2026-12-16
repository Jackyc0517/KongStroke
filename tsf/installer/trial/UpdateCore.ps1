# Update transaction. The caller supplies only the verified app's paths and already-open registry keys.
function Invoke-TrialInPlaceUpdate([string]$Root,[string]$Stage,[string]$Release,
    [Microsoft.Win32.RegistryKey]$Com,[Microsoft.Win32.RegistryKey]$Profile,[Microsoft.Win32.RegistryKey]$Arp,[switch]$RegisterLaunchLinks) {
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
    $dllOriginal=Get-TrialFileHashOrAbsent $target
    if($dllOriginal -and $dllOriginal -ne $sourceHash){throw 'This versioned DLL already exists with different contents.'}
    $requiredFiles='Settings.ps1','TrialCommon.ps1','Uninstall.ps1','README.md'
    $files=$requiredFiles+@('ProfileIcon.ps1','ProfilePen.ico','ProfileLight.ico')
    if($RegisterLaunchLinks){$files+=@('KongStrokeSettings.exe')}
    $launch=@(if($RegisterLaunchLinks){New-TrialLaunchTransaction -Update})
    $newIcon=if($separateBrand){$oldIcon}else{$target}
    $nonce=[guid]::NewGuid().ToString('N')
    $changes=@(foreach($name in $files){
        $from=Join-Path $Stage $name;$to=Join-Path $Root $name
        Assert-TrialRegularFile $from
        $hash=(Get-FileHash -LiteralPath $from).Hash
        $originalHash=Get-TrialFileHashOrAbsent $to
        if(!$originalHash -and $name -in $requiredFiles){throw "Required installed file is missing: $to"}
        [pscustomobject]@{
            Source=$from;Target=$to;Hash=$hash;OriginalHash=$originalHash;Backup=(Join-Path $Stage "$nonce.$name.bak");Incoming=(Join-Path $Stage "$nonce.$name.incoming");Attempted=$false
        }
    })
    $incomingDll=Join-Path $Stage "$nonce.dll.incoming"
    $dllAttempted=$false;$wroteCom=$false;$wroteIcon=$false;$wroteVersion=$false;$verified=$false;$rollbackVerified=$false
    try {
        if(!$dllOriginal){
            [IO.File]::Copy($source,$incomingDll)
            if((Get-FileHash -LiteralPath $incomingDll).Hash -ne $sourceHash){throw 'Copied DLL does not match the package.'}
            $dllAttempted=$true
            [IO.File]::Move($incomingDll,$target)
        }
        foreach($change in $changes){
            if($change.Hash -ceq $change.OriginalHash){continue}
            [IO.File]::Copy($change.Source,$change.Incoming)
            if((Get-TrialFileHashOrAbsent $change.Target) -cne $change.OriginalHash){throw "An installed file changed during update: $($change.Target)"}
            $change.Attempted=$true
            if($change.OriginalHash){[IO.File]::Replace($change.Incoming,$change.Target,$change.Backup)}else{[IO.File]::Move($change.Incoming,$change.Target)}
            if((Get-FileHash -LiteralPath $change.Target).Hash -ne $change.Hash){throw 'An updated file did not verify.'}
        }
        if($Com.GetValue('') -cne $old -or $Profile.GetValue('IconFile') -cne $oldIcon -or $Arp.GetValue('DisplayVersion') -cne $oldRelease){throw 'KongStroke changed during update.'}
        if($old -ine $target){$Com.SetValue('',$target,'String');$wroteCom=$true}
        if($oldIcon -ine $newIcon){$Profile.SetValue('IconFile',$newIcon,'String');$wroteIcon=$true}
        if($RegisterLaunchLinks){Set-TrialLaunchLinks $launch}
        if($oldRelease -cne $Release){$Arp.SetValue('DisplayVersion',$Release,'String');$wroteVersion=$true}
        if($Com.GetValue('') -ine $target -or $Profile.GetValue('IconFile') -ine $newIcon -or $Arp.GetValue('DisplayVersion') -cne $Release){throw 'The new DLL path or version did not verify.'}
        $verified=$true
    } catch {
        $failure=$_.Exception.Message
        $issues=@()
        try{Undo-TrialLaunchLinks $launch}catch{$issues+=@($_.Exception.Message)}
        try{if($wroteVersion){$Arp.SetValue('DisplayVersion',$oldRelease,'String')}}catch{$issues+=@("DisplayVersion: $($_.Exception.Message)")}
        try{if($wroteIcon){$Profile.SetValue('IconFile',$oldIcon,'String')}}catch{$issues+=@("IconFile: $($_.Exception.Message)")}
        try{if($wroteCom){$Com.SetValue('',$old,'String')}}catch{$issues+=@("COM server: $($_.Exception.Message)")}
        for($i=$changes.Count-1;$i -ge 0;$i--){
            $c=$changes[$i]
            try{Restore-TrialFile $c.Target $c.OriginalHash $c.Hash $c.Backup $c.Attempted}
            catch{$issues+=@("$($c.Target): $($_.Exception.Message); backup: $($c.Backup)")}
        }
        try {
            if($Com.GetValue('') -cne $old -or $Profile.GetValue('IconFile') -cne $oldIcon -or $Arp.GetValue('DisplayVersion') -cne $oldRelease){throw 'Original registry values did not verify.'}
            # Only delete the DLL once the original pointers verify. A locked DLL means
            # absence could not be verified; never enqueue deletion during an update.
            Restore-TrialFile $target $dllOriginal $sourceHash '' $dllAttempted
        }catch{$issues+=@("$target`: $($_.Exception.Message)")}
        if($issues.Count){throw "Update failed: $failure. Rollback needs attention: $($issues -join '; '). Backups: $Stage"}
        $rollbackVerified=$true
        throw "Update failed; rollback verified: $failure"
    } finally {
        Complete-TrialLaunchLinks $launch -Commit:$verified -RollbackVerified:$rollbackVerified
        if($verified -or $rollbackVerified){
            foreach($c in $changes){
                try{[IO.File]::Delete($c.Incoming);Clear-TrialFileBackup $c.Backup}catch{Write-Warning 'A temporary update file could not be removed.'}
            }
            try{[IO.File]::Delete($incomingDll)}catch{Write-Warning 'A temporary DLL copy could not be removed.'}
        }
    }
}