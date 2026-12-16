$ErrorActionPreference='Stop'
$file=Join-Path (Split-Path $PSScriptRoot) 'trial/Settings.ps1'
$ast=[Management.Automation.Language.Parser]::ParseFile($file,[ref]$null,[ref]$null)
function Check([bool]$condition,[string]$message){if(!$condition){throw $message}}
foreach($name in 'Test-InstalledShortcutContext','Invoke-InstalledShortcutSync'){
    $def=$ast.EndBlock.Statements | Where-Object {$_ -is [Management.Automation.Language.FunctionDefinitionAst] -and $_.Name -eq $name}
    Check ($null -ne $def) "Missing Settings save integration: $name"
    . ([scriptblock]::Create($def.Extent.Text))
}
$script:launches=0
function Start-Process($FilePath,$ArgumentList,[switch]$Wait,[switch]$PassThru,$ErrorAction){
    Check ($FilePath -eq (Join-Path $PSScriptRoot 'KongStrokeSettings.exe') -and $ArgumentList -ceq '--sync-shortcut' -and $Wait -and $PassThru) 'Wrong launcher command'
    $script:launches++
    [pscustomobject]@{ExitCode=$script:exit} | Add-Member -MemberType ScriptMethod -Name Dispose -Value {} -PassThru
}
Invoke-InstalledShortcutSync 'Software\KongStroke_Fixture' $PSScriptRoot
Invoke-InstalledShortcutSync 'Software\HKStrokeTrial' $PSScriptRoot
Check ($script:launches -eq 0) 'Fixture keys and source Settings must not start native sync'
# Only replace the installed path/registry predicate, not the process/exit handling.
function Test-InstalledShortcutContext($Key,$ScriptDirectory){return $true}
$script:exit=0
Invoke-InstalledShortcutSync 'Software\HKStrokeTrial' $PSScriptRoot
Check ($script:launches -eq 1) 'Installed Save must start the helper once'
$script:exit=19
$failure=$null
try{Invoke-InstalledShortcutSync 'Software\HKStrokeTrial' $PSScriptRoot}catch{$failure=$_.Exception.Message}
Check ($script:launches -eq 2 -and $failure -match '19') 'A failed sync must surface its exit code'
$save=$ast.Find({param($node) $node -is [Management.Automation.Language.InvokeMemberExpressionAst] -and $node.Expression.VariablePath.UserPath -eq 'save' -and $node.Member.Value -eq 'Add_Click'},$true)
Check ($null -ne $save -and $save.Extent.Text -match '(?s)& \$persist.*& \$sync.*catch\s*\{.*\$status\.Text\s*=.*return') 'Save must persist preferences before sync and visibly handle failure without closing'
'PASS Settings sync: fixture isolation, one-shot command, exit handling and persist-before-sync'
