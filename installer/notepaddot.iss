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
english.Cmd=Enhance Windows CMD (Win+R → cmd)
turkish.Cmd=Windows CMD özelliklerini geliştir (Win+R → cmd)
english.CmdWarning=CMD integration could not be changed. Check for an existing CMD extension or folder permissions. You can try again in Notepad. Settings.
turkish.CmdWarning=CMD ayarı değiştirilemedi. Mevcut CMD eklentilerini ve klasör izinlerini kontrol edin. Notepad. Ayarlar menüsünden tekrar deneyebilirsiniz.
turkish.Integration=Windows ile tümleştirme
english.Associate=Offer Notepad. for text and code (.txt, .md, .php, .js, .py and more)
turkish.Associate=Metin ve kod dosyaları (.txt, .md, .php, .js, .py vb.) için Notepad. öner
english.ConfirmDefaults=Choose which files open in Notepad. by default in Windows Settings
turkish.ConfirmDefaults=Notepad. ile açılacak dosya türlerini Windows Ayarları’nda seç
english.Preview=Show formatted Markdown in the File Explorer preview pane
turkish.Preview=Dosya Gezgini önizleme bölmesinde biçimlendirilmiş Markdown göster

[Tasks]
Name: "cmdinteractive"; Description: "{cm:Cmd}"; GroupDescription: "{cm:Integration}"; Flags: unchecked
Name: "fileassoc"; Description: "{cm:Associate}"; GroupDescription: "{cm:Integration}"
Name: "preview"; Description: "{cm:Preview}"; GroupDescription: "{cm:Integration}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\NotepadDot.exe"; DestDir: "{app}"; Flags: ignoreversion
; GNU builds use the dynamic loader. MSVC can link it statically.
Source: "{#SourceDir}\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "{#SourceDir}\notepaddot_preview.dll"; DestDir: "{app}"; Flags: ignoreversion restartreplace uninsrestartdelete
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"
Source: "..\THIRD-PARTY-NOTICES.md"; DestDir: "{app}"

[InstallDelete]
; Shortcuts created by earlier versions of this installer.
Type: files; Name: "{autoprograms}\Notepad. Markdown.lnk"
Type: files; Name: "{autodesktop}\Notepad. Markdown.lnk"

[Icons]
Name: "{autoprograms}\Notepad. CMD"; Filename: "{app}\NotepadDot.exe"; Parameters: "--cmd"; WorkingDir: "{%USERPROFILE}"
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
Filename: "{app}\NotepadDot.exe"; Parameters: "--disable-windows-cmd"; Flags: runhidden waituntilterminated; RunOnceId: "DisableWindowsCmd"
Filename: "{app}\NotepadDot.exe"; Parameters: "--remove-cmd-profile"; Flags: runhidden waituntilterminated; RunOnceId: "RemoveCmdProfile"
Filename: "{app}\NotepadDot.exe"; Parameters: "--unregister-file-types"; Flags: runhidden waituntilterminated; RunOnceId: "Unregister"

[Code]
procedure CurStepChanged(CurStep: TSetupStep);
var
  Param: String;
  Code: Integer;
begin
  if CurStep <> ssPostInstall then Exit;
  if WizardIsTaskSelected('cmdinteractive') then
    Param := '--enable-windows-cmd'
  else
    Param := '--disable-windows-cmd';
  if not Exec(ExpandConstant('{app}\NotepadDot.exe'), Param, '', SW_HIDE, ewWaitUntilTerminated, Code)
     or (Code <> 0) then
    SuppressibleMsgBox(CustomMessage('CmdWarning'), mbInformation, MB_OK, IDOK);
end;
