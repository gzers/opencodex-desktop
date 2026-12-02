param([ValidateSet('Prepare','Reopen')][string]$Mode='Prepare')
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
$private = Join-Path $profileDir 'team88-d641-normal-r1'
$program = Join-Path $private 'program'
$target = Join-Path $private 'U'
$baseline = Join-Path $profileDir 'team88-normal-private-r1'
$root = Join-Path $profileDir '.codex-desktop'
$anchor = Join-Path $root 'desktop'
$state = Join-Path $anchor 'manager-state'
$pointer = Join-Path $anchor 'manager-location.json'
$stamp = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffffffZ')
$result = [ordered]@{source='d6413dad2aecd6c7c8506a0e6cb0e4493ecf223e';mode=$Mode;accepted=$false;sid=$identity.User.Value;session=3;verified=0;activeRoot=$null;managerPid=$null;stage='preflight';firstError=$null}
try {
    $other = Get-Process -Id 20144
    if ($other.ProcessName -ine 'node' -or $other.SessionId -ne 1) {throw 'Other-session Node prerequisite changed.'}
    $existing = @(Get-Process -Name opencodex-desktop -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq 3 -and $_.Id -ne 23508 })
    if ($existing.Count) {throw 'Another Desktop is open in this session.'}
    foreach ($name in @('OPENCODEX_SANDBOX','OPENCODEX_SANDBOX_ROOT','OPENCODEX_HOME','CODEX_HOME','OPENCODEX_WINDOWS_SMOKE_CDP_PORT','WEBVIEW2_USER_DATA_FOLDER','WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS')) {
        if ([Environment]::GetEnvironmentVariable($name,'Process')) {throw ('Unexpected launch override: '+$name)}
    }
    foreach ($dir in @($profileDir,$baseline,$root,$anchor,$state)) {if (!(Get-PlainItem $dir).PSIsContainer) {throw 'Missing profile prerequisite.'}}
    Assert-Digest 'C:\Users\Public\ocx-team88-ec71-desktop-r1\receipts\normal-private-20261202T0213211581880Z.json' 'E9E55A9B2F81DA86C26A831FB7F3C613FE37CF9A818F5B527D5D181D94B5CB85'
    $binding=[IO.File]::ReadAllText((Get-PlainItem $pointer).FullName) | ConvertFrom-Json
    if ($binding.schemaVersion -ne 1) {throw 'Unknown pointer format.'}
    if (Test-SameLocalPath $binding.activeRoot $root) {$result.activeRoot='original'} elseif(Test-SameLocalPath $binding.activeRoot $target) {$result.activeRoot='U'} else {throw 'Unexpected active root.'}
    $rawPath = Read-UserPath
    $savedPath = [IO.File]::ReadAllText((Get-PlainItem (Join-Path $baseline 'user-path.json')).FullName) | ConvertFrom-Json
    foreach ($field in @('present','kind','value')) {if (![object]::Equals($savedPath.$field,$rawPath[$field])) {throw 'User PATH differs from saved baseline.'}}
    if (@(Get-Command ocx -CommandType Application -All -ErrorAction SilentlyContinue).Count) {throw 'Terminal resolution differs from baseline.'}
    $manifest = Join-Path $PSScriptRoot 'payload.json'
    Assert-Digest $manifest 'CCBF8575EA95102BF9FE44BBD89B443CC48A92DD1D490ABD6DA6F2DA5452923E'
    $rows=Get-Content -LiteralPath $manifest -Raw | ConvertFrom-Json
    if ($rows.Count -ne 10) {throw 'Unexpected manifest.'}
    if ($Mode -eq 'Prepare') {
        if ($result.activeRoot -ne 'original') {throw 'Original root required.'}
        foreach ($name in @($pointer,(Join-Path $state 'data-root.json'))) {
            $backup=Get-PlainItem (Join-Path $baseline ([IO.Path]::GetFileName($name)))
            Assert-Digest (Get-PlainItem $name).FullName (Get-FileHash -LiteralPath $backup.FullName).Hash
        }
        foreach ($leaf in @('terminal-cli.json','terminal-cli.pending.json')) {if (Get-PlainItem (Join-Path $state $leaf)) {throw 'Existing registration.'}}
        $result.stage='prepare'
        New-FixturePrivateDirectory $private
        New-FixturePrivateDirectory $program
        New-FixturePrivateDirectory $target
    } else {
        foreach ($dir in @($private,$program,$target)) {if (!(Get-PlainItem $dir).PSIsContainer) {throw 'Private fixture missing.'}}
    }
    $result.stage='verify-program'
    foreach ($row in $rows) {
        $dest=Join-Path $program $row.path
        if ($Mode -eq 'Prepare') {
            [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest)) | Out-Null
            [IO.File]::Copy((Join-Path (Join-Path $PSScriptRoot 'program') $row.path),$dest,$false)
        }
        if ((Get-PlainItem $dest).Length -ne $row.bytes) {throw 'Unexpected member length.'}
        Assert-Digest $dest $row.sha256
        $result.verified++
    }
    $result.stage='launch'
    $env:OCXD024_STATUS_TRACE='1'
    $manager=Start-Process -FilePath (Join-Path $program 'opencodex-desktop.exe') -WorkingDirectory $program -RedirectStandardOutput (Join-Path $private ("stdout-$stamp.log")) -RedirectStandardError (Join-Path $private ("stderr-$stamp.log")) -PassThru
    $result.managerPid=$manager.Id
    if ($manager.WaitForExit(1200)) {throw ('Desktop exited during launch, code '+$manager.ExitCode)}
    $result.stage='launched'
} catch {
    $result.firstError=$_.Exception.GetType().Name+' at line '+$_.InvocationInfo.ScriptLineNumber
    Write-Host $_.Exception.Message
}
Save-Receipt (Join-Path (Join-Path $PSScriptRoot 'receipts') ("launch-$stamp.json")) $result
if ($result.firstError) {Write-Host ('LAUNCH-FAILED '+$result.stage); exit 1}
Write-Host ('LAUNCH-OK PID='+$result.managerPid+' root='+$result.activeRoot+' target='+$target)