; Makes the desktop app's setup program for Windows, dist\termamp-windows-setup.exe, with
; Inno Setup (jrsoftware.org, free). On Windows, build the app first:
;
;     cargo build --profile dist --locked -p termamp-desktop
;     iscc scripts\windows.iss
;
; It installs for the person who runs it, so Windows doesn't ask for an administrator. A
; newer version installs over the old one, and Settings > Apps removes it; the playlist
; and the settings stay. It isn't signed, so Windows warns about it once.

#define Program "..\target\dist\termamp-desktop.exe"

[Setup]
; How Windows knows it's the same app the next time: never change it.
AppId={{2440240A-92EF-48F2-8203-C3466F8079F5}
AppName=termamp
AppVersion={#GetStringFileInfo(Program, "ProductVersion")}
AppPublisher=termamp
AppPublisherURL=https://termamp.com
MinVersion=10.0
; For 64-bit Intel and AMD; Windows 11 on ARM runs these too.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
DefaultDirName={autopf}\termamp
DisableDirPage=yes
DisableProgramGroupPage=yes
WizardStyle=modern
SetupIconFile=..\crates\desktop\assets\icon.ico
UninstallDisplayIcon={app}\termamp.exe
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=termamp-windows-setup

[Tasks]
Name: desktop; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#Program}"; DestDir: "{app}"; DestName: "termamp.exe"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\termamp"; Filename: "{app}\termamp.exe"
Name: "{autodesktop}\termamp"; Filename: "{app}\termamp.exe"; Tasks: desktop

[Run]
Filename: "{app}\termamp.exe"; Description: "{cm:LaunchProgram,termamp}"; Flags: nowait postinstall skipifsilent
