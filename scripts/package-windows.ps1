# Builds the release exe and packages the portable ZIP (and the installer if Inno Setup exists).
# Run from the repository root on Windows:  powershell -ExecutionPolicy Bypass -File scripts\package-windows.ps1
$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)

$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Write-Host "Packaging GlassDock $version"

cargo fmt --check
cargo test
cargo build --release

$exe = "target\release\glassdock.exe"
if (-not (Test-Path $exe)) { throw "Build did not produce $exe" }

$stage = "dist\GlassDock-$version-portable-x64"
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item $exe $stage
New-Item -ItemType File -Force "$stage\portable.flag" | Out-Null
Copy-Item README.md, LICENSE, RELEASE_NOTES.md $stage
$zip = "dist\GlassDock-$version-portable-x64.zip"
Remove-Item $zip -ErrorAction SilentlyContinue
Compress-Archive -Path "$stage\*" -DestinationPath $zip
Write-Host "Portable package: $zip"

$iscc = Get-Command ISCC.exe -ErrorAction SilentlyContinue
if (-not $iscc) { $iscc = Get-Item "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" -ErrorAction SilentlyContinue }
if ($iscc) {
    & $iscc.Source "/DAppVersion=$version" installer\glassdock.iss
    Write-Host "Installer written to dist\"
} else {
    Write-Host "Inno Setup not found; skipped the installer."
}
Get-FileHash $zip -Algorithm SHA256
