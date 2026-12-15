# Safe on a host: executes only the pure classifier, without reading or changing the registry.
$ErrorActionPreference='Stop'
$common=Join-Path $PSScriptRoot '..\trial\TrialCommon.ps1'
$tokens=$null; $errors=$null
$tree=[Management.Automation.Language.Parser]::ParseFile($common,[ref]$tokens,[ref]$errors)
if($errors){throw ($errors | Out-String)}
foreach($name in 'Test-TrialDllPath','Test-TrialDeletionQueue'){
    $f=$tree.Find({param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq $name},$false)
    if(!$f){throw "Reboot queue function missing: $name"}
    . ([scriptblock]::Create($f.Extent.Text))
}
$root='C:\Program Files\HongKongStrokeTrial'
$base="\??\$root"
$tests=@(
    @{Name='Absent queue'; Entries=$null; Expected=$false},
    @{Name='Exact DLL deletion'; Entries=@("$base\hk_stroke_tsf.dll",''); Expected=$true},
    @{Name='Exact versioned DLL deletion'; Entries=@("$base\hk_stroke_tsf-10.5.11.dll",''); Expected=$true},
    @{Name='Unrelated versioned DLL suffix'; Entries=@("$base\hk_stroke_tsf-10.5.11.dll.bak",''); Expected=$false},
    @{Name='Observed prefix and omitted last empty destination'; Entries=@("*1$base\hk_stroke_tsf.dll",'',"*1$base"); Expected=$true},
    @{Name='Only the folder with an omitted destination'; Entries=@("*1$base"); Expected=$true},
    @{Name='Rename is not deletion'; Entries=@("$base\KongStroke.ico","$base\saved.ico"); Expected=$false},
    @{Name='Unrelated file'; Entries=@("$base\Unknown.dll",''); Expected=$false},
    @{Name='A sibling directory'; Entries=@("${base}Other\hk_stroke_tsf.dll",''); Expected=$false},
    @{Name='Match in destination is not deletion'; Entries=@('\??\C:\Another.dll',"$base\hk_stroke_tsf.dll"); Expected=$false}
)
foreach($t in $tests){
    $result=Test-TrialDeletionQueue $t.Entries $root
    if($result -ne $t.Expected){throw "Classification failed: $($t.Name)"}
    "PASS $($t.Name)"
}
