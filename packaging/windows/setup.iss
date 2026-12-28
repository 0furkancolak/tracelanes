; The setup program for Windows, built with Inno Setup by packaging/installers.sh.
; It installs for the current user, so Windows does not ask for an administrator.
#define Name GetEnv("APP_NAME")
#define DisplayName GetEnv("APP_DISPLAY_NAME")
#define Version GetEnv("APP_VERSION")
#define Folder GetEnv("APP_FOLDER")

[Setup]
AppId=0furkancolak.{#Name}
AppName={#DisplayName}
AppVersion={#Version}
AppPublisher=Nafru
AppPublisherURL=https://{#Name}.nafru.com/en/
AppSupportURL=https://github.com/0furkancolak/{#Name}/issues
SourceDir=..\..
OutputDir=dist
OutputBaseFilename={#Folder}-setup
DefaultDirName={autopf}\{#Name}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
LicenseFile={#GetEnv("APP_LICENCE")}
SetupIconFile=packaging\windows\icon.ico
UninstallDisplayIcon={app}\icon.ico
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
; Open terminals and Explorer learn about the changed PATH.
ChangesEnvironment=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"

[Files]
Source: "dist\{#Folder}\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion
Source: "packaging\windows\icon.ico"; DestDir: "{app}"

#if GetEnv("APP_WINDOW") != ""
[Icons]
Name: "{autoprograms}\{#DisplayName}"; Filename: "{app}\{#Name}.exe"; Parameters: "{#GetEnv("APP_ARGUMENTS")}"; IconFilename: "{app}\icon.ico"

; Only an update from inside the program asks for this.
[Run]
Filename: "{app}\{#Name}.exe"; Parameters: "{#GetEnv("APP_ARGUMENTS")}"; Flags: nowait; Check: StartsAgain
#endif

[Code]
const
  EnvironmentKey = 'Environment';

{ True for an update that the running program started. }
function StartsAgain(): Boolean;
begin
  Result := ExpandConstant('{param:startagain|no}') = 'yes';
end;

{ The PATH of the user without this program, so that a second installation adds it only once. }
function PathWithoutProgram(): String;
var
  Current: String;
  Position: Integer;
begin
  if not RegQueryStringValue(HKCU, EnvironmentKey, 'Path', Current) then
    Current := '';
  Result := ';' + Current + ';';
  Position := Pos(Lowercase(';' + ExpandConstant('{app}') + ';'), Lowercase(Result));
  if Position > 0 then
    Delete(Result, Position, Length(ExpandConstant('{app}')) + 1);
  while (Length(Result) > 0) and (Result[1] = ';') do
    Delete(Result, 1, 1);
  while (Length(Result) > 0) and (Result[Length(Result)] = ';') do
    Delete(Result, Length(Result), 1);
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Others: String;
begin
  if CurStep = ssPostInstall then
  begin
    Others := PathWithoutProgram();
    if Others <> '' then
      Others := Others + ';';
    RegWriteExpandStringValue(HKCU, EnvironmentKey, 'Path', Others + ExpandConstant('{app}'));
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RegWriteExpandStringValue(HKCU, EnvironmentKey, 'Path', PathWithoutProgram());
end;
