; Compile: ISCC /DAppVersion=1.0.0 /DBinaryDir=... packaging/windows.iss
#ifndef AppVersion
  #define AppVersion "1.0.0"
#endif
#ifndef BinaryDir
  #define BinaryDir "..\target\release"
#endif
[Setup]
AppId={{8B908BC1-B618-42A7-9DF4-5E269C59C90D}
AppName=LiteView
AppVersion={#AppVersion}
AppPublisher=Lianzy-Baimiao
AppPublisherURL=https://github.com/Lianzy-Baimiao/LiteView
DefaultDirName={localappdata}\Programs\LiteView
DefaultGroupName=LiteView
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=LiteView-v{#AppVersion}-windows-x64-setup
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\LiteView.exe
; Older installers always recorded English, even on Chinese Windows.
UsePreviousLanguage=no
LanguageDetectionMethod=uilanguage
ShowLanguageDialog=no
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
; No ChangesAssociations: LiteView.exe --register / --unregister notify Explorer themselves, and only when the
; registration actually changed. An upgrade over the same build then leaves Explorer and its icon cache alone.

[Languages]
; The first language is the fallback. Ship both Chinese translations with the script.
Name: "english"; MessagesFile: "compiler:Default.isl"; LicenseFile: "..\LICENSE"
Name: "zhCN"; MessagesFile: "languages\ChineseSimplified.isl"; LicenseFile: "languages\MIT.zh-CN.txt"
Name: "zhTW"; MessagesFile: "languages\ChineseTraditional.isl"; LicenseFile: "languages\MIT.zh-TW.txt"

[CustomMessages]
english.RegisterImages=Register supported image types (does not change defaults)
zhCN.RegisterImages=将 LiteView 添加到图片的“打开方式”菜单（保留默认应用）
zhTW.RegisterImages=將 LiteView 加入圖片的「開啟檔案」選單（保留預設應用程式）

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked
Name: "associate"; Description: "{cm:RegisterImages}"

[Files]
Source: "{#BinaryDir}\LiteView.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSES.html"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\licenses\LIBWEBP-COPYING.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\licenses\LIBWEBP-PATENTS.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\docs\INSTALL.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\LiteView"; Filename: "{app}\LiteView.exe"
Name: "{autodesktop}\LiteView"; Filename: "{app}\LiteView.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\LiteView.exe"; Parameters: "--register"; Tasks: associate; Flags: runhidden waituntilterminated
Filename: "{app}\LiteView.exe"; Description: "{cm:LaunchProgram,LiteView}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\LiteView.exe"; Parameters: "--unregister"; Flags: runhidden waituntilterminated; RunOnceId: "UnregisterLiteView"; Check: OwnsRegistration

; User pictures and configuration are intentionally never removed by the uninstaller.

[Code]
// A portable copy can take over the registration after installation. Never
// unregister that copy (or any pre-existing copy when association was skipped).
function OwnsRegistration: Boolean;
var
  Command: String;
begin
  Result := False;
  if RegQueryStringValue(HKCU,
      'Software\Classes\Applications\LiteView.exe\shell\open\command', '', Command) then
    Result := CompareText(Command, '"' + ExpandConstant('{app}\LiteView.exe') + '" "%1"') = 0;
end;
