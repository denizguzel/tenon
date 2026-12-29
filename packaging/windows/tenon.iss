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
; Makes Windows draw the shortcuts again: it keeps showing an older version's icon otherwise.
ChangesAssociations=yes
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

// Touches any pinned taskbar shortcut pointing at Tenon so Windows 10/11 re-reads the
// updated executable's icon when ChangesAssociations notifies Explorer right after.
procedure RefreshTaskbarIcon();
var
  ScriptPath: String;
  Script: String;
  Code: Integer;
begin
  ScriptPath := ExpandConstant('{tmp}\handcut-refresh-icon.ps1');
  Script :=
    'param([string]$TargetExe)' + #13#10 +
    'try {' + #13#10 +
    '  $tb = Join-Path $env:APPDATA "Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"' + #13#10 +
    '  $ws = New-Object -ComObject WScript.Shell' + #13#10 +
    '  Get-ChildItem -LiteralPath $tb -Filter "*.lnk" -ErrorAction SilentlyContinue | ForEach-Object {' + #13#10 +
    '    $s = $ws.CreateShortcut($_.FullName)' + #13#10 +
    '    if ($s.TargetPath -ieq $TargetExe) { $s.Save() }' + #13#10 +
    '  }' + #13#10 +
    '} catch {}' + #13#10;
  if SaveStringToFile(ScriptPath, Script, False) then
  begin
    Exec(
      ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
      '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "' + ScriptPath + '" "' +
      ExpandConstant('{app}\tenon.exe') + '"',
      '', SW_HIDE, ewWaitUntilTerminated, Code
    );
    DeleteFile(ScriptPath);
  end;
  Exec(ExpandConstant('{sys}\ie4uinit.exe'), '-show', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  // A copy installed with `--install` lives in the same folder; this installer's entry
  // replaces its entry, so "Installed apps" lists Tenon once.
  if CurStep = ssPostInstall then
  begin
    RegDeleteKeyIncludingSubkeys(HKCU, LegacyEntry);
    RefreshTaskbarIcon();
  end;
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

// Locale-independent Windows 10/11 taskbar & Start unpin via IStartMenuPinnedList::RemoveFromList.
procedure UnpinFromTaskbar();
var
  ScriptPath: String;
  Script: String;
  Code: Integer;
begin
  ScriptPath := ExpandConstant('{tmp}\handcut-unpin.ps1');
  Script :=
    'param([string]$TargetExe, [string]$StartLnk)' + #13#10 +
    'try {' + #13#10 +
    '  Add-Type -TypeDefinition @"' + #13#10 +
    'using System;' + #13#10 +
    'using System.Runtime.InteropServices;' + #13#10 +
    'public static class HandcutUnpin {' + #13#10 +
    '  [ComImport, Guid("4CD19ADA-25A5-4A32-B3B7-347BEE5BE36B"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]' + #13#10 +
    '  interface IStartMenuPinnedList { [PreserveSig] int RemoveFromList(IShellItem pitem); }' + #13#10 +
    '  [ComImport, Guid("43826D1E-E718-42EE-BC55-A1E261C37BFE"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]' + #13#10 +
    '  interface IShellItem {}' + #13#10 +
    '  [DllImport("shell32.dll", CharSet = CharSet.Unicode)]' + #13#10 +
    '  static extern int SHCreateItemFromParsingName(string p, IntPtr b, ref Guid r, out IShellItem i);' + #13#10 +
    '  public static void Unpin(string path) {' + #13#10 +
    '    if (string.IsNullOrEmpty(path) || !System.IO.File.Exists(path)) return;' + #13#10 +
    '    Guid clsid = new Guid("A2A9545D-A0C2-42B4-9708-A0B2BADD77C8");' + #13#10 +
    '    Guid iid = new Guid("43826D1E-E718-42EE-BC55-A1E261C37BFE");' + #13#10 +
    '    IShellItem item;' + #13#10 +
    '    if (SHCreateItemFromParsingName(path, IntPtr.Zero, ref iid, out item) != 0 || item == null) return;' + #13#10 +
    '    object obj = Activator.CreateInstance(Type.GetTypeFromCLSID(clsid));' + #13#10 +
    '    ((IStartMenuPinnedList)obj).RemoveFromList(item);' + #13#10 +
    '    Marshal.ReleaseComObject(obj); Marshal.ReleaseComObject(item);' + #13#10 +
    '  }' + #13#10 +
    '}' + #13#10 +
    '"@' + #13#10 +
    '  $tb = Join-Path $env:APPDATA "Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"' + #13#10 +
    '  $ws = New-Object -ComObject WScript.Shell' + #13#10 +
    '  Get-ChildItem -LiteralPath $tb -Filter "*.lnk" -ErrorAction SilentlyContinue | ForEach-Object {' + #13#10 +
    '    if ($ws.CreateShortcut($_.FullName).TargetPath -ieq $TargetExe) { [HandcutUnpin]::Unpin($_.FullName) }' + #13#10 +
    '  }' + #13#10 +
    '  [HandcutUnpin]::Unpin($StartLnk)' + #13#10 +
    '  [HandcutUnpin]::Unpin($TargetExe)' + #13#10 +
    '} catch {}' + #13#10;
  if SaveStringToFile(ScriptPath, Script, False) then
  begin
    Exec(
      ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
      '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "' + ScriptPath + '" "' +
      ExpandConstant('{app}\tenon.exe') + '" "' + ExpandConstant('{userprograms}\Tenon.lnk') + '"',
      '', SW_HIDE, ewWaitUntilTerminated, Code
    );
    DeleteFile(ScriptPath);
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    StopTenon();
    UnpinFromTaskbar();
  end;
end;
