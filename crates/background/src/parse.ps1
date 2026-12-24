$ErrorActionPreference='Stop'
function Kind($e) { $e.GetType().Name -replace 'Ast$','' -replace '(?<!^Command)Expression$','' }
function D($e) {
  if ($null -eq $e) { return $null }
  switch (Kind $e) {
    'StringConstant' { return @{k='const'; v=[string]$e.Value} }
    'Constant' { return @{k='const'; v=[string]$e.Value} }
    'ExpandableString' { return @{k='text'; v=$e.Value; p=@($e.NestedExpressions | ForEach-Object { @{x=$_.Extent.Text; d=(D $_)} })} }
    'Variable' { return @{k='var'; v=$e.VariablePath.UserPath; q=$e.VariablePath.IsDriveQualified; s=$e.Splatted; at=$e.Extent.StartOffset} }
    'Member' { return @{k='prop'; v=[string]$e.Member.Value; o=(D $e.Expression)} }
    'Index' { return @{k='index'; o=(D $e.Target)} }
    'ScriptBlock' { return @{k='block'} }
    'ArrayLiteral' { return @{k='list'; p=@($e.Elements | ForEach-Object { D $_ })} }
    'Convert' { return D $e.Child }
    'Paren' { return P $e.Pipeline }
    'Pipeline' { return P $e }
    'CommandExpression' { return D $e.Expression }
  }
  @{k='other'; v=(Kind $e)}
}
function P($p) { if ((Kind $p) -eq 'Pipeline' -and $p.PipelineElements.Count -eq 1 -and (Kind $p.PipelineElements[0]) -eq 'Command') { return @{k='run'; v=[string]$p.PipelineElements[0].GetCommandName(); a=@(A $p.PipelineElements[0])} }
  if ((Kind $p) -eq 'Pipeline' -and $p.PipelineElements.Count -eq 1) { return D $p.PipelineElements[0] }; @{k='other'; v='Pipeline'} }
function A($c) { foreach ($e in ($c.CommandElements | Select-Object -Skip 1)) { if ((Kind $e) -eq 'CommandParameter') { @{k='param'; v=$e.ParameterName; d=(D $e.Argument)} } else { D $e } } }
function Facts($script) {
$t=$null; $bad=$null; $ast=[Management.Automation.Language.Parser]::ParseInput($script,[ref]$t,[ref]$bad)
$kinds=@{}; $runs=@(); $calls=@(); $types=@(); $sets=@(); $vars=@(); $files=@(); $ops=@{}; $says=@()
foreach ($n in $ast.FindAll({$true},$true)) {
  $k=Kind $n; $kinds[$k]=1
  if ($k -eq 'Command') { $i=$n.Parent.PipelineElements.IndexOf($n); $before=''; $feed=$null; if ($i -gt 0) { $b=$n.Parent.PipelineElements[$i-1]; if ((Kind $b) -eq 'Command') { $before=[string]$b.GetCommandName(); $feed=@{k='run'; v=$before; a=@(A $b)} } else { $before='value'; $feed=(D $b) } }
    $runs+=@{n=[string]$n.GetCommandName(); op=[string]$n.InvocationOperator; a=@(A $n); before=$before; i=$i; feed=$feed} }
  elseif ($k -eq 'InvokeMember') { $m=''; if ((Kind $n.Member) -eq 'StringConstant') { $m=[string]$n.Member.Value }; $calls+=@{m=$m; o=(D $n.Expression); s=[bool]$n.Static} }
  elseif ($k -eq 'Type') { $types+=$n.TypeName.FullName } elseif ($k -eq 'TypeConstraint') { $types+=$n.TypeName.FullName }
  elseif ($k -eq 'AssignmentStatement') { $sets+=@{t=(D $n.Left); v=(D $n.Right); o=[string]$n.Operator; e=$(if ((Kind $n.Parent) -eq 'NamedBlock' -and $n.Parent.Parent -eq $ast) { $n.Extent.EndOffset } else { -1 })} }
  elseif ($k -eq 'ForEachStatement') { $sets+=@{t=(D $n.Variable); v=@{k='other'; v='each'; o=(D $n.Condition)}; o='Equals'} }
  elseif ($k -eq 'SwitchStatement') { if ([string]$n.Flags -match 'File') { $ops['SwitchFile']=1 } }
  elseif ($k -eq 'Unary') { $ops[[string]$n.TokenKind]=1; if ([string]$n.TokenKind -match 'PlusPlus|MinusMinus') { $sets+=@{t=(D $n.Child); v=@{k='const'; v='1'}; o='Equals'} } }
  elseif ($k -eq 'Variable') { $vars+=@{v=$n.VariablePath.UserPath; q=$n.VariablePath.IsDriveQualified; s=$n.Splatted} }
  elseif ($k -eq 'FileRedirection') { $files+=(D $n.Location) }
  elseif ($k -eq 'Binary') { $o=[string]$n.Operator; if ($o -eq 'As' -and $n.Right.GetType().Name -eq 'TypeExpressionAst') { $o='AsType' }; $ops[$o]=1 }
  elseif ($k -eq 'CommandExpression') { $says+=@{d=(D $n.Expression)} }
}
@{bad=@($bad).Count; kinds=@($kinds.Keys); runs=$runs; calls=$calls; types=$types; sets=$sets; vars=$vars; files=$files; ops=@($ops.Keys); says=$says} | ConvertTo-Json -Depth 30 -Compress
}
# the very first script loads half of PowerShell, which can take as long again as its start. That belongs to the start, not to the script of a job
try { $null=Facts '$a=@(Get-Date | Where-Object { $_.Year -gt 1 }); "$a"' } catch {}
[Console]::Out.WriteLine('ready')
while ($null -ne ($line=[Console]::In.ReadLine())) {
  $id,$text=$line.Split(' '); $json=''
  try { $json=Facts ([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($text))) } catch {}
  [Console]::Out.WriteLine($id+' '+[Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes([string]$json)))
}
