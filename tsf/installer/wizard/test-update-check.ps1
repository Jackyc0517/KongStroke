param([string]$SettingsPath=(Join-Path (Split-Path $PSScriptRoot) 'trial/Settings.ps1'),[switch]$Live)
$ErrorActionPreference='Stop'
function Check([bool]$Value,[string]$Message){if(!$Value){throw $Message}}
$errors=$null
$ast=[Management.Automation.Language.Parser]::ParseFile($SettingsPath,[ref]$null,[ref]$errors)
Check ($errors.Count -eq 0) 'Settings syntax error'
foreach($name in 'Resolve-KongStrokeRelease','Start-KongStrokeUpdateRequest','Receive-KongStrokeUpdate'){
    $definition=$ast.EndBlock.Statements | Where-Object {$_ -is [Management.Automation.Language.FunctionDefinitionAst] -and $_.Name -eq $name}
    Check ($null -ne $definition) "Missing update check feature: $name"
    . ([scriptblock]::Create($definition.Extent.Text))
}
$sender=$ast.EndBlock.Statements | Where-Object {$_ -is [Management.Automation.Language.FunctionDefinitionAst] -and $_.Name -eq 'Start-KongStrokeUpdateRequest'}
Check ($sender.Extent.Text -cmatch '\$handler\.UseProxy=\$false' -and $sender.Extent.Text -cmatch '\$handler\.UseDefaultCredentials=\$false') 'Update checks must not inherit proxy or server credentials'
$json='{"tag_name":"v10.5.21","draft":false,"prerelease":false,"html_url":"https://example.invalid/unsafe","assets":[{"browser_download_url":"https://example.invalid/unsafe.exe"}]}'
$new=Resolve-KongStrokeRelease '10.5.9' $json
Check ($new.State -ceq 'Available' -and $new.Latest -ceq '10.5.21' -and $new.Url -ceq 'https://github.com/Jackyc0517/KongStroke/releases/tag/v10.5.21') 'Numeric comparison or fixed GitHub destination failed'
Check ((Resolve-KongStrokeRelease '10.5.21' $json).State -ceq 'Current') 'Equal version must be current'
$local=Resolve-KongStrokeRelease '10.5.100' $json
Check ($local.State -ceq 'LocalNewer' -and !$local.Url) 'A newer local build must not link to a downgrade'
Check (!$((Resolve-KongStrokeRelease '10.5.21' $json).Url)) 'A current release must not offer a download'
$bad=@(
    'not json',
    '[{"tag_name":"v10.5.21","draft":false,"prerelease":false}]',
    '{"tag_name":"v10.5.21-rc.1","draft":false,"prerelease":true}',
    '{"tag_name":"v10.5.21","draft":true,"prerelease":false}',
    '{"tag_name":"v10.5.21","draft":false,"prerelease":true}',
    '{"tag_name":"v10.5.21","draft":"false","prerelease":false}',
    '{"tag_name":"v10.5.21"}',
    '{"tag_name":"v10.5.021","draft":false,"prerelease":false}',
    '{"tag_name":"v10.5.21/../../example","draft":false,"prerelease":false}'
)
foreach($body in $bad){$failed=$false;try{$null=Resolve-KongStrokeRelease '10.5.18' $body}catch{$failed=$true};Check $failed "Untrusted response treated as a release: $body"}
$failed=$false;try{$null=Resolve-KongStrokeRelease '' $json}catch{$failed=$true};Check $failed 'Unknown installed version must be reported as a failure'
'PASS: version comparison, fixed GitHub destination, release validation and no downgrade'
if($Live){
    $request=Start-KongStrokeUpdateRequest
    try {
        $result=Receive-KongStrokeUpdate $request.Task '10.5.21'
        Check ($result.Latest -match '^[0-9]+\.[0-9]+\.[0-9]+$') 'Latest release version missing'
        "PASS: real unauthenticated GitHub request, latest=$($result.Latest), state=$($result.State)"
    } finally {$request.Client.Dispose()}
}
