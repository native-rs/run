[Setup]
AppId=native.Run
AppName=Run
AppVersion=0.2.4
AppPublisher=native.
DefaultDirName={localappdata}\Programs\native\Run
DefaultGroupName=native.
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
WizardStyle=modern
SetupIconFile=assets\mark.ico
UninstallDisplayIcon={app}\Run.exe
OutputDir=dist
OutputBaseFilename=Run-Setup-0.2.4-x64
Compression=lzma2
[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
[Files]
Source: "vendor\native-desktop\LICENSE"; DestDir: "{app}"; DestName: "gpui-apache.txt"; Flags: ignoreversion
Source: "assets\Inter-OFL.txt"; DestDir: "{app}"; DestName: "Inter-LICENSE.txt"; Flags: ignoreversion
Source: "target\release\Run.exe"; DestDir: "{app}"; Flags: ignoreversion
[Icons]
Name: "{autoprograms}\native.\Run"; Filename: "{app}\Run.exe"
[Run]
Filename: "{app}\Run.exe"; Parameters: "--native-register"; Flags: runhidden waituntilterminated
Filename: "{app}\Run.exe"; Description: "Открыть Run"; Flags: nowait postinstall skipifsilent
[UninstallRun]
Filename: "{app}\Run.exe"; Parameters: "--native-unregister"; Flags: runhidden waituntilterminated; RunOnceId: "native-run-unregister"
