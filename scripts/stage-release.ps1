# Stage the release directory from a finished Windows bundle.
#
# Shared by release.yml (tag build) and prepare-release.yml (master prebuild) so
# both paths produce byte-identical asset names and metadata. Produces:
#   PrivateVault_<version>_x64-setup.exe(.sig)
#   Private-Vault-<version>-portable.zip
#   RELEASE_NOTES.md, latest.json (updater builds), SHA256SUMS.txt
param(
    [Parameter(Mandatory = $true)][string]$Version,
    # 回填旧 tag 时脚本取自触发本次 run 的提交（临时文件），仓库根需显式传入。
    [string]$Root = ""
)

$ErrorActionPreference = "Stop"
$root = if ($Root) { (Resolve-Path -LiteralPath $Root).Path } else { Split-Path -Parent $PSScriptRoot }
Set-Location -LiteralPath $root

$bundle = Join-Path $root "target/release/bundle/nsis"
$executable = Join-Path $root "target/release/privatevault.exe"
$engine = Join-Path $root "apps/desktop/src-tauri/resources/engine"
$stage = Join-Path $root "release"
$notes = Join-Path $root "RELEASE_NOTES.md"

$packageVersion = (Get-Content -LiteralPath "apps/desktop/package.json" -Raw | ConvertFrom-Json).version
if ($Version -ne $packageVersion) {
    throw "Version $Version does not match package version $packageVersion."
}

$installers = @(Get-ChildItem -LiteralPath $bundle -Filter "*-setup.exe" -File)
if ($installers.Count -ne 1) {
    throw "Expected exactly one NSIS setup executable in $bundle; found $($installers.Count)."
}
if (-not (Test-Path -LiteralPath $executable -PathType Leaf)) {
    throw "Missing standalone executable: $executable"
}
if (-not (Test-Path -LiteralPath (Join-Path $engine "libmpv-2.dll") -PathType Leaf)) {
    throw "Missing bundled video engine: $engine"
}

$engineMeta = Get-Content -LiteralPath (Join-Path $engine "engine.json") -Raw | ConvertFrom-Json
$engineHash = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $engine "libmpv-2.dll")).Hash.ToLowerInvariant()
if ($engineHash -ne $engineMeta.entrySha256) {
    throw "Bundled video engine hash does not match engine metadata."
}

# The updater artifacts are opted in by the tag's own tauri.conf.json, so old
# tags without the setting keep the pre-updater behavior.
$tauriConfig = Get-Content -LiteralPath "apps/desktop/src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json
$updaterRelease = [bool]$tauriConfig.bundle.createUpdaterArtifacts
$signatures = @()
if ($updaterRelease) {
    $signatures = @(Get-ChildItem -LiteralPath $bundle -Filter "*-setup.exe.sig" -File)
    if ($signatures.Count -ne 1) {
        throw "Expected exactly one NSIS setup signature in $bundle; found $($signatures.Count)."
    }
}

if (Test-Path -LiteralPath $stage) {
    Remove-Item -LiteralPath $stage -Recurse -Force
}
New-Item -ItemType Directory -Path $stage -Force | Out-Null

# GitHub rewrites spaces in release asset names to dots, so the installer is
# staged under the space-free name used by checksums, latest.json and uploads.
$installer = "PrivateVault_${Version}_x64-setup.exe"
if ($installer -match '\s') {
    throw "Installer asset name must not contain whitespace: $installer"
}
Copy-Item -LiteralPath $installers[0].FullName -Destination (Join-Path $stage $installer)
if ($updaterRelease) {
    Copy-Item -LiteralPath $signatures[0].FullName -Destination (Join-Path $stage "$installer.sig")
}

$portable = Join-Path $stage "portable"
New-Item -ItemType Directory -Path $portable -Force | Out-Null
Copy-Item -LiteralPath $executable -Destination $portable
Copy-Item -LiteralPath $engine -Destination (Join-Path $portable "engine") -Recurse
Copy-Item -LiteralPath $notes -Destination (Join-Path $portable "RELEASE_NOTES.md")
$portableArchive = Join-Path $stage "Private-Vault-$Version-portable.zip"
Compress-Archive -Path (Join-Path $portable "*") -DestinationPath $portableArchive -Force
Remove-Item -LiteralPath $portable -Recurse -Force

Copy-Item -LiteralPath $notes -Destination (Join-Path $stage "RELEASE_NOTES.md")

if ($updaterRelease) {
    node scripts/generate-latest-json.mjs `
        --tag "v$Version" `
        --sig (Join-Path $stage "$installer.sig") `
        --notes $notes `
        --repo ShiXiongZhiDao/PrivateVault `
        --asset $installer `
        --output (Join-Path $stage "latest.json")
    if ($LASTEXITCODE -ne 0) {
        throw "latest.json generation failed."
    }
}

python scripts/generate_checksums.py --output (Join-Path $stage "SHA256SUMS.txt") (Join-Path $stage $installer) $portableArchive
if ($LASTEXITCODE -ne 0) {
    throw "Checksum generation failed."
}

Write-Host "Staged release assets for $Version in $stage"
Get-ChildItem -LiteralPath $stage -File | Select-Object Name, Length | Format-Table -AutoSize
