$ErrorActionPreference = 'Stop'
$stamp = '20261202T0046378209324Z'
$run = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot "receipts/team88-ec71-$stamp.json") | ConvertFrom-Json
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$session = (Get-Process -Id $PID).SessionId
if ($identity.User.Value -ne 'S-1-5-21-587408064-856152790-2583328096-1003' -or $session -ne 3) { throw 'Run on the original marenben desktop.' }
$root = Join-Path ([Environment]::GetFolderPath('UserProfile')) "ocx-team88-ec71-fresh-$stamp"
if ($root -ine $run.sandbox) { throw 'Receipt root mismatch' }
$facts = [ordered]@{ source=$run.source; capturedUtc=[datetime]::UtcNow.ToString('o'); sandbox=$root; session=$session; managerPid=$run.managerPid; accepted=$false }
foreach ($relative in 'program/runtime/current.json','data/desktop/logs/app.log','manager-stderr.log') {
  $target = Join-Path $root $relative
  try {
    $facts[$relative] = if (Test-Path -LiteralPath $target -PathType Leaf) { @(Get-Content -LiteralPath $target -Tail 120 -Encoding UTF8) } else { $null }
  } catch { $facts[$relative] = @{readError=$_.Exception.Message} }
}
$manager = Get-Process -Id $run.managerPid -ErrorAction SilentlyContinue
$facts.managerImage = if ($manager) { $manager.Path } else { $null }
$name = 'r2-readback-' + [datetime]::UtcNow.ToString('yyyyMMddTHHmmssfffffffZ') + '.json'
$file = [IO.File]::Open((Join-Path $PSScriptRoot ('receipts/' + $name)), 'CreateNew', 'Write', 'None')
try { $bytes = [Text.Encoding]::UTF8.GetBytes(($facts | ConvertTo-Json -Depth 6)); $file.Write($bytes,0,$bytes.Length) } finally { $file.Dispose() }
Write-Host ('READBACK-OK ' + $name)
