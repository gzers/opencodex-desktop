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
$report = [ordered]@{source='ec71fa48074b62bc91f2407a92eebe7bb9fbfd20';accepted=$false;sid=$identity.User.Value;session=(Get-Process -Id $PID).SessionId;utc=[datetime]::UtcNow.ToString('o');firstError=$null}
try {
    $commands = @(Get-Command -Name ocx -CommandType Application -All -ErrorAction SilentlyContinue)
    $report.pathCommandCount = $commands.Count
    $root = Join-Path $profileDir '.codex-desktop'
    $base = Get-PlainItem $root
    $anchor = Join-Path $root 'desktop'
    $desktop = if ($base) { Get-PlainItem $anchor }
    $pointer = if ($desktop) { Get-PlainItem (Join-Path $anchor 'manager-location.json') }
    $report.pointer = 'absent'
    if ($pointer) {
        if ($pointer.PSIsContainer -or $pointer.Length -gt 65536) { throw 'Unexpected pointer type or size.' }
        $binding = [IO.File]::ReadAllText($pointer.FullName) | ConvertFrom-Json
        if ($binding.schemaVersion -ne 1 -or ![IO.Path]::IsPathRooted($binding.activeRoot)) { throw 'Unexpected binding schema or location.' }
        $report.pointer = if (Test-SameLocalPath $binding.activeRoot $root) {'default'} else {'other-location'}
    }
    if ($desktop -and $report.pointer -ne 'other-location') {
        $state = Get-PlainItem (Join-Path $anchor 'manager-state')
        $report.defaultMetadataPresent = $false
        $report.defaultTerminalRegistrationPresent = $false
        $report.defaultTerminalTransactionPresent = $false
        if ($state) {
            $report.defaultMetadataPresent = [bool](Get-PlainItem (Join-Path $state.FullName 'data-root.json'))
            $registration = Get-PlainItem (Join-Path $state.FullName 'terminal-cli.json')
            $report.defaultTerminalRegistrationPresent = [bool]$registration
            $report.defaultTerminalTransactionPresent = [bool](Get-PlainItem (Join-Path $state.FullName 'terminal-cli.pending.json'))
            if ($registration) {
                if ($registration.PSIsContainer -or $registration.Length -gt 1048576) { throw 'Unexpected registration type or size.' }
                $record = [IO.File]::ReadAllText($registration.FullName) | ConvertFrom-Json
                $report.firstPathMatchesRecord = ($commands.Count -gt 0 -and (Test-SameLocalPath $commands[0].Path $record.commandPath))
                $report.recordProfileMatches = Test-SameLocalPath $record.context.userProfile $profileDir
                $report.recordDesktopMatches = Test-SameLocalPath $record.context.desktopRoot $anchor
            }
        }
    }
} catch { $report.firstError = $_.Exception.Message }
$name = 'normal-binding-r2-' + [datetime]::UtcNow.ToString('yyyyMMddTHHmmssfffffffZ') + '.json'
$bytes = [Text.Encoding]::UTF8.GetBytes(($report | ConvertTo-Json) + [Environment]::NewLine)
$file = [IO.File]::Open((Join-Path (Join-Path $PSScriptRoot 'receipts') $name), 'CreateNew', 'Write', 'Read')
try { $file.Write($bytes, 0, $bytes.Length) } finally { $file.Dispose() }
if ($report.firstError) { Write-Host "BINDING-FAILED $name"; exit 1 }
Write-Host "BINDING-OK $name"
