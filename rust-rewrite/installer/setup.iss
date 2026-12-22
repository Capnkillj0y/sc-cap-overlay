#ifndef AppVersion
  #error AppVersion must be supplied by the Rust preview workflow
#endif
#ifndef AppFileVersion
  #error AppFileVersion must be supplied by the Rust preview workflow
#endif
#define AppName "RWR-X 3 Preview"
#define AppExe "RWR-X-3-Preview.exe"

[Setup]
AppId={{D6DDB272-B08C-4CEF-8E88-86579EAF5399}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=RWR-X
AppPublisherURL=https://github.com/Capnkillj0y/sc-cap-overlay
DefaultDirName={localappdata}\Programs\{#AppName}
UsePreviousAppDir=no
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\target\preview
OutputBaseFilename=RWR-X-3-Preview-Setup
SetupIconFile=..\..\sc_capacitor.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
VersionInfoVersion={#AppFileVersion}
VersionInfoTextVersion={#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
AppMutex=Local\RWR-X-3-Preview,Local\RWR-X-3-Update
SetupMutex=Local\RWR-X-3-Setup
CloseApplications=no
RestartApplications=no
SetupLogging=yes

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts:"; Flags: unchecked

[Files]
Source: "..\target\preview\{#AppExe}"; DestDir: "{app}"; Flags: replacesameversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"; IconFilename: "{app}\{#AppExe}"; AppUserModelID: "RWRX.RustPreview.Desktop"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"; IconFilename: "{app}\{#AppExe}"; AppUserModelID: "RWRX.RustPreview.Desktop"; Tasks: desktopicon

[Dirs]
Name: "{localappdata}\{#AppName}"; Flags: uninsneveruninstall

[Run]
Filename: "{app}\{#AppExe}"; Description: "Launch RWR-X 3 Preview"; Flags: nowait postinstall skipifsilent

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
  Target: String;
begin
  Result := '';
  // Fixed, user-writable location: a preview installer must never use the Python install directory.
  if CompareText(ExpandFileName(ExpandConstant('{app}')), ExpandFileName(ExpandConstant('{localappdata}\Programs\{#AppName}'))) <> 0 then
  begin
    Result := 'The Rust preview must be installed in its own per-user folder.';
    Exit;
  end;
  if FileExists(ExpandConstant('{app}\SC_Capacitor_Overlay.exe')) then
  begin
    Result := 'This folder contains the legacy Python application. Setup will not modify it.';
    Exit;
  end;
  Target := ExpandConstant('{app}\{#AppExe}');
  if FileExists(Target) then
  begin
    if not GetPackedVersion(Target, InstalledVersion) then
    begin
      Result := 'The existing preview executable version cannot be verified. Back up or remove that executable before reinstalling.';
      Exit;
    end;
    if not StrToVersion('{#AppFileVersion}', PackageVersion) then
    begin
      Result := 'Could not read setup version.';
      Exit;
    end;
    if ComparePackedVersion(InstalledVersion, PackageVersion) > 0 then
      Result := 'A newer RWR-X 3 Preview is already installed. Use its Updates button or download a newer setup.';
  end;
end;
