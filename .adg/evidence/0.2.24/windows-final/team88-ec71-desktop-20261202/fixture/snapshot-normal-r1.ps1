$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$profileDir = [Environment]::GetFolderPath('UserProfile')
if ($identity.User.Value -ne 'S-1-5-21-587408064-856152790-2583328096-1003' -or
    $profileDir -ine 'C:\Users\marenben' -or
    @($identity.Groups | ForEach-Object Value) -contains 'S-1-5-32-544') {
    throw 'Use the existing marenben ordinary desktop.'
}
function Test-SameLocalPath([string]$Left, [string]$Right) {
    $names = [Collections.Generic.List[string]]::new()
    foreach ($name in @($Left, $Right)) {
        $plain = $name
        if ($plain.StartsWith('\\?\', [StringComparison]::Ordinal)) { $plain = $plain.Substring(4) }
        if ($plain -notmatch '^[A-Za-z]:\\') { return $false }
        $plain = $plain.TrimEnd('\')
        if ($plain.Length -gt 2) {
            foreach ($part in $plain.Substring(3).Split('\')) {
                if (!$part -or $part -match '[ .]$|[<>:"/|?*\x00-\x1f]') { return $false }
            }
        }
        $names.Add($plain)
    }
    return [string]::Equals($names[0], $names[1], [StringComparison]::OrdinalIgnoreCase)
}
function Get-PlainItem([string]$Path) {
    try { $item = Get-Item -LiteralPath $Path -Force -ErrorAction Stop }
    catch [System.Management.Automation.ItemNotFoundException] { return $null }
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Unexpected reparse point.' }
    return $item
}
function New-FixturePrivateDirectory([string]$Path) {
    if (Test-Path -LiteralPath $Path) { throw "Fixture directory already exists: $Path" }
    $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    $sddl = "O:${sid}D:P(A;OICI;FA;;;${sid})(A;OICI;FA;;;SY)"
    $security = [Security.AccessControl.DirectorySecurity]::new()
    $security.SetSecurityDescriptorSddlForm($sddl)
    [IO.Directory]::CreateDirectory($Path, $security) | Out-Null
    $actual = (Get-Acl -LiteralPath $Path).GetSecurityDescriptorSddlForm([Security.AccessControl.AccessControlSections]'Owner,Access')
    $expected = $security.GetSecurityDescriptorSddlForm([Security.AccessControl.AccessControlSections]'Owner,Access')
    if ($actual -cne $expected) { throw "Unexpected private ACL on fixture directory: $Path" }
}
function Save-Receipt([string]$Path, $Data) {
    $bytes = [Text.Encoding]::UTF8.GetBytes(($Data | ConvertTo-Json -Depth 16) + [Environment]::NewLine)
    $stream = [IO.File]::Open($Path, 'CreateNew', 'Write', 'Read')
    try { $stream.Write($bytes, 0, $bytes.Length) } finally { $stream.Dispose() }
}
function Assert-Digest([string]$Path, [string]$Hash) {
    if ((Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash -ine $Hash) { throw ('Digest mismatch: ' + $Path) }
}
if ((Get-Process -Id $PID).SessionId -ne 3 -or ![Environment]::UserInteractive) { throw 'Use the original interactive session 3.' }
function Read-UserPath {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment')
    try {
        if ($null -eq $key -or $key.GetValueNames() -inotcontains 'Path') { return [ordered]@{present=$false;kind=$null;value=$null} }
        $kind = [string]$key.GetValueKind('Path')
        if ($kind -notin @('String','ExpandString')) { throw 'Unexpected PATH value kind.' }
        return [ordered]@{present=$true;kind=$kind;value=$key.GetValue('Path',$null,'DoNotExpandEnvironmentNames')}
    } finally { if ($key) { $key.Dispose() } }
}
$run = 'team88-normal-private-r1'
$private = Join-Path $profileDir $run
$receipts = Join-Path $PSScriptRoot 'receipts'
$report = [ordered]@{source='ec71fa48074b62bc91f2407a92eebe7bb9fbfd20';sid=$identity.User.Value;session=(Get-Process -Id $PID).SessionId;accepted=$false;privateCreated=$false;bindingSnapshotVerified=$false;pathSnapshotVerified=$false;payloadFilesVerified=0;stage='baseline';firstError=$null}
try {
    Assert-Digest (Join-Path $receipts 'normal-binding-r2-20261202T0138556359270Z.json') 'CF077F07D9792D576CE837B90ADD6111609F3DF4C7D9D2EB05A6F2998FD2C7BA'
    $root = Join-Path $profileDir '.codex-desktop'
    $anchor = Join-Path $root 'desktop'
    $state = Join-Path $anchor 'manager-state'
    foreach ($dir in @($profileDir,$root,$anchor,$state)) { if (!(Get-PlainItem $dir).PSIsContainer) { throw 'Missing baseline directory.' } }
    $pointer = Join-Path $anchor 'manager-location.json'
    $metadata = Join-Path $state 'data-root.json'
    foreach ($name in @($pointer,$metadata)) { $item = Get-PlainItem $name; if (!$item -or $item.PSIsContainer -or $item.Length -gt 1048576) { throw 'Invalid baseline file.' } }
    $baseline = [IO.File]::ReadAllText($pointer) | ConvertFrom-Json
    if ($baseline.schemaVersion -ne 1 -or !(Test-SameLocalPath $baseline.activeRoot $root)) { throw 'Default binding changed.' }
    foreach ($leaf in @('terminal-cli.json','terminal-cli.pending.json')) { if (Get-PlainItem (Join-Path $state $leaf)) { throw 'Terminal registration changed.' } }
    if (@(Get-Command ocx -CommandType Application -All -ErrorAction SilentlyContinue).Count) { throw 'Terminal resolution changed.' }
    $report.stage = 'snapshot'
    New-FixturePrivateDirectory $private
    $report.privateCreated = $true
    foreach ($name in @($pointer,$metadata)) {
        $dest = Join-Path $private ([IO.Path]::GetFileName($name))
        [IO.File]::Copy($name,$dest,$false)
        Assert-Digest $dest (Get-FileHash -LiteralPath $name).Hash
    }
    $report.bindingSnapshotVerified=$true
    $rawPath = Read-UserPath
    $pathFile = Join-Path $private 'user-path.json'
    Save-Receipt $pathFile $rawPath
    $savedPath = [IO.File]::ReadAllText($pathFile) | ConvertFrom-Json
    $currentPath = Read-UserPath
    foreach ($field in @('present','kind','value')) { if (![object]::Equals($savedPath.$field,$currentPath[$field])) { throw 'PATH snapshot mismatch.' } }
    $report.pathSnapshotVerified=$true
    $report.stage = 'payload'
    $manifest = Join-Path $PSScriptRoot 'payload.json'
    Assert-Digest $manifest 'BB0902D25573B9DC5DCC6299220D9186CB343D27D32470635BF768F85A148B5C'
    $rows = Get-Content -LiteralPath $manifest -Raw | ConvertFrom-Json
    if ($rows.Count -ne 10) { throw 'Unexpected manifest size.' }
    $program = Join-Path $private 'program'
    New-FixturePrivateDirectory $program
    foreach ($row in $rows) {
        $dest = Join-Path $program $row.path
        [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest)) | Out-Null
        [IO.File]::Copy((Join-Path (Join-Path $PSScriptRoot 'program') $row.path),$dest,$false)
        if ((Get-Item -LiteralPath $dest).Length -ne $row.bytes) { throw 'Payload size mismatch.' }
        Assert-Digest $dest $row.sha256
        $report.payloadFilesVerified++
    }
    $report.stage='complete'
} catch { $report.firstError=$_.Exception.GetType().Name + ' at line ' + $_.InvocationInfo.ScriptLineNumber; Write-Host $_.Exception.Message }
$name='normal-private-' + [datetime]::UtcNow.ToString('yyyyMMddTHHmmssfffffffZ') + '.json'
Save-Receipt (Join-Path $receipts $name) $report
if ($report.firstError) { Write-Host "SNAPSHOT-FAILED $name"; exit 1 }
Write-Host "SNAPSHOT-OK $name"
