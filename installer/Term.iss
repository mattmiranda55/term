; Makes Term-Setup.exe with Inno Setup: iscc /DVersion=0.1.0 installer\Term.iss
; It installs for one user, so it needs no admin password.

#ifndef Version
  #error Say which version this is, with /DVersion=0.1.0
#endif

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
; Also Windows on Arm, which runs x64 apps.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; The first Windows with the terminal support that Term needs.
MinVersion=10.0.17763
WizardStyle=modern
SetupIconFile=..\icon\AppIcon.ico
UninstallDisplayIcon={app}\Term.exe
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\build
OutputBaseFilename=Term-Setup

[Files]
Source: "..\build\rune\release\term.exe"; DestDir: "{app}"; DestName: "Term.exe"; Flags: ignoreversion
Source: "..\fonts\OFL.txt"; DestDir: "{app}"; DestName: "Paper Mono License.txt"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Term"; Filename: "{app}\Term.exe"

[Registry]
; Term adds this itself when it starts at login. It has to go with Term.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Term"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\Term.exe"; Description: "Open Term"; Flags: nowait postinstall skipifsilent
Filename: "{app}\Term.exe"; Flags: nowait; Check: IsUpdate

[Code]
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
