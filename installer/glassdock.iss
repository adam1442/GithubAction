; Inno Setup 6 script for GlassDock. Build with:  ISCC /DAppVersion=0.2.0 installer\glassdock.iss
; Per-user install: no administrator rights are required.
#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif

[Setup]
AppId={{6B1B1B5E-6C0B-4B7E-9A55-5D6C1A7E0D40}
AppName=GlassDock
AppVersion={#AppVersion}
AppPublisher=GlassDock
DefaultDirName={localappdata}\Programs\GlassDock
DefaultGroupName=GlassDock
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=GlassDock-{#AppVersion}-setup-x64
Compression=lzma2
SolidCompression=yes
UninstallDisplayIcon={app}\glassdock.exe
CloseApplications=yes
MinVersion=10.0.17763

[Tasks]
Name: "startup"; Description: "Start GlassDock with Windows"; Flags: unchecked

[Files]
Source: "..\target\release\glassdock.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\RELEASE_NOTES.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\GlassDock"; Filename: "{app}\glassdock.exe"

; Same per-user value the application manages itself ("Start with Windows" in Settings).
[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "GlassDock"; ValueData: """{app}\glassdock.exe"""; Tasks: startup; Flags: uninsdeletevalue

[Run]
Filename: "{app}\glassdock.exe"; Description: "Launch GlassDock"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; Removes the startup entry even if the user enabled it from inside the app.
Filename: "{app}\glassdock.exe"; Parameters: "--remove-startup"; Flags: runhidden skipifdoesntexist; RunOnceId: "RemoveGlassDockStartup"
