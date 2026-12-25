; Cove installer (Inno Setup 6). Build it with build-installer.ps1 in this folder, which stages only the
; files the launcher needs into installer\stage (never settings.json, cache.json, roms.json, playtime.json, logs,
; backups or dumps: those are your own and settings.json holds your GitHub token) and then compiles this script.
;
; Installs per user into %LOCALAPPDATA%\Programs\Cove, so no admin rights are needed and the launcher can
; keep writing its settings, logs and backups next to itself as it does now. Works on a clean Windows 10/11 PC:
; Cove.exe needs nothing else, and PowerShell 5.1 (for the install workers) is part of Windows. Most games need the
; Microsoft Visual C++ runtime, so setup offers to download and install it when it's missing (that one step asks for admin).

#ifndef MyAppVersion
  #define MyAppVersion "1.0.0"
#endif
#define MyAppName "Cove"
#define MyAppExe "Cove.exe"
#define Stage "stage"

[Setup]
AppId={{6E0B3C52-8F4A-4C7B-9C1D-2A7E5B3F9D41}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher=Cove
DefaultDirName={localappdata}\Programs\{#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=Output
OutputBaseFilename=Cove-Setup-{#MyAppVersion}
SetupIconFile=..\rust\launcher.ico
UninstallDisplayIcon={app}\{#MyAppExe}
UninstallDisplayName={#MyAppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Shortcuts:"
Name: "vcredist"; Description: "Download and install the Microsoft Visual C++ runtime (most games need it)"; GroupDescription: "Needed by games:"; Check: VCRedistMissing

[InstallDelete]
; the shortcuts from when it was called Recomp Launcher
Type: files; Name: "{userprograms}\Recomp Launcher.lnk"
Type: files; Name: "{userdesktop}\Recomp Launcher.lnk"
; the PowerShell launcher of versions before 2.0, replaced by the compiled Recomp Launcher.exe
Type: files; Name: "{app}\Recomp-Launcher.ps1"
; what the C# version (up to 2.6) brought for its browser
Type: files; Name: "{app}\Microsoft.Web.WebView2.Core.dll"
Type: files; Name: "{app}\Microsoft.Web.WebView2.Wpf.dll"
Type: files; Name: "{app}\WebView2Loader.dll"

[Files]
Source: "{#Stage}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
; an update over Recomp Launcher: Cove.exe also stands in as the old program, so what still opens that (the old
; version's update step, old pins) starts Cove; Cove.exe deletes the stand-in once it runs (selfupdate.rs)
Source: "{#Stage}\{#MyAppExe}"; DestDir: "{app}"; DestName: "Recomp Launcher.exe"; Flags: ignoreversion onlyifdestfileexists

[Icons]
; AppUserModelID matches the one Cove.exe sets, so the taskbar groups the window under this shortcut's icon
Name: "{userprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExe}"; WorkingDir: "{app}"; AppUserModelID: "RecompLauncher.App"
Name: "{userdesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExe}"; WorkingDir: "{app}"; AppUserModelID: "RecompLauncher.App"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExe}"; Description: "Start {#MyAppName}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Things the launcher makes and can make again. settings.json, playtime.json, roms.json, backups\ (game saves) and
; dumps\ are kept, so reinstalling picks up where you left off; delete the folder by hand to remove them too.
Type: filesandordirs; Name: "{app}\logs"
Type: filesandordirs; Name: "{app}\cache"
Type: files; Name: "{app}\cache.json"
Type: filesandordirs; Name: "{app}\totk-updater\work"
Type: filesandordirs; Name: "{app}\totk-updater\logs"

[Code]
var
  DownloadPage: TDownloadWizardPage;

function VCRedistMissing: Boolean;
var
  Installed: Cardinal;
begin
  Result := not (RegQueryDWordValue(HKLM64, 'SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64', 'Installed', Installed)
                 and (Installed = 1));
end;

procedure InitializeWizard;
begin
  DownloadPage := CreateDownloadPage(SetupMessage(msgWizardPreparing), SetupMessage(msgPreparingDesc), nil);
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  ResultCode: Integer;
begin
  Result := True;
  if (CurPageID = wpReady) and WizardIsTaskSelected('vcredist') then begin
    DownloadPage.Clear;
    DownloadPage.Add('https://aka.ms/vs/17/release/vc_redist.x64.exe', 'vc_redist.x64.exe', '');
    DownloadPage.Show;
    try
      try
        DownloadPage.Download;
        // "runas" shows the Windows admin prompt; the runtime installs for the whole PC
        if not ShellExec('runas', ExpandConstant('{tmp}\vc_redist.x64.exe'), '/install /quiet /norestart', '',
                         SW_SHOW, ewWaitUntilTerminated, ResultCode) then
          MsgBox('The Visual C++ runtime was not installed. You can get it later from' + #13#10 +
                 'https://aka.ms/vs/17/release/vc_redist.x64.exe', mbInformation, MB_OK);
      except
        MsgBox('Could not download the Visual C++ runtime: ' + GetExceptionMessage + #13#10 +
               'Setup carries on; you can install it later from https://aka.ms/vs/17/release/vc_redist.x64.exe',
               mbInformation, MB_OK);
      end;
    finally
      DownloadPage.Hide;
    end;
  end;
end;
