; Compile a staged package with Inno Setup 6.
#ifndef PackageVersion
  #define PackageVersion "2.0.0"
#endif
[Setup]
AppId={{C91A1556-C4A1-4DAA-8EC8-B5D5FC7A6F10}
AppName=Open Kitten
AppVersion={#PackageVersion}
AppPublisher=Open Kitten
DefaultDirName={localappdata}\Programs\OpenKitten
DefaultGroupName=Open Kitten
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\release
OutputBaseFilename=OpenKitten-2.0.0-setup
SetupIconFile=..\assets\icon.ico
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
SetupLogging=yes
UninstallDisplayIcon={app}\OpenKitten.exe
VersionInfoVersion={#PackageVersion}.0
VersionInfoProductName=Open Kitten
[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
[Files]
#ifdef RustPayload
Source: "..\dist\OpenKitten\OpenKitten.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\OpenKitten\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion
#else
Source: "..\dist\OpenKitten\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
#endif
[Icons]
Name: "{group}\Open Kitten"; Filename: "{app}\OpenKitten.exe"
[Run]
Filename: "{app}\OpenKitten.exe"; Description: "Ouvrir Open Kitten"; Flags: nowait postinstall skipifsilent
; User data is intentionally retained on uninstall.
