; Per-user Inno Setup 6 installer adapted from JacaPlan. See NOTICE.
#define BaseName "cydervis-" + AppVersion + "-windows-x86_64"

[Setup]
AppId=com.cyborgdynamics.CyderVis
AppName=CyderVis
AppVersion={#AppVersion}
AppPublisher=Cyborg Dynamics Engineering
AppPublisherURL=https://github.com/cyborg-dynamics-engineering/cyder-vis
VersionInfoVersion={#AppVersion}.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\CyderVis
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\cydervis.exe
SetupIconFile={#AppIcon}
OutputDir=..\dist
OutputBaseFilename={#BaseName}-setup
Compression=lzma2
SolidCompression=yes
ChangesAssociations=yes
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\dist\{#BaseName}.exe"; DestDir: "{app}"; DestName: "cydervis.exe"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\CyderVis"; Filename: "{app}\cydervis.exe"
Name: "{userdesktop}\CyderVis"; Filename: "{app}\cydervis.exe"; Tasks: desktopicon

[Registry]
; Register Open With choices without replacing existing defaults.
Root: HKCU; Subkey: "Software\Classes\.cydervis\OpenWithProgids"; ValueType: string; ValueName: "CyderVis.Project"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\CyderVis.Project"; ValueType: string; ValueName: ""; ValueData: "CyderVis project"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\CyderVis.Project\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\cydervis.exe"",0"
Root: HKCU; Subkey: "Software\Classes\CyderVis.Project\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\cydervis.exe"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\.cyderworkspace\OpenWithProgids"; ValueType: string; ValueName: "CyderVis.Workspace"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKCU; Subkey: "Software\Classes\CyderVis.Workspace"; ValueType: string; ValueName: ""; ValueData: "CyderVis workspace"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\CyderVis.Workspace\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\cydervis.exe"",0"
Root: HKCU; Subkey: "Software\Classes\CyderVis.Workspace\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\cydervis.exe"" ""%1"""

[UninstallDelete]
Type: files; Name: "{app}\cydervis.exe.cydervis-previous"
