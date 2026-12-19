$ErrorActionPreference = 'Stop'
$entries = @(
  'Software\Classes\Directory\Background\shell\KekenikTerminal',
  'Software\Classes\Directory\shell\KekenikTerminal',
  'Software\Classes\Drive\shell\KekenikTerminal'
)
foreach ($relative in $entries) {
  $key = "HKCU:\$relative"
  if (Test-Path $key) { Remove-Item -Path $key -Recurse -Force }
}
& "$env:SystemRoot\System32\ie4uinit.exe" -show
Write-Host "Kekenik Terminal Explorer integration removed for the current user."
