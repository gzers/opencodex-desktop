$ErrorActionPreference = 'Stop'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
if ($identity.User.Value -ne 'S-1-5-21-587408064-856152790-2583328096-1003' -or (Get-Process -Id $PID).SessionId -ne 3 -or @($identity.Groups | ForEach-Object Value) -contains 'S-1-5-32-544') { throw 'Open ordinary PowerShell on the existing marenben desktop.' }
$sandbox = Join-Path ([Environment]::GetFolderPath('UserProfile')) 'ocx-team88-ec71-fresh-20261202T0046378209324Z'
$manager = Get-Process -Id 23508
if ($manager.SessionId -ne 3 -or $manager.Path -ine (Join-Path $sandbox 'program\opencodex-desktop.exe')) {throw 'Original Desktop is unavailable'}
$other = Get-Process -Id 20144
if ($other.SessionId -ne 1 -or $other.ProcessName -ine 'node') {throw 'Original Node is unavailable'}
$listener = @(Get-NetTCPConnection -State Listen -LocalPort 59448)
if ($listener.Count -ne 1 -or $listener[0].LocalAddress -ne '127.0.0.1') {throw 'Unexpected Desktop observer listener'}
$ancestor = [int]$listener[0].OwningProcess
for ($hop=0; $hop -lt 12 -and $ancestor -ne $manager.Id; $hop++) {
    $process = Get-CimInstance Win32_Process -Filter "ProcessId=$ancestor"
    if (!$process -or $process.SessionId -ne 3 -or !$process.ParentProcessId) {throw 'Cannot verify Desktop observer ancestry'}
    $ancestor = [int]$process.ParentProcessId
}
if ($ancestor -ne $manager.Id) {throw 'Unexpected Desktop observer ancestry'}
$selection = Get-Content -Raw -LiteralPath (Join-Path $sandbox 'program/runtime/current.json') | ConvertFrom-Json
if ($selection.version -ne '2.99.0' -or $selection.imageSha256 -ne 'ab9314d3df4475481736245580b24a4d1a6fa52e8030512d9afc9340b6d6c3b6') {throw 'Unexpected runtime selection'}
$hashes = @{
 'observe-ready-pending-r2.mjs'='AB3C9D6DD63079FB3772948131B264753B711B3189767FF653386B05F27C14AD'
 'observer-node.exe'='5CBA0EA928508C65DDADEFC0681D2FB6D95F1F3BEEA4428F04397631140EE8E5'
 'windows-cdp.mjs'='9426B6DEED269C9000A6A242358DA9AA16676675E1A4814C7A430CC124C85C60'
 'team88-stage-pending.exe'='F9D3653215774B2B8EEF7FCEC132FD902966BA2B2E5A6A20412CB49FB105FFD4'
}
foreach ($file in $hashes.Keys) {
    if ((Get-FileHash -LiteralPath (Join-Path $PSScriptRoot $file)).Hash -ne $hashes[$file]) {throw "Unexpected digest for $file"}
}
$report = Join-Path $PSScriptRoot ('receipts/ready-pending-r2-' + [datetime]::UtcNow.ToString('yyyyMMddTHHmmssfffffffZ') + '.json')
$env:NODE_OPTIONS = $null
& (Join-Path $PSScriptRoot 'observer-node.exe') (Join-Path $PSScriptRoot 'observe-ready-pending-r2.mjs') 'http://127.0.0.1:59448' $sandbox $report
$code = $LASTEXITCODE
Write-Host "READY-PENDING exit=$code receipt=$report"
exit $code
