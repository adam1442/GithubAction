Kekenik Terminal — portable Windows 10 x64
==========================================

This folder is self-contained. Run "Kekenik Terminal.exe"; no installer or administrator rights are required.
Data is stored in KekenikData beside the executable. If that folder is not writable, the app uses
%LOCALAPPDATA%\KekenikTerminal and reports the actual path through the backend dataDir() method.
WebView2 data is kept in KekenikData\WebView2. Microsoft Edge WebView2 Runtime (Evergreen) is required;
install it from https://developer.microsoft.com/microsoft-edge/webview2/ if Windows does not already have it.

The executable is unsigned, so Windows SmartScreen may show "Unknown publisher". Verify the ZIP SHA256
against the release artifact before running it.

Explorer integration (optional, HKCU only):
  Settings → General → Windows Explorer integration, or run scripts\windows\install-context-menu.ps1.
  Remove it with Settings → General or scripts\windows\uninstall-context-menu.ps1 before deleting this folder.
  Windows 10 shows the entry directly; Windows 11 may place it under "Show more options".

To uninstall: disable/remove Explorer integration first, close all shells, then delete this folder.
No telemetry is collected. Shell integration can be disabled in Settings → General.
Acrylic blur can lag during dragging on Windows 10; disable Background blur if needed.
