; Icebreak's Windows installer. scripts/package-windows.py compiles it with
; Inno Setup 7 on Windows or under Wine, from the same files as the portable ZIP.
;
; It installs for the person running it, without administrator rights, and can
; start Icebreak in the tray when they sign in. That is the Run key value
; Settings > Advanced > "Start when you sign in" writes (src/autostart.rs), so
; the installer and the setting turn the same thing on and off.

#ifndef AppVersion
  #error Compile through scripts/package-windows.py, which defines AppVersion, VersionNumber and SourceDir
#endif
; The full preview defines Edition and FileSuffix; the Discord release neither.
; Both share the AppId, so installing one replaces the other.
#ifdef Edition
  #define DisplayName "Icebreak (" + Edition + ")"
#else
  #define DisplayName "Icebreak"
  #define FileSuffix ""
#endif

[Setup]
; Windows knows an installed Icebreak by this; never change it.
AppId={{19FF8D53-8D7E-4E66-91BB-E2F5BE307E9A}
AppName=Icebreak
AppVersion={#AppVersion}
AppVerName={#DisplayName} {#AppVersion}
AppPublisher=Icebreak
AppPublisherURL=https://yapfast.com
AppSupportURL=https://github.com/desicebreak/icebreak/issues
AppUpdatesURL=https://github.com/desicebreak/icebreak/releases
VersionInfoVersion={#VersionNumber}
; Per user: %LOCALAPPDATA%\Programs\Icebreak, with no UAC prompt.
PrivilegesRequired=lowest
DefaultDirName={autopf}\Icebreak
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputBaseFilename=Icebreak-{#AppVersion}{#FileSuffix}-windows-x64-setup
SetupIconFile=..\..\assets\icons\app\icebreak.ico
UninstallDisplayIcon={app}\icebreak.exe
UninstallDisplayName={#DisplayName}
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; Icebreak keeps running in the tray with its window closed, so an update or
; uninstall closes it rather than asking.
CloseApplications=force
RestartApplications=no
#ifdef LicenseFile
LicenseFile={#LicenseFile}
#endif

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
english.StartOnSignIn=Start Icebreak automatically when Windows starts
english.StartOnSignInGroup=Startup:

[Tasks]
Name: "startonsignin"; Description: "{cm:StartOnSignIn}"; GroupDescription: "{cm:StartOnSignInGroup}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; README.txt explains the ZIP; the installer needs no instructions.
Source: "{#SourceDir}\*"; Excludes: "README.txt"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[InstallDelete]
; An install from before the rename, upgraded in place (the AppId is the same,
; so this is that install): its program and shortcuts go, Icebreak's take
; their place. See docs/legacy.md.
; keep-yapfast-start
Type: files; Name: "{app}\yapfast.exe"
Type: files; Name: "{app}\yapfast-plugins.exe"
Type: files; Name: "{autoprograms}\Yapfast.lnk"
Type: files; Name: "{autodesktop}\Yapfast.lnk"
; keep-yapfast-end

[Icons]
Name: "{autoprograms}\Icebreak"; Filename: "{app}\icebreak.exe"
Name: "{autodesktop}\Icebreak"; Filename: "{app}\icebreak.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Icebreak"; ValueData: """{app}\icebreak.exe"" --background"; Tasks: startonsignin
; Chosen here, it starts even if Task Manager had turned it off before.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"; ValueType: none; ValueName: "Icebreak"; Flags: deletevalue dontcreatekey; Tasks: startonsignin
; An install from before the rename started at sign-in under its own name, and
; had notifications and links registered under it. Those go or move here.
; keep-yapfast-start
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Yapfast"; Flags: deletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"; ValueType: none; ValueName: "Yapfast"; Flags: deletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\io.github.yapfast.Yapfast"; Flags: deletekey dontcreatekey
; Links of the old scheme still open Icebreak.
Root: HKCU; Subkey: "Software\Classes\yapfast"; ValueType: string; ValueName: ""; ValueData: "URL:Yapfast Protocol"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\yapfast"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\yapfast\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\icebreak.exe"",0"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\yapfast\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\icebreak.exe"" --open-link ""%1"""; Flags: uninsdeletekey
; keep-yapfast-end
; Icebreak's own links open here; claiming Discord's stays the person's choice.
Root: HKCU; Subkey: "Software\Classes\icebreak"; ValueType: string; ValueName: ""; ValueData: "URL:Icebreak Protocol"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\icebreak"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\icebreak\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\icebreak.exe"",0"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\icebreak\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\icebreak.exe"" --open-link ""%1"""; Flags: uninsdeletekey
; Settings keeps the app discord:// links opened before claiming them here;
; uninstalling gives them back (below) and drops what was kept.
Root: HKCU; Subkey: "Software\Icebreak"; Flags: uninsdeletekeyifempty dontcreatekey
Root: HKCU; Subkey: "Software\Icebreak\DiscordProtocol"; Flags: uninsdeletekey dontcreatekey
; Each start registers Icebreak's name and icon for its notifications
; (src/notify.rs); uninstalling forgets them.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\io.github.desicebreak.Icebreak"; Flags: uninsdeletekey dontcreatekey
; Uninstalling stops starting at sign-in, however it was turned on.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Icebreak"; Flags: uninsdeletevalue dontcreatekey
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"; ValueType: none; ValueName: "Icebreak"; Flags: uninsdeletevalue dontcreatekey

[Run]
Filename: "{app}\icebreak.exe"; Description: "{cm:LaunchProgram,Icebreak}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; Before the files go: discord:// links open in the app that had them again,
; if Settings claimed them for this Icebreak.
Filename: "{app}\icebreak.exe"; Parameters: "--release-discord-links"; Flags: runhidden waituntilterminated; RunOnceId: "ReleaseDiscordLinks"
