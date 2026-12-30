; The installer of the program in Rust, which package.py calls with
;   Version  such as 0.1.0
;   Folder   what is to be installed
;   Root     the repository
; It is another program than Sigil, and touches nothing of it.

#define Name "ChessBook Studio"
#define Program "chessbook-studio.exe"
#define Site "https://github.com/DarcioAlberico/ChessBook-Studio"

[Setup]
AppId={{D8BFC317-DA24-46F9-8B6C-FE9820A89A40}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
AppPublisher={#Name}
AppPublisherURL={#Site}
AppSupportURL={#Site}/issues
VersionInfoVersion={#Version}
DefaultDirName={autopf}\{#Name}
DefaultGroupName={#Name}
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\{#Program}
LicenseFile={#Root}\COPYING.txt
SetupIconFile={#Root}\src\Resource_Files\icon\app_icons_alt\app.ico
WizardStyle=modern
OutputBaseFilename=ChessBookStudio-{#Version}-Windows-x64-Setup
Compression=lzma2/max
SolidCompression=yes
; Only for the user who installs it, unless another choice is made.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=commandline dialog
; What Qt and Python ask for.
MinVersion=10.0.17763
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesAssociations=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ar"; MessagesFile: "compiler:Languages\Arabic.isl"
Name: "ca"; MessagesFile: "compiler:Languages\Catalan.isl"
Name: "cs"; MessagesFile: "compiler:Languages\Czech.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "fi"; MessagesFile: "compiler:Languages\Finnish.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "ko"; MessagesFile: "compiler:Languages\Korean.isl"
Name: "nl"; MessagesFile: "compiler:Languages\Dutch.isl"
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"
Name: "pt_BR"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "uk"; MessagesFile: "compiler:Languages\Ukrainian.isl"

[CustomMessages]
NoWebView=This computer does not have Microsoft Edge WebView2, which shows the pages of the book. Everything else works without it. It is free, on Microsoft's site.
pt_BR.NoWebView=Este computador não tem o Microsoft Edge WebView2, que mostra as páginas do livro. Todo o resto funciona sem ele. Ele é gratuito e está no site da Microsoft.

[Tasks]
Name: "desktop"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked
; Who edits books of chess has other programs for these files too.
Name: "epub"; Description: "{cm:AssocFileExtension,{#Name},.epub}"; Flags: unchecked
Name: "pgn"; Description: "{cm:AssocFileExtension,{#Name},.pgn}"; Flags: unchecked

[InstallDelete]
; What an older version had, and the new one may not have.
Type: filesandordirs; Name: "{app}\DLLs"; Check: IsUpdate
Type: filesandordirs; Name: "{app}\Lib"; Check: IsUpdate
Type: filesandordirs; Name: "{app}\plugin_launchers"; Check: IsUpdate
Type: filesandordirs; Name: "{app}\plugins"; Check: IsUpdate
Type: filesandordirs; Name: "{app}\python3lib"; Check: IsUpdate
Type: files; Name: "{app}\python3*.dll"; Check: IsUpdate

[Files]
Source: "{#Folder}\*"; DestDir: "{app}"; Flags: createallsubdirs recursesubdirs ignoreversion

[Icons]
Name: "{group}\{#Name}"; Filename: "{app}\{#Program}"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\{#Program}"; Tasks: desktop

[Registry]
; What opens a book, and what opens games.
Root: HKA; Subkey: "Software\Classes\ChessBookStudio.epub"; ValueType: string; ValueData: "EPUB"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\ChessBookStudio.epub\DefaultIcon"; ValueType: string; ValueData: "{app}\{#Program},0"
Root: HKA; Subkey: "Software\Classes\ChessBookStudio.epub\shell\open\command"; ValueType: string; ValueData: """{app}\{#Program}"" ""%1"""
Root: HKA; Subkey: "Software\Classes\ChessBookStudio.pgn"; ValueType: string; ValueData: "PGN"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\ChessBookStudio.pgn\DefaultIcon"; ValueType: string; ValueData: "{app}\{#Program},0"
Root: HKA; Subkey: "Software\Classes\ChessBookStudio.pgn\shell\open\command"; ValueType: string; ValueData: """{app}\{#Program}"" ""%1"""
; What is empty in the end goes too, after what is in it.
Root: HKA; Subkey: "Software\Classes\.epub"; Flags: uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.pgn"; Flags: uninsdeletekeyifempty
; It is offered in "Open with". That takes the files from no other program.
Root: HKA; Subkey: "Software\Classes\.epub\OpenWithProgids"; ValueType: string; ValueName: "ChessBookStudio.epub"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.pgn\OpenWithProgids"; ValueType: string; ValueName: "ChessBookStudio.pgn"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
; Only when asked for.
Root: HKA; Subkey: "Software\Classes\.epub"; ValueType: string; ValueData: "ChessBookStudio.epub"; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: epub
Root: HKA; Subkey: "Software\Classes\.pgn"; ValueType: string; ValueData: "ChessBookStudio.pgn"; Flags: uninsdeletevalue uninsdeletekeyifempty; Tasks: pgn

[Run]
Filename: "{app}\{#Program}"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent

[Code]
const
  WebView = 'Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

var
  WasThere: Boolean;

{ Whether the folder already has this program. Asked before a file is copied:
  another folder may have a "Lib" that is not ours to delete. }
function IsUpdate: Boolean;
begin
  Result := WasThere;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  WasThere := FileExists(ExpandConstant('{app}\{#Program}'));
  Result := '';
end;

function HasWebView: Boolean;
var
  Found: String;
begin
  Result := (RegQueryStringValue(HKLM32, WebView, 'pv', Found) or
             RegQueryStringValue(HKCU, WebView, 'pv', Found)) and
            (Found <> '') and (Found <> '0.0.0.0');
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and not HasWebView then
    SuppressibleMsgBox(CustomMessage('NoWebView'), mbInformation, MB_OK, IDOK);
end;
