#requires -Version 7.1
# Run after the Windows tests and package command, on the publisher's PC.
[CmdletBinding()]
param([switch]$VerifyOnly)
$ErrorActionPreference = 'Stop'
$source = Split-Path -Parent $PSScriptRoot
$root = Split-Path -Parent $source
$exe = Join-Path $root 'mknkDesktopCats.exe'
$feed = Join-Path $root 'update.txt'
$version = [IO.File]::ReadAllText((Join-Path $source 'VERSION')).Trim()
$report = Get-Content -Raw -Encoding utf8 -LiteralPath (Join-Path $source 'tests/validation-report.json') | ConvertFrom-Json
$public = [IO.File]::ReadAllBytes((Join-Path $source 'src/rust/desktop/update-key.bin'))
$format = 'mknkDesktopCats/win64/profile1/png1-8-31/slots12'
$bytes = [IO.File]::ReadAllBytes($exe)
$sha = [Security.Cryptography.SHA256]::Create()
try {
    $digest = [Convert]::ToHexString($sha.ComputeHash($bytes)).ToLowerInvariant()
} finally { $sha.Dispose() }
$info = [Diagnostics.FileVersionInfo]::GetVersionInfo($exe)
if ($report.result -cne 'PASS' -or !$report.windowsNativeApiTested -or
    !$report.preservedFromV190.legacySettingsKeysAndPathUnchanged -or
    $report.versionInformation.embeddedImageCount -ne 62 -or
    $report.versionInformation.updateCompatibility -cne $format -or
    $report.versionInformation.updatePublicKeySha256 -ne (Get-FileHash -LiteralPath (Join-Path $source 'src/rust/desktop/update-key.bin')).Hash -or
    $report.version -cne $version -or $report.exeSha256 -cne $digest -or
    $report.exeBytes -ne $bytes.Length -or $bytes.Length -gt 32MB -or
    $info.ProductVersion -cne $version -or $info.OriginalFilename -cne 'mknkDesktopCats.exe' -or
    ![Text.Encoding]::ASCII.GetString($bytes).Contains("$format $version`0")) {
    throw 'Expected a compatible mknkDesktopCats.exe verified by the Windows test suite.'
}
$body = "$format $version $($bytes.Length) $digest"
$message = [Text.Encoding]::ASCII.GetBytes($body)
$hash = [Security.Cryptography.HashAlgorithmName]::SHA256
$blob = [Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob
if ($VerifyOnly) {
    # Read the same bytes as the updater. ReadAllText strips BOMs and decodes UTF-16.
    $line = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($feed)) -creplace '\r?\n\z',''
    if (!$line.StartsWith("$body ",[StringComparison]::Ordinal)) { throw 'Stale update.txt' }
    $signature = [Convert]::FromHexString($line.Substring($body.Length + 1))
} else {
    $key = [Security.Cryptography.CngKey]::Open('mknkDesktopCats.Update.v1')
    try {
        $signer = [Security.Cryptography.ECDsaCng]::new($key)
        try { $signature = $signer.SignData($message, $hash) } finally { $signer.Dispose() }
    } finally { $key.Dispose() }
}
$key = [Security.Cryptography.CngKey]::Import($public, $blob)
try {
    $verifier = [Security.Cryptography.ECDsaCng]::new($key)
    try {
        if (!$verifier.VerifyData($message, $signature, $hash)) { throw 'Signature or key mismatch.' }
    } finally { $verifier.Dispose() }
} finally { $key.Dispose() }
$record = "$body " + [Convert]::ToHexString($signature).ToLowerInvariant()
if ($VerifyOnly) {
    if ($record -cne $line) { throw 'Non-canonical signature.' }
} else {
    [IO.File]::WriteAllText($feed, "$record`n", [Text.Encoding]::ASCII)
}
Write-Output "Verified update.txt for mknkDesktopCats $version ($digest)"
