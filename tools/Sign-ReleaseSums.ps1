# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# Signs a package's SHA256SUMS.txt for the desktop launcher, which takes a
# server update only when SHA256SUMS.txt.minisig is a minisign signature made
# with the key whose public half is tools/release-signing/public-key.txt.
#
# The signing tool is the Tauri CLI, pinned with its hashes in
# tools/release-signing/package-lock.json. The key and its password arrive
# in TAURI_SIGNING_PRIVATE_KEY and TAURI_SIGNING_PRIVATE_KEY_PASSWORD (the
# RELEASE_SIGNING_KEY secrets; see docs/RELEASING.md). With -Throwaway the
# package is signed with a key made for this run alone, so pull requests and
# development builds exercise signing without the release key.
param(
    [Parameter(Mandatory)][string]$PackageDirectory,
    [switch]$Throwaway
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# The key id a minisign key or signature file names, as minisign prints it
# (7B0BCAB0C98BA6E3): bytes 2-9 of its second line, last byte first. Base64
# of the whole file is how Tauri writes both.
function Read-Minisign([string]$Base64File, [string]$What) {
    $text = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($Base64File.Trim()))
    $lines = $text -split "`n"
    if ($lines.Count -lt 2 -or !$lines[0].StartsWith('untrusted comment:')) { throw "The $What is not a minisign file." }
    $bytes = [Convert]::FromBase64String($lines[1].Trim())
    if ($bytes.Count -lt 10) { throw "The $What is not a minisign file." }
    @{ Text = $text; Id = -join ($bytes[9..2] | ForEach-Object { $_.ToString('X2') }) }
}

$package = (Resolve-Path -LiteralPath $PackageDirectory).Path
$sums = (Resolve-Path -LiteralPath (Join-Path $package 'SHA256SUMS.txt')).Path
$output = Join-Path $package 'SHA256SUMS.txt.minisig'
if (Test-Path -LiteralPath $output) { throw 'The package is already signed.' }
if (!$Throwaway -and (!$env:TAURI_SIGNING_PRIVATE_KEY -or !$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD)) {
    throw 'The RELEASE_SIGNING_KEY or RELEASE_SIGNING_KEY_PASSWORD secret is missing; see docs/RELEASING.md.'
}

$work = Join-Path ([IO.Path]::GetTempPath()) "afterhours-signing-$([Guid]::NewGuid().ToString('N'))"
New-Item -ItemType Directory -Path $work | Out-Null
$saved = @{ Key = $env:TAURI_SIGNING_PRIVATE_KEY; Password = $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD }
try {
    foreach ($name in @('package.json', 'package-lock.json')) {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot "release-signing/$name") -Destination $work
    }
    Push-Location -LiteralPath $work
    try {
        npm ci --ignore-scripts --no-audit --no-fund --loglevel=error
        if ($LASTEXITCODE -ne 0) { throw 'Cannot install the signing tool.' }
    } finally { Pop-Location }
    $tauri = Join-Path $work 'node_modules/@tauri-apps/cli/tauri.js'

    if ($Throwaway) {
        $keyFile = Join-Path $work 'throwaway.key'
        $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = [Guid]::NewGuid().ToString('N')
        node $tauri signer generate --ci -p $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -w $keyFile | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'Cannot make a throwaway key.' }
        $env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content -LiteralPath $keyFile -Raw).Trim()
        $public = Get-Content -LiteralPath "$keyFile.pub" -Raw
    } else {
        $public = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'release-signing/public-key.txt') -Raw
    }

    # Sign a copy, so the package gains only the .minisig file.
    $copy = Join-Path $work 'SHA256SUMS.txt'
    Copy-Item -LiteralPath $sums -Destination $copy
    node $tauri signer sign $copy | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Signing failed.' }

    # Tauri writes the .minisig file's base64; the launcher reads the file.
    $signature = Read-Minisign (Get-Content -LiteralPath "$copy.sig" -Raw) 'signature'
    $key = Read-Minisign $public 'public key'
    if ($signature.Id -cne $key.Id) {
        throw "Signed with key $($signature.Id), but the launcher expects $($key.Id) (tools/release-signing/public-key.txt)."
    }
    if (!($signature.Text -split "`n")[2].StartsWith('trusted comment:')) { throw 'The signature has no trusted comment.' }
    [IO.File]::WriteAllText($output, $signature.Text)
    Write-Output "Signed SHA256SUMS.txt with key $($key.Id)$(if ($Throwaway) { ' (throwaway)' })."
} finally {
    $env:TAURI_SIGNING_PRIVATE_KEY = $saved.Key
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $saved.Password
    Remove-Item -LiteralPath $work -Recurse -Force
}
