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
    if ($session -ne 3 -or ![Environment]::UserInteractive) {throw 'Use the original ordinary desktop session.'}
    foreach ($name in @('OPENCODEX_SANDBOX','OPENCODEX_SANDBOX_ROOT','OPENCODEX_HOME','CODEX_HOME','OPENCODEX_WINDOWS_SMOKE_CDP_PORT','WEBVIEW2_USER_DATA_FOLDER','WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS')) {
        if ([Environment]::GetEnvironmentVariable($name,'Process')) {throw ('Unexpected launch override: '+$name)}
    }
    Assert-Digest (Join-Path $out 'binding-20261202T0703460637449Z.json') '60A17E0BE60F3824AB8F0E21CCE611C61E9583233C6CB792394245B2046A8CA1'
    Assert-Digest (Join-Path $PSScriptRoot 'payload.json') 'D0CE2D8C0EC6E05B47DF363130ED89B4A05EFCE07BBBF6DB54F2B28538CBBF27'
    foreach ($row in (Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'payload.json') | ConvertFrom-Json)) {
        Assert-Digest (Get-PlainItem (Join-Path $program $row.path)).FullName $row.sha256
    }
    $r.priorReceipt='binding-20261202T0703460637449Z.json'
    $r.before=Read-Binding
    if (!(Test-SameLocalPath $r.before $original) -and !(Test-SameLocalPath $r.before $target)) {throw 'Unexpected initial binding.'}
    $managers=@(Get-Process -Name opencodex-desktop -ErrorAction SilentlyContinue | Where-Object SessionId -eq $session)
    $manager=$null
    if ($managers.Count) {
        if ($managers.Count -ne 1 -or $managers[0].Id -ne 156068 -or !(Test-SameLocalPath $managers[0].Path (Join-Path $program 'opencodex-desktop.exe'))) {throw 'Unexpected Desktop instance in this session.'}
        $manager=$managers[0]
        $null=$manager.Handle
    }
    if (!(Test-SameLocalPath $r.before $target)) {
        if (!$manager) {$manager=Start-Manager}
        $r.stage='save-in-settings'
        Write-Host "Save this root in Settings: $target"
        $reply=Read-Host 'After saving, press Enter here or type the displayed error'
        if ($reply) {throw $reply}
    }
    $r.afterSave=Read-Binding
    if (!(Test-SameLocalPath $r.afterSave $target)) {throw 'Saved pointer does not identify requested target.'}
    $r.stage='tray-exit'
    if ($manager) {
        $r.exitObservedPid=$manager.Id
        Write-Host 'Exit Desktop from its tray menu now. Waiting for process exit (up to 15 minutes)...'
        if (!$manager.WaitForExit(900000)) {throw 'Desktop did not exit during operator window.'}
        $r.exitObserved=$true
        $r.exitCode=$manager.ExitCode
        if ($null -ne $r.exitCode -and $r.exitCode -ne 0) {throw 'Desktop exited abnormally.'}
    } else {$r.exitObserved=$false}
    if (@(Get-Process -Name opencodex-desktop -ErrorAction SilentlyContinue | Where-Object SessionId -eq $session).Count) {throw 'Another Desktop is still running.'}
    $r.stage='reopen'
    $manager=Start-Manager
    $r.reopenedPid=$manager.Id
    $reply=Read-Host 'In reopened Settings open full paths and click Copy full paths. Then press Enter here or type the error'
    if ($reply) {throw $reply}
    if ($manager.HasExited) {throw 'Reopened Desktop exited.'}
    $r.reopenedBinding=Read-Binding
    if (!(Test-SameLocalPath $r.reopenedBinding $target)) {throw 'Reopened binding differs.'}
    $lines=@((Get-Clipboard -Raw) -split '\r?\n')
    $expected=@($target,(Join-Path $target 'desktop'),(Join-Path $target 'opencodex\home'))
    for ($i=0;$i -lt 3;$i++) {
        if ($lines.Count -le $i -or !(Test-SameLocalPath $lines[$i] $expected[$i])) {throw ('Copied current path mismatch, row ' + ($i+1))}
        if (!(Get-PlainItem $expected[$i]).PSIsContainer) {throw 'Expected directory missing.'}
    }
    $r.guiPaths=$lines[0..2]
    $cfg=Get-PlainItem (Join-Path $target 'desktop\manager-state\data-root.json')
    $r.configHash=(Get-FileHash -LiteralPath $cfg.FullName).Hash
    $r.stage='paths-verified'
} catch {$r.firstError=$_.Exception.Message;Write-Host ('First error: '+$r.firstError)}
Save-Receipt (Join-Path $out "continue-$stamp.json") $r
if ($r.firstError) {Write-Host "BINDING-FAILED $stamp";exit 1}
Write-Host "BINDING-READBACK $stamp"
