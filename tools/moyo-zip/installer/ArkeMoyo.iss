#ifndef MoyoVersion
#define MoyoVersion "0.12.3.1"
#endif
#define Product "Arke Moyo ZIP"
#define ExeName "ArkeMoyoInstalled.exe"
#define ZipProgId "Moyokurumi.ArkeZip.Installed"

[Setup]
AppId=Moyokurumi.ArkeZip.Installed
AppName={#Product}
AppVersion={#MoyoVersion}
AppPublisher=Moyokurumi
AppPublisherURL=https://github.com/moyokurumi/Arke
DefaultDirName={localappdata}\Programs\Arke Moyo ZIP
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ChangesAssociations=yes
CloseApplications=no
UninstallDisplayIcon={app}\{#ExeName}
OutputBaseFilename=ArkeMoyo-Zip-Setup-x64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "japanese"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "{#StageDir}\ArkeMoyo.exe"; DestDir: "{app}"; DestName: "{#ExeName}"; Flags: ignoreversion
Source: "{#StageDir}\portable.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\NOTICE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\THIRD_PARTY_LICENSES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Product}"; Filename: "{app}\{#ExeName}"; WorkingDir: "{app}"

; Add an Open With option, never set the default or touch the portable ProgID.
[Registry]
Root: HKCU; Subkey: "Software\Classes\{#ZipProgId}"; ValueType: string; ValueData: "{#Product} (Installed)"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\{#ZipProgId}\DefaultIcon"; ValueType: string; ValueData: "{app}\{#ExeName},0"
Root: HKCU; Subkey: "Software\Classes\{#ZipProgId}\shell\open\command"; ValueType: string; ValueData: """{app}\{#ExeName}"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\.zip\OpenWithProgids"; ValueType: string; ValueName: "{#ZipProgId}"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Moyokurumi\ArkeZipInstalled\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#Product} (Installed)"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Moyokurumi\ArkeZipInstalled\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "Browse and extract ZIP archives in Arke."
Root: HKCU; Subkey: "Software\Moyokurumi\ArkeZipInstalled\Capabilities\FileAssociations"; ValueType: string; ValueName: ".zip"; ValueData: "{#ZipProgId}"
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Arke Moyo ZIP (Installed)"; ValueData: "Software\Moyokurumi\ArkeZipInstalled\Capabilities"; Flags: uninsdeletevalue
