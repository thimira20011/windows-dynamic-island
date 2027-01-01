<#
.SYNOPSIS
    Generates ready-to-submit Scoop and WinGet manifests from a published GitHub Release tag.
.EXAMPLE
    .\packaging\update-manifests.ps1 -Tag v1.6.0
#>
param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^v[0-9]+\.[0-9]+\.[0-9]+$')]
    [string]$Tag
)

$ErrorActionPreference = "Stop"
$version = $Tag.TrimStart("v")
$repo = "thimira20011/windows-dynamic-island"
$baseUrl = "https://github.com/$repo/releases/download/$Tag"

$sumsText = (Invoke-WebRequest -Uri "$baseUrl/SHA256SUMS.txt" -UseBasicParsing).Content
$hashes = @{}
foreach ($line in ($sumsText -split "`r?`n")) {
    if ($line -match '^([A-Fa-f0-9]{64})\s+(.+)$') {
        $hashes[$matches[2].Trim()] = $matches[1].ToLowerInvariant()
    }
}

$portableName = "windows-dynamic-island-$Tag-windows-x64.exe"
$setupName = "windows-dynamic-island-$Tag-x64-setup.exe"
$msiName = "windows-dynamic-island-$Tag-x64.msi"

if (-not $hashes.ContainsKey($portableName) -or -not $hashes.ContainsKey($setupName) -or -not $hashes.ContainsKey($msiName)) {
    throw "SHA256SUMS.txt for $Tag is missing expected installer/portable hashes."
}

# 1. Update Scoop manifest
$scoopPath = Join-Path $PSScriptRoot "scoop\windows-dynamic-island.json"
$scoop = Get-Content $scoopPath -Raw | ConvertFrom-Json
$scoop.version = $version
$scoop.architecture.'64bit'.url = "$baseUrl/$portableName#/windows-dynamic-island.exe"
$scoop.architecture.'64bit'.hash = $hashes[$portableName]
$scoop | ConvertTo-Json -Depth 6 | Set-Content -Path $scoopPath -Encoding UTF8

# 2. Generate WinGet singleton/multi-file manifests in packaging/winget/$version/
$wingetDir = Join-Path $PSScriptRoot "winget\$version"
New-Item -ItemType Directory -Force -Path $wingetDir | Out-Null

$wingetInstaller = @"
PackageIdentifier: Thimira.WindowsDynamicIsland
PackageVersion: $version
InstallerLocale: en-US
MinimumOSVersion: 10.0.18362.0
Installers:
  - Architecture: x64
    InstallerType: nullsoft
    Scope: user
    InstallerUrl: $baseUrl/$setupName
    InstallerSha256: $($hashes[$setupName].ToUpperInvariant())
  - Architecture: x64
    InstallerType: msi
    Scope: machine
    InstallerUrl: $baseUrl/$msiName
    InstallerSha256: $($hashes[$msiName].ToUpperInvariant())
ManifestType: installer
ManifestVersion: 1.9.0
"@
Set-Content -Path (Join-Path $wingetDir "Thimira.WindowsDynamicIsland.installer.yaml") -Value $wingetInstaller -Encoding UTF8

$wingetLocale = @"
PackageIdentifier: Thimira.WindowsDynamicIsland
PackageVersion: $version
PackageLocale: en-US
Publisher: Thimira
PublisherUrl: https://github.com/thimira20011
PackageName: Windows Dynamic Island
PackageUrl: https://thimira20011.github.io/windows-dynamic-island/
License: MIT
LicenseUrl: https://github.com/$repo/blob/main/LICENSE
ShortDescription: Native, zero-Electron Dynamic Island desktop hub for Windows 10 & 11 built in Rust.
ManifestType: defaultLocale
ManifestVersion: 1.9.0
"@
Set-Content -Path (Join-Path $wingetDir "Thimira.WindowsDynamicIsland.locale.en-US.yaml") -Value $wingetLocale -Encoding UTF8

$wingetVersion = @"
PackageIdentifier: Thimira.WindowsDynamicIsland
PackageVersion: $version
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.9.0
"@
Set-Content -Path (Join-Path $wingetDir "Thimira.WindowsDynamicIsland.yaml") -Value $wingetVersion -Encoding UTF8

Write-Output "Updated Scoop manifest and generated WinGet manifests for $Tag."
