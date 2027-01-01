; Makes Term-Setup.exe with Inno Setup: iscc /DVersion=0.1.0 installer\Term.iss
; It installs for one user, so it needs no admin password.

#ifndef Version
  #error Say which version this is, with /DVersion=0.1.0
#endif
#define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"

[Setup]
; Windows finds an older version with this. Never change it.
AppId={{8E01E523-FC9C-479A-BF1D-4598BFADE084}
AppName=Term
AppVersion={#Version}
AppVerName=Term {#Version}
AppPublisherURL=https://github.com/mattmiranda55/term
VersionInfoVersion={#Version}
PrivilegesRequired=lowest
DefaultDirName={userpf}\Term
DisableDirPage=yes
DisableProgramGroupPage=yes
; It would only repeat the two boxes.
DisableReadyPage=yes
; Also Windows on Arm, which runs x64 apps.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; The first Windows with the terminal support that Term needs.
MinVersion=10.0.17763
WizardStyle=modern
; Drawn by scripts/build-backgrounds.swift. With a picture, Setup looks the same in a light and a dark Windows.
WizardBackImageFile=background.png
WizardSmallImageFile=..\docs\icon.png
WizardImageFile=..\docs\icon.png
; The boxes show what is set now instead, because Term can change it too.
UsePreviousTasks=no
SetupIconFile=..\icon\AppIcon.ico
UninstallDisplayIcon={app}\Term.exe
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\build
OutputBaseFilename=Term-Setup

[Tasks]
Name: "desktop"; Description: "Create a desktop shortcut"; Flags: unchecked
Name: "login"; Description: "Start Term when I sign in"; Flags: unchecked

[InstallDelete]
Type: files; Name: "{userdesktop}\Term.lnk"; Tasks: not desktop; Check: not WizardSilent

[Files]
Source: "..\build\rune\release\term.exe"; DestDir: "{app}"; DestName: "Term.exe"; Flags: ignoreversion
Source: "..\fonts\OFL.txt"; DestDir: "{app}"; DestName: "Paper Mono License.txt"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Term"; Filename: "{app}\Term.exe"
Name: "{userdesktop}\Term"; Filename: "{app}\Term.exe"; Tasks: desktop

[Registry]
; The same as "Start at login" in Term's settings, which can also add it. It has to go with Term.
Root: HKCU; Subkey: "{#RunKey}"; ValueName: "Term"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "{#RunKey}"; ValueName: "Term"; ValueType: string; ValueData: """{app}\Term.exe"""; Tasks: login
Root: HKCU; Subkey: "{#RunKey}"; ValueName: "Term"; ValueType: none; Flags: dontcreatekey deletevalue; Tasks: not login; Check: not WizardSilent

[Run]
Filename: "{app}\Term.exe"; Description: "Open Term"; Flags: nowait postinstall skipifsilent
Filename: "{app}\Term.exe"; Flags: nowait; Check: IsUpdate

[Code]
var
  KnowsTasks: Boolean;

function OpenProcess(Access: Cardinal; Inherit: Boolean; Id: Cardinal): THandle;
  external 'OpenProcess@kernel32.dll stdcall';
function WaitForSingleObject(Process: THandle; Milliseconds: Cardinal): Cardinal;
  external 'WaitForSingleObject@kernel32.dll stdcall';
function CloseHandle(Process: THandle): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';

{ Term starts this with /UPDATE and its process number when it updates itself. }
function IsUpdate: Boolean;
begin
  Result := ExpandConstant('{param:UPDATE|}') <> '';
end;

function InitializeSetup: Boolean;
var
  Process: THandle;
begin
  if IsUpdate then
  begin
    Process := OpenProcess($100000 { SYNCHRONIZE }, False, StrToInt(ExpandConstant('{param:UPDATE|}')));
    if Process <> 0 then
    begin
      WaitForSingleObject(Process, 30000);
      CloseHandle(Process);
    end;
  end;
  Result := True;
end;

{ Ticks what is set already. Leaving it ticked keeps it, and unticking it removes it. }
procedure CurPageChanged(Page: Integer);
begin
  if (Page = wpSelectTasks) and not KnowsTasks then
  begin
    KnowsTasks := True;
    if FileExists(ExpandConstant('{userdesktop}\Term.lnk')) then
      WizardSelectTasks('desktop');
    if RegValueExists(HKCU, '{#RunKey}', 'Term') then
      WizardSelectTasks('login');
  end;
end;
