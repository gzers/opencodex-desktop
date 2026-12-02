param([switch]$ResumeSaved)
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
$program = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Programs\OpenCodeX-TEAM88-7e2d-clean-r1'
$r = [ordered]@{source='a07fa21b0baf4c8d469c11ce77689799232e7c84';sid=$identity.User.Value;session=$session;stage='preflight';accepted=$false;firstError=$null}
function Read-Binding {
    $item = Get-PlainItem $pointer
    if (!$item) { return $null }
    $v = [IO.File]::ReadAllText($item.FullName) | ConvertFrom-Json
    if ($v.schemaVersion -ne 1 -or !$v.activeRoot) {throw 'Unrecognized binding.'}
    return $v.activeRoot
}
function Start-Manager {
    $script:launchStderr=Join-Path $out ('switch-a07f-'+$stamp+'-'+[Guid]::NewGuid().ToString('N')+'.stderr.log')
    $p = Start-Process -RedirectStandardError $launchStderr -FilePath (Join-Path $program 'opencodex-desktop.exe') -WorkingDirectory $program -PassThru
    # Windows PowerShell 5.1 can return a Process without a usable ExitCode.
    $observed = [Diagnostics.Process]::GetProcessById($p.Id)
    $null = $observed.Handle
    if ($observed.WaitForExit(1200)) {throw ('Desktop exited at launch: ' + $observed.ExitCode)}
    return $observed
}
function Assert-Quiet {
    $names = @('opencodex-desktop','ocx','ocxd','node','bun','opencodex','opencode')
    $busy = @(Get-Process | Where-Object { $_.SessionId -eq $session -and $names -contains $_.ProcessName })
    if ($busy.Count) {throw ('Test session still has runtime processes: ' + (($busy | ForEach-Object { $_.ProcessName + ' ' + $_.Id }) -join ', '))}
}
function Assert-PlainChain([string]$Path) {
    $item = [IO.DirectoryInfo]::new($Path)
    while ($item) { $null = Get-PlainItem $item.FullName; $item = $item.Parent }
}

$r.binarySha256='6799423B0864FE996A78862BDAB6B1179D5CD388201AB8A46DC398D804AE737B'
$r.kind='ordinary-account development build, binding only'
$exe=Join-Path $program 'opencodex-desktop.exe'
$newHash='6799423B0864FE996A78862BDAB6B1179D5CD388201AB8A46DC398D804AE737B'
$oldHash='C79FB902B4EE9665DEB982CBB8A3F5ADFA0C4F0FAB020761C3F5A0F2D67AB35E'
$fixed=Join-Path $PSScriptRoot 'desktop-a07f.exe'
$log=Join-Path $original 'desktop\logs\app.log'
try {
    if (!$session -or ![Environment]::UserInteractive) {throw 'Use the ordinary interactive desktop.'}
    foreach($key in @('OPENCODEX_SANDBOX','OPENCODEX_SANDBOX_ROOT','OPENCODEX_HOME','CODEX_HOME','OPENCODEX_WINDOWS_SMOKE_CDP_PORT','WEBVIEW2_USER_DATA_FOLDER','WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS')) {
        if ([Environment]::GetEnvironmentVariable($key,'Process')) {throw ('Unexpected test override: '+$key)}
    }
    foreach($path in @($target,$original,$pointer,$exe,$log)) {Assert-PlainChain $path}
    $r.before=Read-Binding
    if (!(Test-SameLocalPath $r.before $original) -and !(Test-SameLocalPath $r.before $target)) {throw 'Unexpected initial root.'}
    Assert-Digest $fixed $newHash
    Assert-Digest (Join-Path $PSScriptRoot 'payload.json') 'D0CE2D8C0EC6E05B47DF363130ED89B4A05EFCE07BBBF6DB54F2B28538CBBF27'
    foreach($row in (Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'payload.json') | ConvertFrom-Json)) {
        if($row.path -ne 'opencodex-desktop.exe') { $p=Join-Path $program $row.path; Assert-PlainChain $p; Assert-Digest $p $row.sha256 }
    }
    $installedHash=(Get-FileHash -LiteralPath $exe).Hash
    if ($installedHash -notin @($oldHash,$newHash)) {throw 'Unexpected test Desktop binary.'}
    if ($ResumeSaved) {
        $r.stage='resume-saved-binding'
        $r.priorReceipt='switch-a07f-20261202T1242529915443Z.json'
        $prior=Get-Content -Raw -LiteralPath (Join-Path $out $r.priorReceipt) | ConvertFrom-Json
        if ($prior.source -ne $r.source -or $prior.sid -ne $r.sid -or $installedHash -ne $newHash -or
            !(Test-SameLocalPath $prior.afterSave $target) -or !(Test-SameLocalPath $r.before $target)) {
            throw 'Saved root or development build differs from the recorded save.'
        }
    }
    $existing=@(Get-Process opencodex-desktop -ErrorAction SilentlyContinue | Where-Object SessionId -eq $session)
    if ($existing.Count) {
        if ($existing.Count -ne 1 -or !(Test-SameLocalPath $existing[0].Path $exe)) {throw 'Unexpected Desktop in this session.'}
        if ($ResumeSaved) {
            if ($existing[0].Id -eq $prior.firstPid) {throw 'Original Desktop PID still present.'}
        } else {
            $r.previousPid=$existing[0].Id
            Write-Host 'Exit the existing test Desktop via its tray menu. Waiting for exit...'
            if (!$existing[0].WaitForExit(900000)) {throw 'Old test Desktop still running.'}
        }
    }
    if (!$ResumeSaved) {Assert-Quiet}
    if ($installedHash -eq $oldHash) {
        $tmp=Join-Path $program ('desktop-a07f-'+$stamp+'.tmp'); $backup=Join-Path $program ('desktop-4870-'+$stamp+'.bak')
        if ((Get-PlainItem $tmp) -or (Get-PlainItem $backup)) {throw 'Existing staging file.'}
        [IO.File]::Copy($fixed,$tmp,$false); Assert-Digest $tmp $newHash
        [IO.File]::Replace($tmp,$exe,$backup); $r.previousExeBackup=$backup; Assert-Digest $backup $oldHash
    }
    Assert-Digest $exe $newHash
    $oldLines=if (Test-Path -LiteralPath $log) {@(Get-Content -LiteralPath $log).Count} else {0}
    if ($ResumeSaved -and $existing.Count) { $manager=$existing[0] }
    else { $manager=Start-Manager }
    $r.firstPid=$manager.Id
    if (!(Test-SameLocalPath $r.before $target)) {
        $r.stage='save'

        Write-Host ('Once preparation is ready, select and confirm this root in Settings: '+$target)
        $until=[datetime]::UtcNow.AddMinutes(15)
        while (!(Test-SameLocalPath (Read-Binding) $target)) {
            if ($manager.HasExited) {throw 'Desktop exited before saving.'}
            $reason=Get-Content -LiteralPath $log | Select-Object -Skip $oldLines | Select-String 'switch_data_root blocked:' | Select-Object -First 1
            if (!$reason -and (Test-Path -LiteralPath $launchStderr)) {$reason=Select-String -LiteralPath $launchStderr -Pattern 'switch_data_root blocked:' | Select-Object -First 1}
            if ($reason) {throw $reason.Line}
            if ([datetime]::UtcNow -gt $until) {throw 'Timed out waiting for saved pointer.'}
            Start-Sleep -Milliseconds 700
        }
        $r.afterSave=Read-Binding
        Write-Host 'Saved. Exit Desktop from the tray. The script will reopen it.'
        if (!$manager.WaitForExit(900000)) {throw 'Desktop still running after save.'}
        $r.exitAfterSave=$manager.ExitCode
        if ($null -eq $r.exitAfterSave) {throw 'Desktop exit code was not captured.'}
        if ($r.exitAfterSave -ne 0) {throw ('Desktop exit code: ' + $r.exitAfterSave)}
        $manager=Start-Manager
    }
    $r.stage='verify-reopened-paths'; $r.reopenedPid=$manager.Id
    $r.reopenedBinding=Read-Binding
    if (!(Test-SameLocalPath $r.reopenedBinding $target)) {throw 'Reopened binding differs.'}
    $reply=Read-Host 'In reopened Settings, open full paths and click Copy full paths, then press Enter here or type the first error'
    if ($reply) {throw $reply}; if ($manager.HasExited) {throw 'Reopened Desktop exited.'}
    $rows=@((Get-Clipboard -Raw) -split '\r?\n'); $expected=@($target,(Join-Path $target 'desktop'),(Join-Path $target 'opencodex\home'))
    for ($i=0;$i -lt 3;$i++) {
        if ($rows.Count -le $i -or !(Test-SameLocalPath $rows[$i] $expected[$i])) {throw ('Displayed path differs at row '+($i+1))}
        if (!(Get-PlainItem $expected[$i]).PSIsContainer) {throw 'Expected directory missing.'}
    }
    $r.guiPaths=$rows[0..2]; $r.stage='paths-verified'; $r.leftOpenPid=$manager.Id; $r.accepted=$true
} catch { $r.firstError=$_.Exception.Message; Write-Host ('First error: '+$r.firstError) }
if ($null -ne (Get-Variable oldLines -ErrorAction SilentlyContinue) -and (Test-Path -LiteralPath $log)) {
    $r.events=@(Get-Content -LiteralPath $log | Select-Object -Skip $oldLines | Select-String 'startup version=|integrated runtime|switch_data_root blocked:' | ForEach-Object Line)
}
Save-Receipt (Join-Path $out ('switch-a07f-'+$stamp+'.json')) $r
if ($r.firstError) {Write-Host ('SWITCH-FAILED '+$stamp); exit 1}; Write-Host ('SWITCH-VERIFIED '+$stamp)
