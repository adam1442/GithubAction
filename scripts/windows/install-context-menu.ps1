<#
.SYNOPSIS
  Adds "Open Kekenik Terminal here" to the Windows Explorer right-click menu (current user only, no admin rights).
.DESCRIPTION
  Writes HKCU\Software\Classes\{Directory\Background,Directory,Drive}\shell\KekenikTerminal.
  Run it from the 'scripts' folder of the portable app, or pass -ExePath. Re-run it after moving the folder
  (the app also repairs the entry by itself on start when "Repair Explorer entry" is on).
  Windows 11 shows the entry under "Show more options"; Windows 10 shows it directly.
#>
[CmdletBinding()]
param([string]$ExePath)

$ErrorActionPreference = 'Stop'
if (-not $ExePath) { $ExePath = Join-Path (Split-Path -Parent $PSScriptRoot) 'Kekenik Terminal.exe' }
if (-not (Test-Path -LiteralPath $ExePath)) {
  throw "Kekenik Terminal.exe was not found at '$ExePath'. Keep this script in the 'scripts' folder next to the exe, or use -ExePath."
}
$ExePath = (Resolve-Path -LiteralPath $ExePath).Path
$label = 'Open Kekenik Terminal here'

foreach ($parent in @('Directory\Background', 'Directory', 'Drive')) {
  $key = "HKCU:\Software\Classes\$parent\shell\KekenikTerminal"
  New-Item -Path $key -Value $label -Force | Out-Null
  Set-ItemProperty -LiteralPath $key -Name 'Icon' -Value ('"{0}",0' -f $ExePath)
  New-Item -Path "$key\command" -Value ('"{0}" --cwd "%V"' -f $ExePath) -Force | Out-Null
}

# tell Explorer the associations changed (the equivalent of `ie4uinit.exe -show` without the side effects)
Add-Type -Namespace Kekenik -Name Shell -MemberDefinition '[DllImport("shell32.dll")] public static extern void SHChangeNotify(int wEventId, uint uFlags, IntPtr dwItem1, IntPtr dwItem2);'
[Kekenik.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
Write-Host "Done. Right-click a folder, a drive or the empty space inside a folder: '$label'."
