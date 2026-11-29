param(
    [Parameter(Mandatory)][string]$ArtifactDirectory,
    [Parameter(Mandatory)][ValidatePattern('\A[0-9a-fA-F]{40}\z')][string]$ExpectedSourceSha
)

$ErrorActionPreference = 'Stop'
$directory = Get-Item -LiteralPath $ArtifactDirectory -Force
if (!$directory.PSIsContainer -or ($directory.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'Expected a regular extracted Actions artifact directory.'
}

function Read-ArtifactFile([string]$Name) {
    if ($Name -notmatch '\A[A-Za-z0-9][A-Za-z0-9 ._+()-]*\z') { throw "Invalid artifact filename: $Name" }
    $item = Get-Item -LiteralPath (Join-Path $directory.FullName $Name) -Force
    if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Expected a regular artifact file: $Name"
    }
    return $item
}

function Measure-ArtifactFile($File, [string]$ExpectedDigest) {
    $actualDigest = (Get-FileHash -LiteralPath $File.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actualDigest -ine $ExpectedDigest) { throw "SHA-256 mismatch: $($File.Name)" }
    return $actualDigest
}

$manifest = Read-ArtifactFile 'candidate.json'
$ledger = Get-Content -LiteralPath $manifest.FullName -Raw -Encoding UTF8 | ConvertFrom-Json
if ($ledger.schemaVersion -ne 1 -or $ledger.version -cne '0.2.24' -or
    $ledger.platform -cne 'windows-x86_64' -or $ledger.sourceSha -ine $ExpectedSourceSha -or
    $ledger.accepted -isnot [bool] -or $ledger.accepted) {
    throw 'Candidate ledger does not match the expected unaccepted Windows 0.2.24 source.'
}
if (@($ledger.files).Count -ne 2) { throw 'Expected exactly two installer records.' }

$packages = foreach ($role in 'msi', 'nsis') {
    $records = @($ledger.files | Where-Object { $_.role -ceq $role })
    if ($records.Count -ne 1) { throw "Expected one $role installer record." }
    $record = $records[0]
    $suffix = if ($role -eq 'msi') { '.msi' } else { '-setup.exe' }
    $package = Read-ArtifactFile $record.name
    if (!$package.Name.EndsWith($suffix, [StringComparison]::OrdinalIgnoreCase) -or
        $package.Length -le 0 -or $package.Length -ne $record.bytes) {
        throw "Installer filename or byte count mismatch: $($package.Name)"
    }
    $sha256 = Measure-ArtifactFile $package $record.sha256
    $signature = $record.updaterSignature
    if ($signature.verified -isnot [bool] -or !$signature.verified -or $signature.name -cne ($record.name + '.sig')) {
        throw "Missing Actions updater signature verification: $($package.Name)"
    }
    $signatureFile = Read-ArtifactFile $signature.name
    $osSignature = $ledger.osSignatures.$role
    if ($osSignature -cnotin 'Valid', 'NotSigned') { throw "Unexpected Actions Authenticode result: $role" }
    [ordered]@{
        role = $role
        name = $package.Name
        bytes = $package.Length
        sha256 = $sha256
        detachedSignatureSha256 = Measure-ArtifactFile $signatureFile $signature.sha256
        actionsAuthenticodeStatus = $osSignature
    }
}

[ordered]@{
    sourceSha = $ledger.sourceSha
    candidateLedgerSha256 = (Get-FileHash -LiteralPath $manifest.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    checkedUtc = [DateTime]::UtcNow.ToString('o')
    accepted = $false
    files = @($packages)
} | ConvertTo-Json -Depth 4
