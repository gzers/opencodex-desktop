$ErrorActionPreference = 'Stop'
$samples = foreach ($expected in @(0, 17)) {
    $log = [IO.Path]::GetTempFileName()
    try {
        $command = "Start-Sleep -Milliseconds 1800; exit $expected"
        $p = Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -ArgumentList @('-NoProfile', '-Command', $command) -WindowStyle Hidden -RedirectStandardError $log -PassThru
        $observed = [Diagnostics.Process]::GetProcessById($p.Id)
        $null = $observed.Handle
        $early = $p.WaitForExit(1200)
        if (!$p.WaitForExit(10000) -or !$observed.WaitForExit(1000)) { throw 'Probe timed out.' }
        [pscustomobject]@{ windowsPowerShell = $PSVersionTable.PSVersion.ToString(); expected = $expected; exitedEarly = $early; originalExitCode = $p.ExitCode; originalWouldReject = ($p.ExitCode -ne 0); observedExitCode = $observed.ExitCode }
        $observed.Dispose()
        $p.Dispose()
    } finally { Remove-Item -LiteralPath $log }
}
$samples | ConvertTo-Json
if (@($samples | Where-Object { $_.expected -ne $_.observedExitCode }).Count) { exit 1 }
