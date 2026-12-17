# Package an already-built Windows x64 release executable as a portable ZIP.
# This script intentionally does not build, test, format, or run clippy.
# Run from the repository root after cargo build --release --target x86_64-pc-windows-msvc.
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)

$manifest = Get-Content -Raw Cargo.toml
$versionMatch = [regex]::Match($manifest, '(?m)^version\s*=\s*"([^"]+)"')
if (-not $versionMatch.Success) { throw 'Could not read package version from Cargo.toml' }
$version = $versionMatch.Groups[1].Value
$exe = 'target\x86_64-pc-windows-msvc\release\glassdock.exe'
if (-not (Test-Path $exe)) { throw "Release executable not found: $exe. Build the Windows x64 release target first." }

$dist = 'dist'
$stage = Join-Path $dist "GlassDock-$version-portable-x64"
$zip = Join-Path $dist "GlassDock-$version-portable-x64.zip"
New-Item -ItemType Directory -Force $dist | Out-Null
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
Remove-Item -Force $zip, "$zip.sha256" -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null

Copy-Item $exe (Join-Path $stage 'glassdock.exe')
New-Item -ItemType File -Force (Join-Path $stage 'portable.flag') | Out-Null
Copy-Item README.md, LICENSE, RELEASE_NOTES.md $stage
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -CompressionLevel Optimal

$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLowerInvariant()
"$hash  $([IO.Path]::GetFileName($zip))" | Set-Content -Path "$zip.sha256" -Encoding ascii
Write-Host "Portable package: $zip"
Write-Host "SHA-256: $hash"
