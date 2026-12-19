<#
.SYNOPSIS
  Removes the "Open Kekenik Terminal here" Explorer entries (current user only).
  Run this BEFORE deleting the portable folder, or switch it off in Settings -> General.
#>
$ErrorActionPreference = 'Stop'
foreach ($parent in @('Directory\Background', 'Directory', 'Drive')) {
  $key = "HKCU:\Software\Classes\$parent\shell\KekenikTerminal"
  if (Test-Path -LiteralPath $key) { Remove-Item -LiteralPath $key -Recurse -Force }
}
Add-Type -Namespace Kekenik -Name Shell -MemberDefinition '[DllImport("shell32.dll")] public static extern void SHChangeNotify(int wEventId, uint uFlags, IntPtr dwItem1, IntPtr dwItem2);'
[Kekenik.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
Write-Host 'The Explorer entries were removed.'
