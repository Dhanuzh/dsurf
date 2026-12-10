; dsurf installer (Inno Setup 6). Built on CI by .github/workflows/release.yml:
;   iscc /DVersion=0.0.1 /DSource=target\dsurf /DOutDir=. packaging\windows\dsurf.iss
; Per-user install (no admin prompt) into %LOCALAPPDATA%\Programs\dsurf, with
; Start-menu and optional desktop shortcuts and an entry in
; Settings > Apps > Installed apps for uninstalling. The browser profile in
; %LOCALAPPDATA%\dsurf\User Data is left alone on uninstall unless the user
; ticks "also remove my data".
;
; In-app updates run this installer with /VERYSILENT /SUPPRESSMSGBOXES
; /NORESTART; it closes a running dsurf, replaces the files and starts dsurf
; again.

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef Source
  #define Source "..\..\target\dsurf"
#endif
#ifndef OutDir
  #define OutDir "."
#endif

[Setup]
AppId={{6E0D2B53-5B7C-4C55-9E2B-8D2F2B0C1D5A}
AppName=dsurf
AppVersion={#Version}
AppVerName=dsurf {#Version}
AppPublisher=dsurf contributors
AppPublisherURL=https://github.com/Dhanuzh/dsurf
AppSupportURL=https://github.com/Dhanuzh/dsurf/issues
AppUpdatesURL=https://github.com/Dhanuzh/dsurf/releases
DefaultDirName={localappdata}\Programs\dsurf
DefaultGroupName=dsurf
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutDir}
OutputBaseFilename=dsurf-{#Version}-windows-x86_64-setup
SetupIconFile=..\..\crates\dsurf-branding\assets\dsurf.ico
UninstallDisplayIcon={app}\dsurf.exe
UninstallDisplayName=dsurf
Compression=lzma2/max
SolidCompression=yes
LZMAUseSeparateProcess=yes
WizardStyle=modern
CloseApplications=force
RestartApplications=no
LicenseFile=..\..\LICENSE
VersionInfoVersion={#Version}
VersionInfoProductName=dsurf
VersionInfoDescription=dsurf browser installer

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Source}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs; Excludes: "*.pdb,*.lib"

[InstallDelete]
; Files of the earlier Chromium-based builds must not linger.
Type: filesandordirs; Name: "{app}\locales"
Type: files; Name: "{app}\*.dll"
Type: files; Name: "{app}\*.pak"
Type: files; Name: "{app}\*.bin"
Type: files; Name: "{app}\icudtl.dat"

[Icons]
Name: "{autoprograms}\dsurf"; Filename: "{app}\dsurf.exe"; Comment: "dsurf browser"
Name: "{autodesktop}\dsurf"; Filename: "{app}\dsurf.exe"; Tasks: desktopicon; Comment: "dsurf browser"

[Run]
; Interactive: a "Launch dsurf" checkbox. Silent (in-app update): starts dsurf
; again on its own.
; With /NOLAUNCH (an update installed as dsurf quits) it does not.
Filename: "{app}\dsurf.exe"; Description: "{cm:LaunchProgram,dsurf}"; Flags: nowait postinstall; Check: ShouldLaunch

[UninstallDelete]
Type: files; Name: "{localappdata}\dsurf\running.json"

[Code]
var
  RemoveData: Boolean;

{ False when started with /NOLAUNCH. }
function ShouldLaunch(): Boolean;
begin
  Result := Pos('/NOLAUNCH', Uppercase(GetCmdTail())) = 0;
end;

{ True while any dsurf.exe process is alive. }
function DsurfRunning(): Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{cmd}'),
    '/C tasklist /NH /FI "IMAGENAME eq dsurf.exe" | find /I "dsurf.exe" >NUL',
    '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

{ An in-app update starts this installer and then dsurf quits; wait for it
  to be gone, or files end up half replaced and
  dsurf no longer starts. After 20 s, stop what is left. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  I, Code: Integer;
begin
  Result := '';
  for I := 1 to 40 do
  begin
    if not DsurfRunning() then exit;
    Sleep(500);
  end;
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /T /IM dsurf.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  for I := 1 to 20 do
  begin
    if not DsurfRunning() then exit;
    Sleep(500);
  end;
  Result := 'dsurf is still running. Close it and run the installer again.';
end;

function InitializeUninstall(): Boolean;
begin
  Result := True;
  RemoveData := (not UninstallSilent) and
    (MsgBox('Also remove your dsurf data (tabs, history, bookmarks, settings, logins)?' + #13#10 +
            'Choose No to keep it for a later reinstall.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if (CurUninstallStep = usPostUninstall) and RemoveData then
    DelTree(ExpandConstant('{localappdata}\dsurf'), True, True, True);
  if CurUninstallStep = usPostUninstall then
  begin
    { dsurf's "default browser" registration (HKCU) }
    RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Clients\StartMenuInternet\dsurf');
    RegDeleteKeyIncludingSubkeys(HKCU, 'Software\Classes\dsurfURL');
    RegDeleteValue(HKCU, 'Software\RegisteredApplications', 'dsurf');
  end;
end;
