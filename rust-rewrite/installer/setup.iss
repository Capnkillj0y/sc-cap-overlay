#ifndef AppVersion
  #error AppVersion must be supplied by the Rust production-candidate workflow
#endif
#ifndef AppFileVersion
  #error AppFileVersion must be supplied by the Rust production-candidate workflow
#endif
#define AppName "RWR-X"
#define LegacyFolder "SC Capacitor Overlay"
#define AppExe "SC_Capacitor_Overlay.exe"

[Setup]
AppId={{A737BD14-5A13-44C5-BBFA-6A37FA93C870}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=RWR-X
AppPublisherURL=https://github.com/Capnkillj0y/sc-cap-overlay
DefaultDirName={localappdata}\Programs\{#LegacyFolder}
UsePreviousAppDir=yes
DisableDirPage=no
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\target\production
OutputBaseFilename=RWR-X-Setup
SetupIconFile=..\..\sc_capacitor.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
VersionInfoVersion={#AppFileVersion}
VersionInfoTextVersion={#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
AppMutex=Local\SCCapacitor.GlassCockpit.Desktop.SingleInstance,Local\RWR-X-3-Update
SetupMutex=Local\RWR-X-3-Setup
CloseApplications=no
RestartApplications=no
SetupLogging=yes

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts:"

[Files]
Source: "..\..\sc_capacitor.ico"; DestDir: "{app}"; DestName: "Orbit-Glass.ico"; Flags: ignoreversion
Source: "..\target\production\{#AppExe}"; DestDir: "{app}"; Flags: replacesameversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"; IconFilename: "{app}\Orbit-Glass.ico"; AppUserModelID: "SCCapacitor.GlassCockpit.Desktop"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"; IconFilename: "{app}\Orbit-Glass.ico"; AppUserModelID: "SCCapacitor.GlassCockpit.Desktop"; Tasks: desktopicon
Name: "{autoprograms}\RWR-X Settings Folder"; Filename: "{localappdata}\{#LegacyFolder}"; IconFilename: "{app}\Orbit-Glass.ico"

[Dirs]
Name: "{localappdata}\{#LegacyFolder}"; Flags: uninsneveruninstall

[Run]
Filename: "{app}\{#AppExe}"; Description: "Launch RWR-X"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\{#AppExe}.previous"

[Code]
const
  RuntimeKey = 'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

function InitializeSetup: Boolean;
var
  V: String;
begin
  // Pass built-in registry roots directly for Inno Setup 6 compatibility.
  // Evergreen Runtime: per-machine 32-bit registry view, or per-user installation.
  Result := RegQueryStringValue(HKLM32, RuntimeKey, 'pv', V) and
    (Trim(V) <> '') and (V <> '0.0.0.0');
  if not Result then
  begin
    V := '';
    Result := RegQueryStringValue(HKCU, RuntimeKey, 'pv', V) and
      (Trim(V) <> '') and (V <> '0.0.0.0');
  end;
  if not Result then
    SuppressibleMsgBox('Microsoft Edge WebView2 Runtime is required. Install the Evergreen Runtime from https://developer.microsoft.com/microsoft-edge/webview2/ and then run this setup again.', mbError, MB_OK, IDOK);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  InstalledVersion, PackageVersion: Int64;
  Target, OldDir, OldVersion: String;
begin
  Result := '';
  Target := ExpandConstant('{app}\{#AppExe}');
  if FileExists(Target) then
  begin
    if not GetPackedVersion(Target, InstalledVersion) then
    begin
      // The old Python executable did not always contain PE version metadata.
      // Only trust the prior installed-app record when its location matches.
      if not (RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{A737BD14-5A13-44C5-BBFA-6A37FA93C870}_is1', 'InstallLocation', OldDir) and
        (CompareText(RemoveBackslashUnlessRoot(OldDir), RemoveBackslashUnlessRoot(ExpandConstant('{app}'))) = 0) and
        RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{A737BD14-5A13-44C5-BBFA-6A37FA93C870}_is1', 'DisplayVersion', OldVersion) and
        StrToVersion(OldVersion, InstalledVersion)) then
      begin
        Result := 'Existing executable version could not be verified. Back up the existing executable before installing.';
        Exit;
      end;
    end;
    if not StrToVersion('{#AppFileVersion}', PackageVersion) then
    begin
      Result := 'Could not read setup version.';
      Exit;
    end;
    if ComparePackedVersion(InstalledVersion, PackageVersion) > 0 then
    begin
      Result := 'A newer RWR-X is already installed. Use its Updates button or download a newer setup.';
      Exit;
    end;
    if ComparePackedVersion(InstalledVersion, PackageVersion) < 0 then
      if not FileCopy(Target, Target + '.previous', False) then
        Result := 'Unable to preserve the previous executable. Setup has not replaced it.';
  end;
end;
