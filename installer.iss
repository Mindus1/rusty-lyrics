; Packs the release build into target\rusty-lyrics-setup.exe (Inno Setup 6.7): iscc installer.iss
; For this user only, so neither installing nor updating asks for an administrator.
#define Exe "target\release\rusty-lyrics.exe"
#define Version GetStringFileInfo(Exe, PRODUCT_VERSION)

[Setup]
AppId={{0C27E859-A447-4AB5-9558-1477C1D4526B}
AppName=Rusty lyrics
AppVersion={#Version}
AppPublisher=Mindus1
AppPublisherURL=https://github.com/Mindus1/rusty-lyrics
VersionInfoVersion={#Version}
DefaultDirName={autopf}\Rusty lyrics
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
ShowLanguageDialog=auto
WizardStyle=modern dynamic
WizardSmallImageFile=assets\icon.png
SetupIconFile=assets\icon.ico
UninstallDisplayIcon={app}\rusty-lyrics.exe
OutputDir=target
OutputBaseFilename=rusty-lyrics-setup

[Languages]
Name: en; MessagesFile: compiler:Default.isl
Name: de; MessagesFile: compiler:Languages\German.isl
Name: es; MessagesFile: compiler:Languages\Spanish.isl
Name: fr; MessagesFile: compiler:Languages\French.isl

[Files]
Source: {#Exe}; DestDir: {app}; Flags: ignoreversion

; WinRust's search (Alt+Space) lists these with their icons, which it does not do for the commands of a mod
[Icons]
Name: "{autoprograms}\Rusty lyrics"; Filename: "{app}\rusty-lyrics.exe"
Name: "{autoprograms}\Rusty lyrics update"; Filename: "{app}\rusty-lyrics.exe"; Parameters: "--update"; IconFilename: "{app}\rusty-lyrics.exe"; IconIndex: 1

[Run]
Filename: "{app}\rusty-lyrics.exe"; Flags: nowait

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/f /im rusty-lyrics.exe"; Flags: runhidden; RunOnceId: stop

[UninstallDelete]
Type: files; Name: "{userappdata}\WinRust\mods\rusty-lyrics-start.txt"

[Code]
// A running program keeps its file open, and one from another folder (0.1.1 had no installer) keeps the new one from starting.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/f /im rusty-lyrics.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;
