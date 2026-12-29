; Built by `just dist`, from the folder that it makes first. Installs for one person, without admin rights.
; It copies files and asks. What Windows knows about SkimViewer is written by `skimviewer --register`, which Preferences uses too.

#define Name "SkimViewer"
#ifndef Version
  #error Pass the version: ISCC /DVersion=1.2.3 skimviewer.iss
#endif
#define Dist "..\target\dist\SkimViewer"
; The one in skimviewer.wxs
#define MsiUpgradeCode "{0BB6D5B5-0E9E-4C7B-9C1B-5B7E3F0C2A61}"
#define Icons "..\assets\skimviewer-icons"

[Setup]
; Never change it, or an update would become a second installation
AppId={{E27CCB11-5A57-4FC0-9A2E-8779AB6022B5}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
AppPublisher={#Name}
AppPublisherURL=https://github.com/dukesmith0/skimviewer
VersionInfoVersion={#Version}
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19045
DefaultDirName={autopf}\{#Name}
; /DIR= still changes it
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
; What is switched on may have changed in Preferences since, so the page asks Windows and not the last installation
UsePreviousTasks=no
OutputDir=..\target\dist
OutputBaseFilename={#Name}-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern dynamic
SetupIconFile={#Icons}\windows\skimviewer.ico
WizardImageFile={#Icons}\installer\wizard-large-164x314.bmp,{#Icons}\installer\wizard-large-328x628.bmp
WizardSmallImageFile={#Icons}\installer\wizard-small-55.bmp,{#Icons}\installer\wizard-small-110.bmp,{#Icons}\installer\wizard-small-138.bmp
UninstallDisplayIcon={app}\skimviewer.exe
UninstallDisplayName={#Name}
ChangesEnvironment=yes
; NotInUse asks for that, because Windows cannot close an assistant's connection
CloseApplications=no
; Cancelling an update would take away the new files, and the old ones are gone by then
AllowCancelDuringInstall=no

[Messages]
WizardSelectTasks=Options
SelectTasksDesc=All of this can be changed later in SkimViewer, under Preferences.
SelectTasksLabel2=Choose what you want, then click Install.

[Tasks]
Name: step; Description: ".step"; GroupDescription: "Make {#Name} the default for:"
Name: stp; Description: ".stp"; GroupDescription: "Make {#Name} the default for:"
Name: stl; Description: ".stl"; GroupDescription: "Make {#Name} the default for:"
Name: thumbnails; Description: "Pictures of models in Explorer"; GroupDescription: "Also:"; Flags: unchecked
Name: command; Description: "The command skimview for terminals and scripts"; GroupDescription: "Also:"
Name: desktop; Description: "Shortcut on the desktop"; GroupDescription: "Also:"; Flags: unchecked

[InstallDelete]
; Never the first time: with /DIR= the folder may belong to somebody else. What goes from the kernel is in CurStepChanged
Type: files; Name: "{app}\skimview_thumbnail*.old"; Check: IsUpdate

[Files]
Source: "{#Dist}\*"; DestDir: "{app}"; Excludes: "skimview_thumbnail.dll"; Flags: ignoreversion recursesubdirs
Source: "{#Dist}\skimview_thumbnail.dll"; DestDir: "{app}"; Flags: ignoreversion; BeforeInstall: SetAside

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\skimviewer.exe"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\skimviewer.exe"; Tasks: desktop

[Run]
Filename: "{app}\skimviewer.exe"; Description: "Start {#Name}"; Flags: nowait postinstall skipifsilent
Filename: "ms-settings:defaultapps?registeredAppUser={#Name}"; Description: "Choose {#Name} for {code:Others} in Windows Settings"; Flags: shellexec nowait postinstall skipifsilent; Check: AnyOthers

[Code]
const
  Associations = 'Software\{#Name}\Capabilities\FileAssociations';
  Thumbnails = 'Software\Classes\CLSID\{56E19C19-E431-45F8-A846-761EAC2D0D19}\InprocServer32';
  FriendlyName = 4;
  ProgId = 20;

var
  Preset, Update: Boolean;

function IsUpdate: Boolean;
begin
  Result := Update;
end;

function AssocQueryString(Flags, What: Integer; Ending: String; Extra: Cardinal; Answer: String; var Size: Cardinal): Integer;
  external 'AssocQueryStringW@shlwapi.dll stdcall';

{ What Windows opens these files with. Empty if nobody has chosen anything. }
function Opens(Ending: String; What: Integer): String;
var
  Size: Cardinal;
begin
  Size := 260;
  SetLength(Result, Size);
  { 0x400: only what is chosen, and not the dialog "How do you want to open this file?" }
  if AssocQueryString($400, What, Ending, 0, Result, Size) = 0 then
    SetLength(Result, Size - 1)
  else
    Result := '';
end;

function Ours(Ending: String): Boolean;
begin
  Result := Pos('SkimViewer.', Opens(Ending, ProgId)) = 1;
end;

function Ending(I: Integer): String;
begin
  case I of
    0: Result := 'step';
    1: Result := 'stp';
  else
    Result := 'stl';
  end;
end;

{ The ticked types that Windows does not open with us yet. Only the person can change that. }
function Others(Param: String): String;
var
  I: Integer;
begin
  Result := '';
  for I := 0 to 2 do
    if WizardIsTaskSelected(Ending(I)) and not Ours('.' + Ending(I)) then begin
      if Result <> '' then
        Result := Result + ', ';
      Result := Result + '.' + Ending(I);
    end;
end;

function AnyOthers: Boolean;
begin
  Result := Others('') <> '';
end;

{ Whether this entry belongs to the installed copy, and not to a portable one. }
function PointsHere(Key: String): Boolean;
var
  Value: String;
begin
  Result := RegQueryStringValue(HKCU, Key, '', Value) and (Pos(Lowercase(ExpandConstant('{app}\')), Lowercase(Value)) > 0);
end;

{ An update shows what is switched on now. The first time, a type that another program opens is not ticked, and says which.
  Programs that were removed often leave their entry behind. They have no name any more, and do not count. }
procedure FillIn;
var
  I, J: Integer;
  Name, Kind: String;
begin
  Update := FileExists(ExpandConstant('{app}\skimviewer.exe'));
  for I := 0 to 2 do begin
    Name := '.' + Ending(I);
    if Update then begin
      if I < 2 then
        Kind := 'SkimViewer.step'
      else
        Kind := 'SkimViewer.stl';
      if not RegValueExists(HKCU, Associations, Name) or not PointsHere('Software\Classes\' + Kind + '\shell\open\command') then
        WizardSelectTasks('!' + Ending(I));
    end else if (Opens(Name, FriendlyName) <> '') and not Ours(Name) then begin
      WizardSelectTasks('!' + Ending(I));
      for J := 0 to WizardForm.TasksList.Items.Count - 1 do
        if WizardForm.TasksList.ItemCaption[J] = Name then
          WizardForm.TasksList.ItemCaption[J] := Name + ' (now ' + Opens(Name, FriendlyName) + ')';
    end;
  end;
  if Update then begin
    if PointsHere(Thumbnails) then
      WizardSelectTasks('thumbnails');
    if not RegQueryStringValue(HKCU, 'Environment', 'Path', Name) then
      Name := '';
    StringChangeEx(Name, '"', '', True);
    StringChangeEx(Name, '\;', ';', True);
    if Pos(Lowercase(';' + ExpandConstant('{app}') + ';'), Lowercase(';' + RemoveBackslash(Name) + ';')) = 0 then
      WizardSelectTasks('!command');
    if FileExists(ExpandConstant('{autodesktop}\{#Name}.lnk')) then
      WizardSelectTasks('desktop');
  end;
  { What somebody asked for on the command line counts more. }
  if ExpandConstant('{param:MERGETASKS}') <> '' then
    WizardSelectTasks(ExpandConstant('{param:MERGETASKS}'));
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID <> wpSelectTasks then
    exit;
  WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall);
  if not Preset and (ExpandConstant('{param:TASKS|-}') = '-') then
    FillIn;
  Preset := True;
end;

{ Switches on what is named, and everything else off. }
procedure Register(Names, Advice: String);
var
  Code: Integer;
begin
  if not Exec(ExpandConstant('{app}\skimviewer.exe'), '--register' + Names, '', SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
    SuppressibleMsgBox('Windows did not take all of the options. ' + Advice, mbError, MB_OK, IDOK);
end;

{ Windows keeps the DLL for the thumbnails loaded for a while. Then it cannot be replaced or deleted, but it can be moved. }
procedure SetAside;
var
  Dll, Old: String;
begin
  Dll := ExpandConstant('{app}\skimview_thumbnail.dll');
  if FileExists(Dll) and not DeleteFile(Dll) then begin
    Old := 'skimview_thumbnail ' + GetDateTimeString('yyyymmddhhnnss', #0, #0) + '.old';
    RenameFile(Dll, GetTempDir + Old);
    { It cannot go to another drive. There the next update deletes it. }
    if FileExists(Dll) then
      RenameFile(Dll, ExpandConstant('{app}\') + Old);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Names: String;
  All, Dropped: TArrayOfString;
  I: Integer;
begin
  if CurStep <> ssPostInstall then
    exit;
  All := ['step', 'stp', 'stl', 'thumbnails', 'command'];
  for I := 0 to GetArrayLength(All) - 1 do
    if WizardIsTaskSelected(All[I]) then
      Names := Names + ' ' + All[I];
  Register(Names, 'You can switch them on or off in SkimViewer, under Preferences.');
  { What an older version had in the folder kernel and this one does not. By name, because somebody else may have files there.
    install_check.py finds a missing name, but only of the version that it updates from. }
  Dropped := ['FreeImage.dll', 'Iex.dll', 'IlmThread.dll', 'Imath.dll', 'Lerc.dll', 'OpenEXR.dll', 'OpenEXRCore.dll', 'VCOMP140.DLL', 'brotlicommon.dll',
    'brotlidec.dll', 'deflate.dll', 'freetype.dll', 'jpeg8.dll', 'lcms2.dll', 'liblzma.dll', 'libpng16.dll', 'libsharpyuv.dll', 'libwebp.dll',
    'libwebpmux.dll', 'openjp2.dll', 'openjph.dll', 'raw.dll', 'tiff.dll', 'zlib.dll', 'zstd.dll'];
  if Update then
    for I := 0 to GetArrayLength(Dropped) - 1 do
      DeleteFile(ExpandConstant('{app}\kernel\') + Dropped[I]);
  { An update that does not want it any more }
  if Update and not WizardIsTaskSelected('desktop') then
    DeleteFile(ExpandConstant('{autodesktop}\{#Name}.lnk'));
end;

{ Otherwise there would be two entries under Apps, and removing one would break the other. }
function InitializeSetup: Boolean;
begin
  Result := not IsMsiProductInstalled('{#MsiUpgradeCode}', 0);
  if not Result then
    SuppressibleMsgBox('SkimViewer was installed with SkimViewer.msi. Update it with that one, or remove it first in Windows Settings, under Apps.', mbError, MB_OK, IDOK);
end;

{ Files that are in use can neither be replaced nor deleted. }
function NotInUse: Boolean;
begin
  Result := True;
  while Result and CheckForMutexes('{#Name}') do
    Result := SuppressibleMsgBox('SkimViewer is still in use. Close its windows, and assistants that are connected to it, then click Retry.', mbError, MB_RETRYCANCEL, IDCANCEL) = IDRETRY;
end;

function InitializeUninstall: Boolean;
begin
  Result := NotInUse;
end;

{ The last moment before anything changes. A portable copy may stay open during the first installation. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Update := FileExists(ExpandConstant('{app}\skimviewer.exe'));
  if Update and not NotInUse then
    Result := 'SkimViewer is still in use. Nothing has been changed.';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Data: String;
begin
  if CurUninstallStep = usUninstall then begin
    Register('', 'To take the rest away, install SkimViewer again and then remove it.');
    SetAside;
  end;
  Data := ExpandConstant('{localappdata}\{#Name}');
  if (CurUninstallStep = usPostUninstall) and DirExists(Data) then
    if SuppressibleMsgBox('Also delete your settings and the converted copies of your models?' #13#13 'Your own files are not touched.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      DelTree(Data, True, True, True);
end;
