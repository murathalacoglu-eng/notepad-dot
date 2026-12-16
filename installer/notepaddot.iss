; Notepad. installer: per user (no admin rights), built by package.ps1
; with Inno Setup 6.  The tasks register the file types and the preview
; pane's handler through NotepadDot.exe's own command-line options, and the
; uninstaller removes both.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceDir
  #define SourceDir "..\target\release"
#endif

[Setup]
AppId={{8DA3FCF4-29F6-4B69-930E-1D9886026B99}
AppName=Notepad.
AppVersion={#AppVersion}
AppVerName=Notepad. {#AppVersion}
AppPublisher=murathalacoglu-eng
AppPublisherURL=https://github.com/murathalacoglu-eng/notepad-dot
AppSupportURL=https://github.com/murathalacoglu-eng/notepad-dot/issues
DefaultDirName={autopf}\NotepadDot
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=NotepadDot-{#AppVersion}-setup
SetupIconFile=..\crates\rustdown-gui\windows\notepaddot.ico
UninstallDisplayIcon={app}\NotepadDot.exe
UninstallDisplayName=Notepad.
LicenseFile=..\LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Explorer's preview host keeps the preview DLL open: close it (or replace
; the DLL on the next restart) when updating.
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"

[CustomMessages]
english.Integration=Windows integration
turkish.Integration=Windows ile tümleştirme
english.Associate=Register text files (.txt, .log, .md, .ini, .env and more) and open Windows Settings to confirm defaults
turkish.Associate=Metin türlerini (.txt, .log, .md, .ini, .env vb.) kaydet ve varsayılanları seçmek için Windows Ayarları’nı aç
english.ConfirmDefaults=Choose Notepad. for your file types in Windows Default apps
turkish.ConfirmDefaults=Windows Varsayılan uygulamalar ekranında dosya türleri için Notepad. seç
english.Preview=Show formatted Markdown in the File Explorer preview pane
turkish.Preview=Dosya Gezgini önizleme bölmesinde biçimlendirilmiş Markdown göster

[Tasks]
Name: "fileassoc"; Description: "{cm:Associate}"; GroupDescription: "{cm:Integration}"
Name: "preview"; Description: "{cm:Preview}"; GroupDescription: "{cm:Integration}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\NotepadDot.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\notepaddot_preview.dll"; DestDir: "{app}"; Flags: ignoreversion restartreplace uninsrestartdelete
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"
Source: "..\THIRD-PARTY-NOTICES.md"; DestDir: "{app}"

[InstallDelete]
; Shortcuts created by earlier versions of this installer.
Type: files; Name: "{autoprograms}\Notepad. Markdown.lnk"
Type: files; Name: "{autodesktop}\Notepad. Markdown.lnk"

[Icons]
; Setup appends .lnk, so the dot in the display name is preserved.
Name: "{autoprograms}\Notepad."; Filename: "{app}\NotepadDot.exe"
Name: "{autodesktop}\Notepad."; Filename: "{app}\NotepadDot.exe"; Tasks: desktopicon

[Run]
; In this order: unregistering the file types also removes the preview handler.
Filename: "{app}\NotepadDot.exe"; Parameters: "--unregister-file-types"; Tasks: not fileassoc; Flags: runhidden waituntilterminated
Filename: "{app}\NotepadDot.exe"; Parameters: "--register-file-types"; Tasks: fileassoc; Flags: runhidden waituntilterminated
Filename: "{app}\NotepadDot.exe"; Parameters: "--unregister-preview"; Tasks: not preview; Flags: runhidden waituntilterminated
Filename: "{app}\NotepadDot.exe"; Parameters: "--register-preview"; Tasks: preview; Flags: runhidden waituntilterminated
Filename: "{app}\NotepadDot.exe"; Description: "{cm:LaunchProgram,Notepad.}"; Flags: nowait postinstall skipifsilent
Filename: "ms-settings:defaultapps?registeredAppUser=notepaddot"; Tasks: fileassoc; Description: "{cm:ConfirmDefaults}"; Flags: shellexec nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\NotepadDot.exe"; Parameters: "--unregister-file-types"; Flags: runhidden waituntilterminated; RunOnceId: "Unregister"
