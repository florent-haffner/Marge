; Relief installer for Windows (Inno Setup 6).
;
;   iscc /DAppVersion=0.2.2 packaging\windows\relief.iss
;
; Built by .github/workflows/release.yml (and checked by ci.yml) after
; `cargo build --release`. It installs Relief for the current user, without
; administrator rights, in %LOCALAPPDATA%\Programs\Relief, with a Start menu
; entry, an optional desktop shortcut and an uninstaller listed in
; "Installed apps". The fixed AppId makes every new version replace the
; previous one instead of installing beside it; a running Relief is closed
; first. Relief's own updater later replaces Relief.exe in the same folder.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6F0D2C4B-8E3A-4B1F-9C57-2A8E4D1B7F30}
AppName=Relief
AppVersion={#AppVersion}
AppVerName=Relief {#AppVersion}
AppPublisher=Florent Haffner
AppPublisherURL=https://github.com/florent-haffner/Relief
AppSupportURL=https://github.com/florent-haffner/Relief/issues
AppUpdatesURL=https://github.com/florent-haffner/Relief/releases
DefaultDirName={localappdata}\Programs\Relief
DefaultGroupName=Relief
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=Relief-{#AppVersion}-windows-x86_64-setup
SetupIconFile=Relief.ico
UninstallDisplayIcon={app}\Relief.exe
UninstallDisplayName=Relief
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
ShowLanguageDialog=auto

; English first: it is the fallback when the system's language is not listed.
[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\..\target\release\Relief.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\dist\THIRD_PARTY_LICENSES.html"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
Name: "{autoprograms}\Relief"; Filename: "{app}\Relief.exe"
Name: "{autodesktop}\Relief"; Filename: "{app}\Relief.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Relief.exe"; Description: "{cm:LaunchProgram,Relief}"; Flags: nowait postinstall skipifsilent
