$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot '..\trial\TrialCommon.ps1')

function Slot([string]$tag,[string[]]$tips,[bool]$hw=$false,[bool]$sc=$true){
    $list=New-Object 'System.Collections.Generic.List[string]'
    foreach($t in $tips){[void]$list.Add($t)}
    [pscustomobject]@{LanguageTag=$tag;InputMethodTips=$list;Handwriting=$hw;Spellchecking=$sc}
}

$us='0409:00000409'
$default='0404:{B115690A-EA02-48D5-A231-E3578D2FDF80}{B2F9C502-1742-11D4-9790-0080C882687E}'
$before=@((Slot 'en-US' @($us)),(Slot 'zh-Hant-TW' @($TrialTip) $true $true))
$refilled=@((Slot 'en-US' @($us)),(Slot 'zh-Hant-TW' @($default) $true $true))
$loose=@('zh-Hant-TW')

# 1. A slot we emptied and Windows refilled with its default keyboard must verify.
$expected=Get-LooseInputSignature $before $loose @()
if($expected -ne (Get-LooseInputSignature $refilled $loose @())){throw 'An emptied slot refilled by Windows must verify'}

# 2. A change in a slot we did not touch must still fail.
$touched=@((Slot 'en-US' @($us) $true $true),(Slot 'zh-Hant-TW' @($default) $true $true))
if((Get-LooseInputSignature $touched $loose @()) -eq $expected){throw 'A change in an untouched slot must fail'}

# 3. The trial TIP itself never counts as another keyboard.
$withTip=@((Slot 'en-US' @($us)),(Slot 'zh-Hant-TW' @($TrialTip,$default) $true $true))
if((Get-LooseInputSignature $withTip $loose @()) -ne $expected){throw 'The trial TIP must be excluded from the comparison'}

# 4. A language slot we deliberately dropped may be absent afterwards.
$droppedAfter=@((Slot 'en-US' @($us)))
if((Get-LooseInputSignature $before @() @('zh-Hant-TW')) -ne (Get-LooseInputSignature $droppedAfter @() @('zh-Hant-TW'))){throw 'A dropped language slot may be absent'}

# 5. Without loose tags the comparison stays strict.
if((Get-LooseInputSignature $before @() @()) -eq (Get-LooseInputSignature $refilled @() @())){throw 'Without loose tags a refilled slot must fail'}

Write-Host 'PASS: input-state comparison rules'
