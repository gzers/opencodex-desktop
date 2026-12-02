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

$session = (Get-Process -Id $PID).SessionId
$stamp = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffffffZ')
$out = Join-Path $PSScriptRoot 'receipts'
$target = Join-Path $profileDir 'codex-desktop'
$original = Join-Path $profileDir '.codex-desktop'
$pointer = Join-Path $original 'desktop\manager-location.json'
$program = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Programs\OpenCodeX-TEAM88-7e2d'
$r = [ordered]@{source='7e2d2cd35b47d60c64224d0314954a1d514cd9fd';sid=$identity.User.Value;session=$session;stage='preflight';accepted=$false;firstError=$null}
function Read-Binding {
    $item = Get-PlainItem $pointer
    if (!$item) { return $null }
    $v = [IO.File]::ReadAllText($item.FullName) | ConvertFrom-Json
    if ($v.schemaVersion -ne 1 -or !$v.activeRoot) {throw 'Unrecognized binding.'}
    return $v.activeRoot
}
function Start-Manager {
    $p = Start-Process -FilePath (Join-Path $program 'opencodex-desktop.exe') -WorkingDirectory $program -PassThru
    if ($p.WaitForExit(1200)) {throw ('Desktop exited at launch: ' + $p.ExitCode)}
    return $p
}
try {
    if (![Environment]::UserInteractive) {throw 'Use the interactive desktop.'}
    if (@(Get-Process -Name opencodex-desktop -ErrorAction SilentlyContinue | Where-Object SessionId -eq $session).Count) {throw 'Exit Desktop from the tray first.'}
    foreach ($name in @('OPENCODEX_SANDBOX','OPENCODEX_SANDBOX_ROOT','OPENCODEX_HOME','CODEX_HOME','OPENCODEX_WINDOWS_SMOKE_CDP_PORT','WEBVIEW2_USER_DATA_FOLDER','WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS')) {
        if ([Environment]::GetEnvironmentVariable($name,'Process')) {throw ('Unexpected launch override: '+$name)}
    }
    $r.before=Read-Binding
    if ($r.before -and !(Test-SameLocalPath $r.before $original) -and !(Test-SameLocalPath $r.before $target)) {throw 'Unrecognized initial root.'}
    $already=$r.before -and (Test-SameLocalPath $r.before $target)
    Assert-Digest (Join-Path $PSScriptRoot 'payload.json') 'D0CE2D8C0EC6E05B47DF363130ED89B4A05EFCE07BBBF6DB54F2B28538CBBF27'
    Assert-Digest (Join-Path $PSScriptRoot 'lease-test.exe') '11402586304EF728C49E5F4F8831FA7F98D4F250048160EB7DD5AFDA6CADFB9A'
    $rows = Get-Content (Join-Path $PSScriptRoot 'payload.json') -Raw | ConvertFrom-Json
    $r.stage='prepare-program'
    $existing = Get-PlainItem $program
    if (!$existing) {New-FixturePrivateDirectory $program}
    foreach ($row in $rows) {
        $dest = Join-Path $program $row.path
        if (!$existing) {
            [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dest)) | Out-Null
            [IO.File]::Copy((Join-Path (Join-Path $PSScriptRoot 'program') $row.path),$dest)
        }
        Assert-Digest (Get-PlainItem $dest).FullName $row.sha256
    }
    $r.stage='lease-regression'
    $stdout=Join-Path $out "lease-$stamp.stdout.log"
    $stderr=Join-Path $out "lease-$stamp.stderr.log"
    $previousInput=$env:OCXD024_NATIVE_INPUT
    try {
        $env:OCXD024_NATIVE_INPUT=Join-Path $program 'runtime-bundle'
        Write-Host 'Checking fresh and pending bindings with the bundled runtime...'
        $test=Start-Process -FilePath (Join-Path $PSScriptRoot 'lease-test.exe') -ArgumentList 'team88_binding_lease_checks_fresh_and_pending_without_enabling_start --ignored --nocapture --test-threads=1' -Wait -PassThru -WindowStyle Hidden -RedirectStandardOutput $stdout -RedirectStandardError $stderr
        $r.testExit=$test.ExitCode
    } finally {$env:OCXD024_NATIVE_INPUT=$previousInput}
    if ($r.testExit -ne 0 -or !(Select-String -LiteralPath $stdout -Pattern 'test result: ok\. 1 passed; 0 failed;')) {throw 'Binding regression failed; see lease stdout/stderr.'}
    if (!(Get-PlainItem $target)) {New-FixturePrivateDirectory $target}
    $r.stage='settings-save'
    if (!$already) {
        $manager=Start-Manager
        $r.firstPid=$manager.Id
        Write-Host "In Settings save the user configuration root as $target. After a successful save, exit Desktop from its tray menu."
        $reply=Read-Host 'Press Enter after Desktop exits, or type the first error now'
        if ($reply) {throw $reply}
        if (!$manager.WaitForExit(5000)) {throw 'Desktop still running after operator exit.'}
        $r.firstExit=$manager.ExitCode
        if ($manager.ExitCode -ne 0) {throw 'Desktop exited abnormally.'}
    }
    $r.afterSave=Read-Binding
    if (!$r.afterSave -or !(Test-SameLocalPath $r.afterSave $target)) {throw 'Saved pointer does not identify requested target.'}
    $r.switchedThisRun=!$already
    $r.stage='reopen'
    $manager=Start-Manager
    $r.reopenedPid=$manager.Id
    Write-Host 'Keep Desktop open. In Settings open the full path details and capture the three CURRENT paths.'
    $reply=Read-Host 'Press Enter after reading the current paths, or type the error'
    if ($reply) {throw $reply}
    if ($manager.HasExited) {throw 'Reopened Desktop exited.'}
    $r.reopenedBinding=Read-Binding
    if (!(Test-SameLocalPath $r.reopenedBinding $target)) {throw 'Reopened binding differs.'}
    $cfg=(Get-PlainItem (Join-Path $target 'desktop\manager-state\data-root.json'))
    $r.configHash=(Get-FileHash -LiteralPath $cfg.FullName).Hash
    $r.config=Get-Content -LiteralPath $cfg.FullName -Raw | ConvertFrom-Json
    $r.homeDirectoryExists=[bool](Get-PlainItem (Join-Path $target 'opencodex\home'))
    $r.stage='await-path-screenshot'
} catch { $r.firstError=$_.Exception.Message;Write-Host ('First error: '+$r.firstError) }
Save-Receipt (Join-Path $out "binding-$stamp.json") $r
if ($r.firstError) {Write-Host "BINDING-FAILED $stamp";exit 1}
Write-Host "BINDING-READBACK $stamp"
