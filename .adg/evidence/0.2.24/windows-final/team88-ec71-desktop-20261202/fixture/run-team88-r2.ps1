$ErrorActionPreference = 'Stop'
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$session = (Get-Process -Id $PID).SessionId
$profileDirectory = [Environment]::GetFolderPath('UserProfile')
if ($identity.User.Value -cne 'S-1-5-21-587408064-856152790-2583328096-1003' -or
    @($identity.Groups | ForEach-Object Value) -contains 'S-1-5-32-544' -or
    $session -eq 0 -or -not [Environment]::UserInteractive -or
    $profileDirectory -ine 'C:/Users/marenben'.Replace('/',[IO.Path]::DirectorySeparatorChar)) {
    throw 'Run from the existing marenben desktop in ordinary PowerShell.'
}
$fixture = $PSScriptRoot
$receipts = Join-Path $fixture 'receipts'
$stamp = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffffffZ')
$name = 'team88-ec71-'  + $stamp
$sandbox = Join-Path $profileDirectory ('ocx-team88-ec71-fresh-' + $stamp)
$program = Join-Path $sandbox 'program'
$resultPath = Join-Path $receipts ($name + '.json')
$report = [ordered]@{
    source = 'ec71fa48074b62bc91f2407a92eebe7bb9fbfd20'; accepted = $false
    token = $identity.Name; sid = $identity.User.Value; session = $session; sandbox = $sandbox
    managerSha256 = '39D42F4307248A55749DB4E62F15209F78EF279CF9F2D347E4A2E0D3B5B0F57E'; diagnosticOnly = $true; launchRequestedUtc = $null; managerPid = $null; observerExitCode = $null; firstError = $null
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
function Read-Log([string]$Path) {
    if (!(Test-Path -LiteralPath $Path -PathType Leaf)) { return $null }
    $share = [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete
    $stream = [IO.File]::Open($Path, 'Open', 'Read', $share)
    try {
        if ($stream.Length -gt 1048576) { throw 'Log exceeds 1 MiB' }
        $reader = [IO.StreamReader]::new($stream)
        try { $reader.ReadToEnd() } finally { $reader.Dispose() }
    } finally { $stream.Dispose() }
}
function Path-Digest {
    $value=[Environment]::GetEnvironmentVariable('Path','User')
    if ($null -eq $value) { return 'absent' }
    $sha=[Security.Cryptography.SHA256]::Create()
    try { [BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($value))).Replace('-','') } finally { $sha.Dispose() }
}
try {
    $report.pathBefore=Path-Digest
    $other=Get-Process -Id 20144
    if ($other.ProcessName -ine 'node' -or $other.SessionId -ne 1 -or $other.SessionId -eq $session) { throw 'Required other-session node is absent.' }
    $report.otherNode=@{pid=$other.Id;session=$other.SessionId;name=$other.ProcessName}
    $report.normalAnchorPresent=Test-Path -LiteralPath (Join-Path $profileDirectory '.codex-desktop')
    if (Test-Path -LiteralPath $sandbox) { throw 'The new sandbox must be absent.' }
    $manifest = Join-Path $fixture 'payload.json'
    Assert-Digest $manifest 'BB0902D25573B9DC5DCC6299220D9186CB343D27D32470635BF768F85A148B5C'
    $rows = Get-Content -LiteralPath $manifest -Raw | ConvertFrom-Json
    if (@($rows).Count -lt 8) { throw 'Incomplete payload manifest' }
    New-FixturePrivateDirectory $sandbox
    New-FixturePrivateDirectory $program
    foreach ($row in $rows) {
        $member = [string]$row.path
        if ($member -notmatch '^[A-Za-z0-9_.-]+(/[A-Za-z0-9_.-]+)*$' -or $member -match '(?:^|/)\.\.?(/|$)') { throw 'Unsafe payload member' }
        $target = Join-Path $program $member
        [IO.Directory]::CreateDirectory((Split-Path -Parent $target)) | Out-Null
        Copy-Item -LiteralPath (Join-Path (Join-Path $fixture 'program') $member) -Destination $target
        if ((Get-Item -LiteralPath $target).Length -ne $row.bytes) { throw ('Payload size mismatch: ' + $member) }
        Assert-Digest $target $row.sha256
    }
    $node = Join-Path $fixture 'observer-node.exe'
    Assert-Digest $node '5CBA0EA928508C65DDADEFC0681D2FB6D95F1F3BEEA4428F04397631140EE8E5'
    $observerScript = Join-Path $PSScriptRoot 'observe.mjs'
    $report.observerSha256 = '50FB5BCB5F3FDDBDD805A5802770005C8FD51FE9D76B972AD583FFA4FF94F6E3'
    Assert-Digest $observerScript $report.observerSha256
    Assert-Digest (Join-Path $fixture 'windows-cdp.mjs') '9426B6DEED269C9000A6A242358DA9AA16676675E1A4814C7A430CC124C85C60'
    Assert-Digest (Join-Path $fixture 'team88-stage-pending.exe') 'F9D3653215774B2B8EEF7FCEC132FD902966BA2B2E5A6A20412CB49FB105FFD4'
    $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
    $listener.Start()
    try { $port = $listener.LocalEndpoint.Port } finally { $listener.Stop() }
    $report.cdpPort = $port
    foreach ($key in 'HOME','CODEX_HOME','OPENCODEX_HOME','OPENCODEX_SANDBOX_BOUNDARY','WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS','NODE_OPTIONS') {
        [Environment]::SetEnvironmentVariable($key, $null, 'Process')
    }
    $env:OPENCODEX_SANDBOX = '1'
    $env:OCXD024_STATUS_TRACE = '1'
    $env:OPENCODEX_SANDBOX_ROOT = $sandbox
    $env:OPENCODEX_WINDOWS_SMOKE_CDP_PORT = [string]$port
    $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $sandbox 'EBWebView'
    $tracePath = Join-Path $sandbox 'ipc-trace.json'
    $arguments = '"' + $observerScript + '" http://127.0.0.1:' + $port + ' "' + $sandbox + '" "' + $tracePath + '"'
    $observerInfo = [Diagnostics.ProcessStartInfo]::new($node, $arguments)
    $observerInfo.WorkingDirectory = $program
    $observerInfo.UseShellExecute = $false
    $observerInfo.CreateNoWindow = $true
    $observerInfo.RedirectStandardOutput = $true
    $observerInfo.RedirectStandardError = $true
    $observer = [Diagnostics.Process]::Start($observerInfo)
    $report.observerPid = $observer.Id
    try {
        $stdout = $observer.StandardOutput.ReadToEndAsync()
        $stderr = $observer.StandardError.ReadToEndAsync()
        $report.launchRequestedUtc = [DateTime]::UtcNow.ToString('o')
        $manager = Start-Process -FilePath (Join-Path $program 'opencodex-desktop.exe') -WorkingDirectory $program -PassThru -RedirectStandardOutput (Join-Path $sandbox 'manager-stdout.log') -RedirectStandardError (Join-Path $sandbox 'manager-stderr.log')
        try {
            $report.managerPid = $manager.Id
        } finally { $manager.Dispose() }
        Write-Host ('OBSERVING PID=' + $report.managerPid + ' ' + $name)
        if (!$observer.WaitForExit(460000)) { throw 'Desktop observation deadline expired. Preserve the window and its logs.' }
        $report.observerExitCode = $observer.ExitCode
        if ($stdout.Wait(2000)) { [IO.File]::WriteAllText((Join-Path $sandbox 'observer-stdout.log'), $stdout.Result) }
        if ($stderr.Wait(2000)) { [IO.File]::WriteAllText((Join-Path $sandbox 'observer-stderr.log'), $stderr.Result) }
    } finally {
        $observer.Dispose()
    }
    $trace = Read-Log $tracePath
    if (!$trace) { throw 'Observer trace is absent.' }
    $report.traceSha256 = (Get-FileHash -LiteralPath $tracePath -Algorithm SHA256).Hash
    [IO.File]::Copy($tracePath, (Join-Path $receipts ($name + '-ipc.json')), $false)
    $report.trace = $trace | ConvertFrom-Json
    $nativeLog = Read-Log (Join-Path $sandbox 'manager-stderr.log')
    $report.nativeStages = @($nativeLog -split '\r?\n' | Where-Object { $_ -match '^STATUS024_WINDOWS stage=' })
    if ($report.trace.firstError) { throw $report.trace.firstError }
    if ($report.observerExitCode -ne 0) { throw 'Observer exited unsuccessfully.' }
} catch {
    $report.firstError = $_.Exception.Message
} finally {
    foreach ($entry in @('data/desktop/logs/app.log','observer-stderr.log','manager-stderr.log')) {
        try { $report[$entry] = Read-Log (Join-Path $sandbox $entry) }
        catch { $report[$entry] = $_.Exception.Message }
    }
    $report.pathAfter=Path-Digest
    $report.fixtureRetained=Test-Path -LiteralPath $sandbox
    Save-Receipt $resultPath $report
}
if ($report.firstError) {
    Write-Host ('TEAM88-DESKTOP-FAILED ' + (Split-Path -Leaf $resultPath))
    exit 1
}
Write-Host ('TEAM88-DESKTOP-OK ' + (Split-Path -Leaf $resultPath))
