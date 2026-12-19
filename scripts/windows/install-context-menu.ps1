$ErrorActionPreference = 'Stop'
$packageRoot = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$exe = Join-Path $packageRoot 'Kekenik Terminal.exe'
if (-not (Test-Path $exe)) { throw "Kekenik Terminal.exe was not found beside this package: $exe" }
$entries = @(
  'Software\Classes\Directory\Background\shell\KekenikTerminal',
  'Software\Classes\Directory\shell\KekenikTerminal',
  'Software\Classes\Drive\shell\KekenikTerminal'
)
foreach ($relative in $entries) {
  $key = "HKCU:\$relative"
  New-Item -Path $key -Force | Out-Null
  New-ItemProperty -Path $key -Name '' -Value 'Open Kekenik Terminal here' -Force | Out-Null
  New-ItemProperty -Path $key -Name 'Icon' -Value ('"{0}",0' -f $exe) -Force | Out-Null
  $commandKey = "$key\command"
  New-Item -Path $commandKey -Force | Out-Null
  New-ItemProperty -Path $commandKey -Name '' -Value ('"{0}" --cwd "%V"' -f $exe) -Force | Out-Null
}
& "$env:SystemRoot\System32\ie4uinit.exe" -show
Write-Host "Kekenik Terminal Explorer integration installed for the current user."
