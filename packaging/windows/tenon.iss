; Tenon per-user installer (Inno Setup 6 or 7). Follows the shared Handcut Windows
; installer standard (https://github.com/handcut-sh/.github/blob/main/templates/handcut-windows.iss).
; Built by the release workflow:
;   ISCC /DAppId=<windows-app-id> /DAppVersion=0.3.0 /DExe=tenon.exe /DOutputDir=dist packaging\windows\tenon.iss
; AppId comes from `windows-app-id` in crates/tenon/Cargo.toml (the only place it is written).
; Never needs administrator rights: it installs for the current user only, into the same
; folder as `tenon.exe --install` (%LOCALAPPDATA%\Programs\Tenon), so the in-app updater
; works the same for both, and registers itself under HKCU.
#ifndef AppId
  #error AppId is required: pass /DAppId= with windows-app-id from crates/tenon/Cargo.toml
#endif
; Inno reads a leading "{{" as a literal "{": the setting becomes {GUID}.
#define AppIdSetting "{{" + AppId + "}"
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef Exe
  #define Exe "tenon.exe"
#endif
#ifndef OutputDir
  #define OutputDir "."
#endif

[Setup]
AppId={#AppIdSetting}
AppName=Tenon
; "Installed apps" shows this name; without it Inno appends "version <AppVersion>".
AppVerName=Tenon
AppVersion={#AppVersion}
AppPublisher=Handcut
AppPublisherURL=https://github.com/handcut-sh/tenon
AppSupportURL=https://github.com/handcut-sh/tenon/issues
AppUpdatesURL=https://github.com/handcut-sh/tenon/releases
DefaultDirName={userpf}\Tenon
DefaultGroupName=Tenon
DisableProgramGroupPage=yes
; "lowest" and no override (the default): Setup never asks for elevation; even started
; as administrator it keeps the per-user install.
PrivilegesRequired=lowest
UsePreviousPrivileges=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2
SolidCompression=yes
; A running Tenon keeps tenon.exe locked: Setup offers to close it (and closes it when
; silent), then starts it again.
CloseApplications=yes
UninstallDisplayIcon={app}\tenon.exe
OutputDir={#OutputDir}
OutputBaseFilename=tenon-{#AppVersion}-windows-x64-setup
WizardStyle=modern
SetupIconFile=..\..\crates\tenon\assets\tenon.ico

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "tenon.exe"; Flags: ignoreversion

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Icons]
; The same Start menu shortcut `tenon.exe --install` makes, so an older install's is reused.
Name: "{userprograms}\Tenon"; Filename: "{app}\tenon.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\Tenon"; Filename: "{app}\tenon.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\tenon.exe"; Description: "{cm:LaunchProgram,Tenon}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Left behind by the in-app updater.
Type: files; Name: "{app}\tenon.exe.old"
Type: files; Name: "{app}\tenon.exe.new"

[Code]
const
  // The "Installed apps" entry `tenon.exe --install` writes (crates/tenon/src/update/setup.rs).
  LegacyEntry = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Tenon';

procedure CurStepChanged(CurStep: TSetupStep);
begin
  // A copy installed with `--install` lives in the same folder; this installer's entry
  // replaces its entry, so "Installed apps" lists Tenon once.
  if CurStep = ssPostInstall then
    RegDeleteKeyIncludingSubkeys(HKCU, LegacyEntry);
end;

// Asks a running Tenon to close (as its window's close button would), then makes sure it
// has, so its file can be removed.
procedure StopTenon();
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/IM tenon.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(2000);
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/IM tenon.exe /F', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then StopTenon();
end;
