KEKENIK TERMINAL - portable edition (Windows 10 / 11, x64)
==========================================================

Start:   double-click "Kekenik Terminal.exe". There is no installer.

WHAT "PORTABLE" MEANS
  * Everything the app stores lives in the "KekenikData" folder next to the exe:
      settings.json, workspace.json, profiles.json, window-state.json,
      shell-integration\ (small scripts for PowerShell / bash) and WebView2\ (the web engine's cache).
  * Nothing is written to AppData by default. If the folder is read-only (for example Program Files),
    the app falls back to %LOCALAPPDATA%\KekenikTerminal and Settings -> About shows the folder in use.
  * Copy or move the whole folder to another PC or USB stick; your settings travel with it.
  * Optional Explorer integration (below) is the only thing that touches the registry (current user only).

REQUIREMENTS
  * Microsoft Edge WebView2 Runtime. It is part of Windows 11 and of current Windows 10 updates.
    If it is missing, the app tells you and offers the download page:
    https://go.microsoft.com/fwlink/p/?LinkId=2124703
  * Nothing else: no Visual C++ redistributable, no admin rights.

WINDOWS SMARTSCREEN
  The exe is not code-signed, so Windows may show "Windows protected your PC / Unknown publisher".
  Click "More info" -> "Run anyway". You can compare the SHA256 file shipped with the download:
      Get-FileHash .\Kekenik-Terminal-*-portable.zip -Algorithm SHA256

EXPLORER INTEGRATION: "Open Kekenik Terminal here"
  Enable:   Settings -> General -> "Windows Explorer integration"   (or run scripts\install-context-menu.ps1)
  Disable:  switch it off in Settings, or run scripts\uninstall-context-menu.ps1
  Windows 10 shows the entry directly; Windows 11 shows it under "Show more options" (Shift+F10).
  If you move the folder, the entry is repaired automatically on the next start
  (Settings -> General -> "Repair Explorer entry after moving the app"), or re-run the install script.
  If PowerShell blocks the scripts, run:  powershell -ExecutionPolicy Bypass -File scripts\install-context-menu.ps1

COMMAND LINE
  "Kekenik Terminal.exe" [folder] [--cwd <folder>] [--profile <id or name>] [--new-tab] [--maximized]
  A second launch hands its arguments to the running window and opens a new tab there.

TROUBLESHOOTING
  PowerShell closes a few seconds after it opens with a WinGet error ("Failed to create instance: -2147023174",
  Microsoft.WinGet.CommandNotFound):
    The WinGet "command not found" module imported by your PowerShell profile crashes PowerShell 7 in some environments.
    Settings -> Terminal -> "PowerShell compatibility guard" (default: Auto = on) skips only that module while your
    profile loads normally. If it was switched Off, set it to Auto or On and open a new tab. Kekenik also detects this
    crash by itself, enables the guard for that profile and restarts the shell once.
  A shell does not start or closes at once:
    Open Settings -> Advanced -> "Open log folder" and read spawn.log (it lists the executable, arguments, environment
    variable names, exit code and the last output). Send that file when you report a problem.
  The window has no rounded corners:
    Settings -> Appearance -> "Window corners" (Auto / Rounded / Square).

UNINSTALL
  1. Switch the Explorer integration off (Settings, or scripts\uninstall-context-menu.ps1).
  2. Close the app and delete the folder. Nothing else is left on the PC.

TROUBLESHOOTING - a command seems to hang when the window is in the background
- Kekenik keeps every shell running at full speed while minimised / covered / unfocused and replays the output when you return.
- Settings > Advanced > "Keep working in the background" (default on, needs a restart) stops WebView2 from throttling a hidden window.
- Settings > Advanced > "Background buffer" sets how much output each terminal may collect while hidden (default 64 MB).
- Command palette > "Show PTY flow stats" prints the byte counters and the backend mode (active / background / stalled).
- Crashes and script errors are written to KekenikData\logs\app.log (capped), shell starts to spawn.log.
