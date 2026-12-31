; Inno Setup Script para RGB CtrlDeck v1.2.2
; Uso: iscc packaging\rgb-ctrldeck.iss

#define MyAppName "RGB CtrlDeck"
#define MyAppVersion "1.2.2"
#define MyAppPublisher "RGB CtrlDeck"
#define MyAppExeName "rgb-ctrldeck-engine.exe"
#define MyAppUiExeName "rgb-ctrldeck-ui.exe"

[Setup]
AppId={{8D6E4E1F-7B3A-4C5E-9A12-1B2C3D4E5F60}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\RGB CtrlDeck
DefaultGroupName={#MyAppName}
PrivilegesRequired=lowest
CloseApplications=yes
LicenseFile=..\LICENSE
SetupIconFile=..\assets\brand\app.ico
UninstallDisplayIcon={app}\app.ico
OutputDir=..\dist
OutputBaseFilename=RGB-CtrlDeck-v{#MyAppVersion}-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Files]
Source: "..\target\release\rgb-ctrldeck-engine.exe"; DestDir: "{app}"; Flags: ignoreversion restartreplace
Source: "..\target\release\rgb-ctrldeck-ui.exe"; DestDir: "{app}"; Flags: ignoreversion restartreplace
Source: "..\target\release\rgb-ctrldeck-cli.exe"; DestDir: "{app}"; Flags: ignoreversion restartreplace
Source: "..\target\release\rgb-ctrldeck-sensor-helper.exe"; DestDir: "{app}"; Flags: ignoreversion restartreplace
Source: "..\target\release\rgb-ctrldeck-ram-helper.exe"; DestDir: "{app}"; Flags: ignoreversion restartreplace
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\brand\app.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\crates\ui\assets\fonts\NOTICE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\crates\ui\assets\fonts\OFL-*.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\app.ico"
Name: "{group}\{#MyAppName} (Interface)"; Filename: "{app}\{#MyAppUiExeName}"; IconFilename: "{app}\app.ico"
Name: "{group}\Desinstalar {#MyAppName}"; Filename: "{uninstallexe}"

[Tasks]
Name: "autostart"; Description: "Iniciar {#MyAppName} com o Windows"; Flags: unchecked

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "RGBCtrlDeck"; ValueData: """{app}\{#MyAppExeName}"""; Flags: uninsdeletevalue; Tasks: autostart
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "RGB95"; Flags: deletevalue uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Iniciar {#MyAppName} agora"; Flags: nowait postinstall skipifsilent
