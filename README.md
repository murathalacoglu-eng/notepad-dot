<img src="assets/icon.png" width="64" align="right" alt="Notepad.">

# Notepad. · Text and code editor for Windows

[Notepad Dot](https://murathalacoglu-eng.github.io/notepad-dot/en/) · [User guide](https://murathalacoglu-eng.github.io/notepad-dot/en/guide/) · [Türkçe site](https://murathalacoglu-eng.github.io/notepad-dot/) · [Kullanım kılavuzu](https://murathalacoglu-eng.github.io/notepad-dot/kilavuz/) · [Como Teknoloji](https://como.tr/notepad-dot)

**[Download for Windows · Windows için indir](https://github.com/murathalacoglu-eng/notepad-dot/releases/latest)**　 [Türkçe](#türkçe)　 [Keyboard shortcuts](#keyboard-shortcuts)　 [Report a bug](https://github.com/murathalacoglu-eng/notepad-dot/issues)

Edit PHP, JavaScript, Python, SQL and Markdown in one native Windows app. Manage MySQL, MariaDB, PostgreSQL and SQLite in the DB panel. Search a 1 GB log in sections, change a configuration file over SFTP, then open an SSH terminal for the same account. Use **F1** to look up a shortcut or read the quick guide in your language.

**Türkçe** · Kod yazın, DB panelinde veritabanlarınızı yönetin, büyük günlük dosyalarında arama yapın ve sunucunuzdaki dosyaları düzenleyin. Kurulum gerektirmeyen sürüm için aşağıdaki ZIP paketini seçin.

**Windows 10 / 11 x64** · **12 languages** · **Portable ZIP or installer** · **MIT**

| Download 2.3.2 | Choose this if you want to… |
| --- | --- |
| **[Windows installer · Kurulum EXE](https://github.com/murathalacoglu-eng/notepad-dot/releases/download/v2.3.2/NotepadDot-2.3.2-setup.exe)** | Add a Start menu entry, register file types or enable Markdown preview in File Explorer. |
| **[Portable edition · Taşınabilir ZIP](https://github.com/murathalacoglu-eng/notepad-dot/releases/download/v2.3.2/NotepadDot-2.3.2-portable.zip)** | Extract the ZIP and run `NotepadDot.exe`. Settings stay in the adjacent `data` folder. |

**Verify your download · İndirmeyi doğrulayın** — [GitHub Artifact Attestations](https://github.com/murathalacoglu-eng/notepad-dot/attestations) link the packages to the release workflow and source revision. Windows Authenticode signatures are not included. Run the matching [GitHub CLI](https://cli.github.com/) command in your download folder.

```powershell
gh attestation verify .\NotepadDot-2.3.2-setup.exe --repo murathalacoglu-eng/notepad-dot --source-ref refs/tags/v2.3.2 --signer-workflow murathalacoglu-eng/notepad-dot/.github/workflows/release.yml
gh attestation verify .\NotepadDot-2.3.2-portable.zip --repo murathalacoglu-eng/notepad-dot --source-ref refs/tags/v2.3.2 --signer-workflow murathalacoglu-eng/notepad-dot/.github/workflows/release.yml
```

İndirdiğiniz dosyaya uygun komutu PowerShell’de çalıştırın. GitHub kaydı dosyanın hangi kaynak koddan ve iş akışından üretildiğini doğrular. Windows yayıncı imzası (Authenticode) bulunmadığı için Windows yayıncı uyarısı gösterebilir. [Sürüm sayfasında](https://github.com/murathalacoglu-eng/notepad-dot/releases/tag/v2.3.2) SHA-256 dosyaları da bulunur.

**[What’s new in 2.3.2 · Yenilikler](docs/releases/2.3.2.md)** · [Code](#code-editor) · [Large files](#large-file-editor-for-windows) · [File transfers](#ftp-ftps-and-sftp-editor-for-windows) · [SSH](#ssh-terminal--ssh-terminali) · [Markdown](#markdown-logs-and-everyday-text) · [Build](#build-from-source)

## New in 2.3.2 · Yenilikler

| Workspace | English | Türkçe |
| --- | --- | --- |
| **Settings · Ayarlar** | Type to find a setting. The search field stays above the first command at different display scales. | Bir ayarı bulmak için adını yazın. Arama kutusu farklı ekran ölçeklerinde ilk komutun üzerinde ayrı bir satırda kalır. |
| **Git** | Press F2 to rename a project. Right-click to edit, duplicate or copy its GitHub URL and folder path. | F2 ile projeyi yeniden adlandırın. Düzenlemek, çoğaltmak veya depo adresini ve klasör yolunu kopyalamak için sağ tıklayın. |
| **[CMD](docs/gorev-merkezi-kilavuzu.md)** | Switch command lists from the dropdown. Right-click the tab to rename or remove a list. | Açılır menüden komut listesini seçin. Listeyi yeniden adlandırmak veya kaldırmak için sekmeye sağ tıklayın. |
| **[Screenshots · Ekran görüntüleri](docs/masaustu-araclari.md)** | Choose JPG quality or lossless PNG and see the saved file size. | JPG kalitesini ayarlayın veya kayıpsız PNG seçin. Dosya boyutunu kayıt bildiriminde görün. |

### More features · Diğer özellikler

| Workspace | English | Türkçe |
| --- | --- | --- |
| **Shift+F2** | Annotate a screen area and copy it at native resolution with Ctrl+C. | Ekranda bir alan seçin, işaretleyin ve Ctrl+C ile özgün boyutta kopyalayın. |
| **[Tasks · Görevler](docs/gorev-merkezi-kilavuzu.md)** | Schedule database backups, update Git projects and run Windows CMD commands. | Veritabanı yedeklerini zamanlayın, Git projelerini güncelleyin ve Windows CMD komutları çalıştırın. |
| **Alt+Space** | Open Quick Search, including when minimized. | Program küçükken de Hızlı ara penceresini açın. |
| **[Desktop tools · Masaüstü araçları](docs/masaustu-araclari.md)** | Alt+C picks a color, Alt+M measures, Alt+T reads text and Ctrl+Shift+V opens clipboard history. | Alt+C renk seçer, Alt+M ölçer, Alt+T metni okur ve Ctrl+Shift+V pano geçmişini açar. |
| **Notes · Notlar** | Save local Markdown notes and include them in encrypted application backups. | Yerel Markdown notlarını şifreli uygulama yedeğiyle taşıyın. |
| **[Backup · Yedekleme](docs/gorev-merkezi-kilavuzu.md)** | Transfer preferences, saved accounts, drafts, open text, job definitions and CMD history in one encrypted file. | Ayarları, kayıtlı hesapları, taslakları, açık metinleri, görevleri ve CMD geçmişini tek şifreli dosyayla taşıyın. |
| **Site passwords · Site parolaları** | Save a login with the browser key icon to include it in encrypted backups. WebView2-only logins stay local. | Anahtar simgesiyle kaydedilen site girişleri şifreli yedeğe eklenir. Yalnız WebView2’de tutulanlar yerel kalır. |

[Veritabanı kılavuzu](docs/veritabani-kullanim.md) · [Ağ envanteri](docs/ag-envanteri.md) · [User guide](https://murathalacoglu-eng.github.io/notepad-dot/en/guide/) · [2.3.2 release notes](docs/releases/2.3.2.md)

### 2.1.0

The **DB** panel introduced MySQL, MariaDB, PostgreSQL and SQLite. Open a local SQLite file or connect to a server, then run a statement with **Ctrl+Enter** or a script with **Ctrl+Shift+Enter**. [2.1.0 release notes](docs/releases/2.1.0.md)

### 2.0.0

- **Quick Access** opens from the status bar next to Transfers. Drop shortcuts, apps, files and folders into groups. Sort by name, target type or extension. Switch to List to compare full paths.
- **Organize in batches.** Choose Select, Ctrl-click individual entries or Shift-click a range. Drag the selection onto a group or choose **Group from selection**. Delete removes launcher entries only. Ctrl+Z and Ctrl+Y undo and redo up to 20 changes during the session.
- **Remote desktops and web consoles** support grouped accounts. Press F11 to expand a session or restore its previous size. The built-in browser requires Microsoft WebView2 Runtime.
- **The built-in browser** opens in a tab by default. Enable **Show separately on taskbar** for any site to give it a separate window. Move the page back to a tab without reloading it.
- **RDP and VNC** open in centered, resizable windows by default. Each separate window has a taskbar icon showing the last octet for IPv4 addresses. The title bar and Windows taskbar stay visible when maximized.
- **Markdown** now supports text and background colors and paragraph alignment. Selection formatting uses HTML in the document. Panel colors apply only to your view.
- **Return to your current tab.** Close the window to hide it in the Windows notification area. Click the tray or pinned taskbar icon to return. Right-click the tray icon and choose Exit to quit. Turn this behavior off in Settings if preferred.

**Türkçe** · Alt çubuktaki **Hızlı Erişim** alanına program, dosya ve klasörlerinizi bırakın. Tür filtresiyle örneğin yalnızca klasörleri gösterin. **Seç → Tümünü seç → Seçimden grup** ile kendi grubunuzu oluşturun. Toplu kaldırma asıl dosyaları korur. Dahili tarayıcı sekmede, RDP ve VNC ayrı pencerelerde açılır. Her bağlantı için **Görev çubuğunda ayrı göster** seçeneğini değiştirebilirsiniz. Ana pencereyi kapattığınızda saatin yanındaki simgeden veya görev çubuğundan geri dönebilirsiniz.

[Hızlı Erişim kılavuzu](docs/editor-kilavuzu.md) · [Uzak bağlantılar](docs/uzak-calisma.md) · [Tüm sürüm notları](docs/releases/2.0.0.md)

### 1.9.1

- **Upload once or link a folder.** Drag a local folder to FTP, FTPS or SFTP. Choose **Link local folder** to upload later saves automatically while Notepad. is open. **Upload once** remains the default.
- **Follow the same path on the server.** Click a linked folder or subfolder in **Folders** to open its remote counterpart. Right-click a file to send it manually.
- **Find in the upper right.** Press **Ctrl+F** and type to replace the selected query, including in large files.

**Türkçe** · Yerel bir klasörü sunucuya sürükleyin. **Bir kez yükle** veya **Yerel klasörle eşleştir** seçeneğini kullanın. Eşleştirmeyi açarsanız Notepad. çalışırken kayıtlarınız sunucudaki kopyaların üzerine yazılır. Varsayılan olarak yerel silme işlemleri sunucuya yansımaz. **Ctrl+F** sağ üstte arama metnini seçer. [Kullanım kılavuzu](docs/editor-kilavuzu.md)

The bundled formatter now uses rquickjs 0.15.0 to address [RUSTSEC-2026-0709](https://rustsec.org/advisories/RUSTSEC-2026-0709.html).

### 1.8.0

- **Offline PHP completion.** Type `file_` to see `file_get_contents`, `file_put_contents` and `file_exists`. Press **Tab** to accept a function and move between its required arguments. The built-in PHP 8.4 catalog includes 1,751 functions.
- **Format code with Alt+F6.** Select a block or format the whole document. Continue typing to discard a pending result. Use **Ctrl+Z** to undo a completed edit.
- **Faster typing.** The editor reuses unchanged line layouts and builds the project index on demand. Open a second view on the right or below to consult another file while editing.

**Türkçe** · PHP dosyasında `file_p` yazıp **Tab** ile `file_put_contents` işlevini ekleyin. **Alt+F6** ile seçimi veya belgenin tamamını biçimlendirin. Uzun kod dosyalarında yazma hızlandı. Proje taraması ilk arama isteğiyle başlar. [Kullanım kılavuzu](docs/editor-kilavuzu.md) · [Ölçümler ve sınırlar](docs/kod-editoru-performans.md)

### 1.7.0

- **Manage files in the sidebar.** Select several items with Ctrl or Shift. Copy, cut, paste or duplicate with Ctrl+D. Hover over a folder while dragging to expand it. Use ★ to bookmark the selected folder.
- **Resolve conflicts once.** Merge folders, keep both versions or apply a decision to the remaining conflicts. Compare a server directory with a local folder before copying.
- **Review transfers.** Open **Transfers** beside **Edit** to see sources and destinations. Click **Problems** to isolate errors and cancellations.
- **Faster navigation.** File name filters avoid allocating a lowercase copy of each ASCII name. Long UTF-8 documents use a faster cursor lookup.

**Türkçe** · Birden fazla dosya seçin, klasörleri birleştirin ve aynı isimli dosyalar için toplu karar verin. Alt çubuktan **Aktarımlar** panelini açın. **Sorunlar** düğmesiyle hataları ve iptal edilen işlemleri inceleyin. [Kullanım kılavuzu](docs/editor-kilavuzu.md)

### 1.6.0

- **Two panels at once.** Drag **Folders** to one edge and **FTP/SFTP** to the other. Resize using the wider dividers. Double-click a divider to reset it. The layout survives a restart.
- **Two-way file transfers.** Drop a file or folder on the other panel to copy it. Create and organize files on the server, or save an untitled document directly to an FTP/SFTP account.
- **Find a file by name.** Press **Ctrl+Shift+F** and type a name or extension. The folder path appears under each result. Use **Ctrl+Alt+F3** to search inside files.
- **CMD.** Start a local shell in the selected folder. Select output and press **Ctrl+C** to copy.

**Türkçe** · **Klasörler** ve **FTP/SFTP** sekmelerini karşılıklı açın. Dosyaları ve klasörleri sürükleyerek iki yönde kopyalayın. **Ctrl+Shift+F** ile dosyaları adına göre bulun. [Kullanım kılavuzu](docs/editor-kilavuzu.md)

### 1.5.1

- **Windows integration** · Choose Notepad. for PHP, JavaScript, Python and other code files in Windows Default apps, or use **Edit with Notepad.** for a single file.
- **F5** · Refresh the hovered or focused folder in the local, FTP or SFTP tree. In the editor, F5 still inserts the time and date.
- **GitHub Artifact Attestations** · The release job verifies the installer, portable ZIP and checksum files before publishing. The application EXE and preview DLL are covered by the same signed provenance record.

**Türkçe** · Windows’ta .php ve diğer kod dosyalarını Notepad. ile açın. Yerel veya uzak klasörü yenilemek için **F5** kullanın. GitHub üzerinden indirdiğiniz paketin kaynağını yukarıdaki komutla doğrulayabilirsiniz.

### 1.5.0

- **Advanced search.** Use **Ctrl+Alt+F3** to search folder contents. Version 1.6.0 replaces the earlier batch-replacement sidebar with a file name filter.
- **Save to the original server.** **Ctrl+S** sends edits directly to the FTP, FTPS or SFTP file you opened, even after switching accounts. If the server copy has changed, Notepad. stops the save. Double-click a tab to reveal its file in the sidebar.
- **Paste multiple commands into CMD.** Right-click or press **Ctrl+V**. Review and edit the lines before running them. **F1** opens a searchable shortcut browser and quick guide. Audio and video open in your default Windows player.

**Türkçe** · **Ctrl+S** açık sunucu dosyasını doğrudan kaydeder. Sekmeye çift tıklayarak dosyayı yan panelde bulun.

## Code editor

**Format code.** Press **Alt+F6**, **Shift+Alt+F** or **Ctrl+Alt+F** to format the current selection or document. The **{ }** button does the same. The built-in formatters work offline and the whole edit takes one Undo. For mixed PHP pages the formatter handles complete HTML sections, including embedded JavaScript and CSS. **Settings → Code formatting** controls per-language indentation, snippets and optional formatting on save.

**Kodu biçimlendirin.** **Alt+F6** veya kod çubuğundaki **{ }** ile seçimi ya da tüm dosyayı biçimlendirin. HTML’de `ul.menu>li*3>a` yazıp **Tab** ile liste oluşturun. **Ctrl+Alt+O** dosyadaki, **Ctrl+Alt+T** projedeki sembolleri açar. [Dil desteği, sınırlar ve örnekler](docs/editor-kilavuzu.md#tek-tuşla-kodu-biçimlendir)

**PHP shortcuts.** Type `file_p` and press **Tab** to insert `file_put_contents`. Replace the selected filename with `'report.txt'`, press **Tab** to enter the data argument and press **Tab** again to leave the call. Suggestions work offline. The server’s PHP version and installed extensions determine which functions you can run.

**Formatting options.** Project settings in `.editorconfig` and JSON `.prettierrc` files can control indentation and line width. For supported languages, choose a trusted rustfmt, Ruff, gofmt or clang-format executable for this session. External tools apply to whole local documents. Built-in whole-document code formatting is limited to 4 MiB. In larger documents open in the regular editor, supported parsers accept selections of complete blocks totaling up to 256 KiB. Section editing has no formatter.

**Try a project in five minutes.** Open the [sample files](docs/kod-ornekleri/) in a folder. Press **Ctrl+P** and type `@toplam` in `index.php` to find a symbol in the file, or `#toplam` to search the project. In `hesap.py`, type `de` on a new line and press **Tab** to accept the first suggestion. The missing parenthesis in `hata.py` is intentional. Press **F8** to find it.

| Task | How to do it |
| --- | --- |
| Choose a language | The file name selects the mode. Use the status bar to override it or remember a choice for an extension. |
| Move through code | Click to place the caret. Double-click to select a variable, function or other name. Use **F12** or **Ctrl+click** to look for its definition. **Alt+Left** takes you back. |
| Fold code | Click the arrow beside a multi-line `{ }`, `[ ]` or `( )` block, or press **Ctrl+Alt+B**. Choose **Unfold all** in the command palette to expand the whole file. |
| Make an edit | **Ctrl+Shift+Space** opens suggestions. Select with the arrows and accept with **Tab**. Indent selected lines with **Tab** and outdent with **Shift+Tab**. |
| Review a change | Compare against the saved version. Use a code draft to try a change separately, then review the preview before applying it. |
| Search a project | **Ctrl+Shift+F** finds local files by name. **Ctrl+Alt+F3** searches text in folders, selections or open tabs. |
| Find a tool | **Ctrl+Shift+P** opens the command palette. Try sorting, removing duplicate lines, JSON formatting, XML formatting or case conversion. |

Notepad. has **54 code and configuration profiles** plus plain text and Markdown. Built-in Tree-sitter syntax checks cover PHP, SQL, JavaScript, TypeScript, TSX, Python, HTML, CSS, XML and JSON. Other profiles offer highlighting and word suggestions. Local analysis has limits on files over 1 MiB and very long lines. For type-aware features, configure a trusted local language server. The editor does not install one automatically.

**Find the active file.** Double-click a saved tab to select it in the sidebar. Right-click a local tab and choose **Show in folder** to select it in Windows Explorer. For a remote tab, use **Show on server**.

**Reopen a closed tab.** Press **Ctrl+Shift+T** or right-click a tab or empty space on the tab bar and select **Reopen closed tab**. Repeat to restore earlier tabs. The history stays in this window for up to 20 tabs. Saved files reopen from disk. Untitled text is kept in memory only, with a 16 MiB total limit. Closing the window clears the history.

**Windows file associations.** To open PHP, JavaScript, Python, HTML, CSS and other source files in Notepad., enable text and code integration during setup or choose **Settings → Make Notepad. the default for text and code…** Select the extensions in Windows Default apps. To open one file without changing its default, right-click it in Explorer and choose **Edit with Notepad.**

**Files and folders.** Hover over a local or remote folder and press **F5** to refresh it. The folder tree and **Ctrl+O** show all file types by default. Click a local image or PDF to use the Windows viewer. Click local audio or video to open your default player. Drop a file onto code to insert its full path, onto the tab area to open it, or onto an FTP/SFTP destination to prepare an upload. **View → Line numbers** remembers separate choices for code and text.

**Spelling and help.** Under **View → Spelling languages**, select one or two dictionaries. Turkish and English are bundled for offline use. Other choices need the corresponding Windows dictionary. When both dictionaries are available, a word accepted by either passes. Right-click a marked word for suggestions. The checker skips code files and documents over 512 KiB. **F1** or the keyboard icon beside Settings opens the shortcut list and quick guide. Search by key or command, filter by category and click a row to assign a new shortcut.

**Compatibility.** The x64 builds target Windows 10 and 11. Windows 7 and Windows Server 2008 R2 are unsupported.

## Large file editor for Windows

Working with a big log file? Open it with **Ctrl+O**. At 8 MiB, Notepad. switches to a paged reader. Move the slider or enter a page number to jump through the file. Choose **Edit section**, make your changes and press **Ctrl+S**.

- The editor reads 32 KiB sections. Windows tests cover opening a 1 GiB file and saving an edited section.
- Saving streams a replacement file in the same folder. Keep enough free disk space for one complete copy.
- Printing and PDF export are available in the regular editor. Large files use the section editor.

## FTP, FTPS and SFTP editor for Windows

1. Choose **FTP/SFTP → New connection**. Enter the host, username and remote folder. For SFTP, enter a password or choose a private key. Check the SHA-256 fingerprint with the server administrator before trusting it. Choose **Save and connect**.
2. Open the **FTP/SFTP** tab in the sidebar. Pick a profile from **Accounts** or click its row to connect. Click the active row again to disconnect. Double-click a text file to edit it. Double-click audio or video to download a temporary copy and open it in your default Windows player. Keep the tab open during playback. Double-click a PDF or raster image to preview it in a read-only tab with zoom, fit to window and PDF page navigation. Use **Save local copy** for the original bytes. **Ctrl+P** can search open files and the last directory listing for each account without connecting again.
3. For older FTP and FTPS servers, set **File name encoding** independently of file contents. Check the document encoding at the bottom. A **?** marks a guess. **Reopen with encoding** interprets the existing bytes again. **Convert to encoding** changes how the next save writes the text. Unrepresentable characters block the save.
4. Press **Ctrl+S** to save directly to the original account and path without an extra upload prompt. The app verifies the upload and checks the server copy against the opening hash. If it changed, save a separate copy and compare. To upload new files or folders, drop them onto the account panel.

### Automatically upload local changes

Drag one folder from **Folders** to a directory in **FTP/SFTP**. Dropping `shop` onto `/www` targets `/www/shop`. Check the account and both paths before you confirm.

- **Upload once** copies the folder once. This is the default.
- **Link local folder** starts watching after the initial transfer succeeds. The overwrite choices in this dialog apply to that transfer. Later saves overwrite the matching remote files automatically while Notepad. is running. For example, saving `shop/css/site.css` updates `/www/shop/css/site.css`.
- Click a linked folder or subfolder to open it on the server. Right-click a local file or folder and choose **Send to FTP** to send changes manually, including edits made while Notepad. was closed.
- Open **FTP/SFTP → Linked folders** to pause, resume or remove a link. Check **Transfers** for the source, destination and result.

This is a one-way upload. Remote changes are not downloaded automatically. By default, deleting a local file leaves the server copy in place. To change that for one link, select **Also delete files on the server when I delete them locally** during setup or in **FTP/SFTP → Linked folders**. This permanently removes the corresponding server file after a short delay. Only new file deletions detected while the link is active apply. The editor never removes a remote folder tree through this setting. Automatic uploads skip items such as `.env`, `.git`, private keys and temporary files. Check the folder for other sensitive files before linking.

Use **.. Parent folder** above the file list to go up one level. Expand the arrow beside it to jump to a higher directory. The row is hidden at the root.

### Connection types

| Connection | Authentication and transport |
| --- | --- |
| SFTP | SSH password or private key. The accepted host key is pinned. |
| FTPS | Explicit TLS with certificate validation. |
| FTP | Passive, binary transfer. Passwords and data travel in clear text. Use SFTP or FTPS when available. |

**Two panels.** Drag a tab to the opposite window edge or use its context menu. Drag between **Folders** and **FTP/SFTP** to copy in either direction. Drag within the same server to move, or hold **Ctrl** to copy. Right-click to create a file or directory, cut, copy or paste. **Save to FTP/SFTP** sends an untitled or local document to the chosen account. Switching tabs preserves expanded folders.

**Filter by name.** Expand a matching remote folder to see its contents. Its children remain visible even if their names do not contain the search text. Press **Esc** in the field or click **×** to clear it.

**Explorer and transfers.** Click a folder to expand it or double-click to enter it. Use **F2** to rename a focused item and **Delete** to review a deletion. Open **Transfers** from the status bar and drag the top edge to resize the panel. Click a source or destination to copy its path, or a status icon to copy the row. **Problems** filters errors and cancellations. Hiding the panel from **View** keeps the queue running. The panel’s × button disconnects and cancels the queue. History lasts until you clear it or exit.

**Compare and copy.** Right-click the remote path to compare the current directory with a local folder. Review the differences and choose a direction. To copy between two accounts, right-click another account and open it in the second panel. Data passes through your PC.

**Folders.** Ctrl-click individual items or Shift-click a range in the FTP/SFTP tree. Drag the selection to a local folder or right-click and choose **Download**. The selection shares one conflict policy. Selecting a folder includes its descendants once. Drop a single folder onto a folder of the same name to merge their contents directly. Empty subfolders and unrelated local files are kept. Choose whether to overwrite, skip or keep both versions when file names conflict. You can apply one decision to the remaining conflicts. Confirming **Delete** permanently removes the folder and all its contents, including hidden files. Cancelling a batch leaves completed changes in place. Cancelling a new upload keeps the expanded folders open.

**Transfer speed.** In the account’s **Advanced settings → Parallel transfers**, choose 1–8 simultaneous connections for multi-file operations (default 3). If the server refuses extra connections, the remaining ones continue. This setting does not split individual files or guarantee a particular speed.

**Preview limits.** The full remote file downloads to a temporary folder. Preview supports PDF up to 128 MiB and PNG, JPEG, WebP, GIF, BMP, ICO and TIFF up to 48 megapixels and 256 MiB decoded. Only the first frame is shown. SVG opens as editable source.

**Opening accounts.** Both the installed and portable apps protect saved accounts with your Windows sign-in. No master password is required. New profiles have **Remember password** on by default. Click an account in the FTP/SFTP tab to connect. To connect when the app starts, turn on **Advanced settings → Connect at startup** and keep the account visible in the sidebar. Drag a dialog by its title or double-click the title to center it.

**FTP/SFTP → Edit as text** lists all saved FTP, FTPS, SFTP and SSH accounts, including hidden ones. **Copy backup** copies the saved profiles as TOML. Unsaved edits, private keys, key passphrases, server fingerprints and machine-specific settings stay out of the backup. **Open account file…** lets you view another copy’s Windows-protected account file or a current export in read-only mode.

To restore a backup, select all the text, paste the backup, preview the changes and save. Paste one TOML block per account, or replace the editor contents with a current plain-text `.npvault` export. Preview the changes before saving. Matching names update existing accounts. Omitted accounts remain saved. Passwords are hidden by default. Including passwords or adding a `password` field makes them readable in copied text.

```toml
[[accounts]]
name = "Example"
protocol = "SFTP"
host = "files.example.org"
user = "editor"
root = "/www"
parallel = 3
```

**Import / Export.** New `.npvault` exports are unencrypted and contain host names and user names. Passwords are excluded by default. If you select **Include saved passwords**, anyone with the file can read them. Private keys and their passphrases are excluded. Export before moving to a different PC or Windows account. Older portable files remain at `data/accounts.npvault`. To import one, select it and enter its original password. If you forgot it, create a new connection using your server credentials.

**Limits.** Remote editing downloads a temporary working file first. Large files use section editing after download. Keep enough free space for a complete copy and its replacement. Transfers restart from the beginning. On servers without direct replacement, the app temporarily renames the original and attempts rollback on failure. This operation is not atomic. Keep independent backups of important files.

## FTP/SFTP ile uzak dosya düzenleme

1. **FTP/SFTP → Yeni bağlantı** menüsünde sunucuyu, kullanıcı adını ve uzak klasörü girin. SFTP için parola veya özel anahtar kullanabilirsiniz. **Kaydet ve bağlan** seçeneğine tıklayın. İlk bağlantıda SSH parmak izini sunucu yöneticinizle doğrulayın.
2. **FTP/SFTP** sekmesini açın. Üstteki **Hesaplar** listesinden seçim yapın veya hesabın satırına tıklayın. Metin dosyasını düzenlemek için çift tıklayın. Ses veya video dosyasına çift tıklayınca dosya geçici klasöre indirilir ve Windows’un varsayılan oynatıcısında açılır. Oynatma sırasında sekmeyi açık tutun. PDF ve resim dosyalarına çift tıklayınca salt okunur bir önizleme sekmesi açılır. Yakınlaştırabilir, pencereye sığdırabilir ve PDF sayfaları arasında geçebilirsiniz. **Yerel kopya kaydet** özgün dosyayı korur. Bağlantıyı kesmek için açık hesaba tekrar tıklayın. **Ctrl+P** açık dosyaları ve hesapların son listelenen klasörlerindeki dosyaları arar.
3. **Ctrl+S** ile değişiklikler ikinci bir yükleme onayı olmadan dosyayı açtığınız hesaba ve konuma kaydedilir. Sunucudaki dosya değişmişse kayıt durur. **Sunucuda farklı kaydet** veya **Yerel kopya kaydet** ile çalışmanızı koruyabilirsiniz. Yeni dosya ve klasörleri hesap paneline sürükleyip bırakarak yükleyebilirsiniz.
4. Normal boyutlu bir dosyanın yüklemesi başarısız olduysa aynı Windows kullanıcısıyla aynı hesap ve dosyayı yeniden açın. Kurtarma kopyası varsa **FTP/SFTP → Gönderilmemiş değişiklikleri kurtar** seçeneği görünür. Değişiklikleri denetleyip yeniden kaydedin.

### Yerel değişiklikleri otomatik yükleme

**Klasörler** panelinden tek bir klasörü **FTP/SFTP** panelindeki dizine sürükleyin. Örneğin `magaza` klasörünü `/www` üzerine bırakırsanız hedef `/www/magaza` olur. Onaylamadan önce hesabı ve iki klasör yolunu kontrol edin.

- **Bir kez yükle** varsayılan seçenektir. Daha sonraki değişiklikler otomatik gönderilmez.
- **Yerel klasörle eşleştir** ilk aktarım başarıyla tamamlandığında izlemeyi başlatır. Çakışma kararları o aktarıma aittir. Notepad. açıkken sonraki kayıtlar aynı yoldaki uzak dosyanın üzerine otomatik yazılır. Örneğin `magaza/css/site.css` kaydedildiğinde `/www/magaza/css/site.css` güncellenir.
- Eşleşmiş bir klasöre veya alt klasöre tıklayarak sunucudaki karşılığını açın. Notepad. kapalıyken değişen dosyaları göndermek için sağ tıklayıp **FTP’ye gönder** seçeneğini kullanın.
- **FTP/SFTP → Eşleşmiş klasörler** menüsünden eşleştirmeyi duraklatın, sürdürün veya kaldırın. **Aktarımlar** panelinde kaynağı, hedefi ve sonucu inceleyin.

Aktarım yerelden sunucuya doğru çalışır. Sunucudaki değişiklikler otomatik indirilmez. Varsayılan olarak yerelde silinen dosyanın kopyası sunucuda kalır. Eşleştirirken veya **FTP/SFTP → Eşleşmiş klasörler** menüsünden **Yerelde sildiğim dosyaları sunucudan da sil** kutusunu işaretleyebilirsiniz. Bu seçenek yalnızca eşleştirme etkinken algılanan yeni dosya silme işlemlerini kısa bir beklemeden sonra sunucuya uygular. Sunucudan silme kalıcıdır. Klasör ağaçları topluca silinmez. Otomatik yükleme `.env`, `.git`, özel anahtar ve geçici dosyalar gibi öğeleri atlar. Eşleştirmeden önce klasörde başka hassas dosyalar olup olmadığını kontrol edin.

Dosya listesindeki **.. Üst klasör** satırına tıklayarak bir seviye yukarı çıkın. Daha üst dizinlere geçmek için yanındaki oku açın. Kök dizinde bu satır görünmez.

### Dosya yönetimi

**İki panel.** Sekmeleri karşı kenarlara taşıyın. **Klasörler** ve **FTP/SFTP** arasında dosya ve klasörleri sürükleyerek kopyalayın. Aynı sunucuda sürükleyerek taşıyın, kopyalamak için **Ctrl** tuşunu basılı tutun. Sağ tıkla dosya veya klasör oluşturabilir, kesebilir, kopyalayabilir ve yapıştırabilirsiniz. **FTP/SFTP’ye kaydet** ile yeni ya da yerel bir belgeyi sunucuya gönderin. Sekme değiştirince açık klasörler korunur.

**Ada göre filtreleme.** Aramayla bulduğunuz uzak klasörü genişlettiğinizde içeriği de görünür. **Esc** veya **×** ile aramayı temizlediğinizde açık klasörler korunur.

**Gezgin ve aktarımlar.** Klasörü genişletmek için tıklayın, içine girmek için çift tıklayın. Seçili öğeyi **F2** ile yeniden adlandırın veya **Delete** ile silme onayını açın. Alt çubuktan **Aktarımlar** panelini açın. Üst kenarı sürükleyerek boyutunu değiştirin. Yolu kopyalamak için kaynağa veya hedefe, satırı kopyalamak için durum simgesine tıklayın. **Sorunlar** ile hataları ve iptalleri süzün. Paneli **Görünüm** menüsünden gizlerseniz aktarımlar sürer. Paneldeki × bağlantıyı keser ve kuyruğu iptal eder. Geçmiş siz temizleyene veya uygulamadan çıkana kadar saklanır.

**Karşılaştırma ve kopyalama.** Sunucu yoluna sağ tıklayarak açık dizini yerel bir klasörle karşılaştırın. Farkları inceleyip aktarım yönünü seçin. İki hesap arasında kopyalamak için diğer hesaba sağ tıklayıp ikinci panelde açın. Veri bilgisayarınız üzerinden geçer.

**Klasörler.** FTP/SFTP ağacında Ctrl ile tek tek, Shift ile aralıktaki öğeleri seçin. Seçimi yerel klasöre sürükleyin veya sağ tıklayıp **İndir** seçeneğini kullanın. Üst klasörle birlikte seçilen alt öğeler bir kez indirilir. Tek bir klasörü aynı adlı yerel klasöre bırakırsanız içerikleri doğrudan birleştirilir. Boş alt klasörler ve yalnızca yerelde bulunan dosyalar korunur. Çakışan dosyaların üzerine yazabilir, bu dosyaları atlayabilir veya iki kopyayı da saklayabilirsiniz. Kararınızı kalan çakışmalara uygulayabilirsiniz. Silmeyi onaylarsanız gizli dosyalar dahil tüm içerik kalıcı olarak silinir. Toplu işlemi iptal etmek tamamlanan adımları geri almaz. Yeni bir yüklemeyi iptal ederseniz açık klasörler korunur.

**Önizleme sınırları.** Uzak dosya önce geçici klasöre indirilir. PDF için üst sınır 128 MiB, PNG, JPEG, WebP, GIF, BMP, ICO ve TIFF için 48 megapiksel ve çözülen veride 256 MiB’dir. Yalnızca ilk kare gösterilir. SVG dosyaları kaynak metin olarak açılır.

**Aktarım hızı.** Hesabın **Gelişmiş ayarlar → Eşzamanlı aktarım** bölümünden çok dosyalı işlemler için 1–8 bağlantı seçebilirsiniz. Varsayılan değer 3’tür. Sunucu ek bağlantıları reddederse diğer bağlantılar çalışmaya devam eder. Bu ayar tek dosyayı parçalara bölmez. Hız sunucuya ve ağınıza bağlıdır.

**Bağlantıyı açma.** Kurulu ve taşınabilir sürümlerde kayıtlı hesaplar Windows oturumunuzla korunur. Ana parola gerekmez. Yeni bağlantılarda **Parolayı hatırla** varsayılan olarak açıktır. Bağlanmak için FTP/SFTP sekmesinde hesabınıza tıklayın. Uygulama açıldığında otomatik bağlanmak için **Gelişmiş ayarlar → Başlangıçta bağlan** seçeneğini açın ve hesabı sol panelde görünür tutun. Pencereleri başlıklarından sürükleyebilir, başlığa çift tıklayarak ortalayabilirsiniz. Düz FTP parolayı ve içeriği açık gönderir. Mümkünse SFTP veya FTPS seçin.

**FTP/SFTP → Metin olarak düzenle** penceresinde gizli olanlar dahil tüm kayıtlı FTP, FTPS, SFTP ve SSH hesapları listelenir. **Yedeği kopyala** kayıtlı hesapları TOML biçiminde panoya alır. Kaydedilmemiş değişiklikler, özel anahtarlar, anahtar parolaları, sunucu parmak izleri ve bilgisayara özgü ayarlar yedeğe girmez. **Hesap dosyası aç…** ile başka bir kopyanın Windows korumalı hesap dosyasını veya güncel bir dışa aktarma dosyasını salt okunur açabilirsiniz.

Yedeği geri yüklemek için metnin tamamını seçin, yedeği yapıştırın, değişiklikleri önizleyin ve kaydedin. Her hesap için aşağıdaki gibi bir TOML bloğu yapıştırın. Güncel bir düz metin `.npvault` dışa aktarma dosyasının tüm içeriğini de düzenleyicideki metnin yerine yapıştırabilirsiniz. Kaydetmeden önce değişiklikleri önizleyin. Aynı adlı hesaplar güncellenir, metinde bulunmayan hesaplar korunur. Parolalar varsayılan olarak gizlidir. Parolaları dahil ederseniz veya `password` alanı eklerseniz kopyalanan metinde açıkça görünürler.

```toml
[[accounts]]
name = "Example"
protocol = "SFTP"
host = "files.example.org"
user = "editor"
root = "/www"
parallel = 3
```

**Hesapları taşıma.** Bilgisayar veya Windows kullanıcısı değiştirmeden önce **FTP/SFTP → İçe aktar / Dışa aktar** menüsünü kullanın. Yeni `.npvault` dosyaları şifresizdir. Sunucu ve kullanıcı adları görünür. Parolalar varsayılan olarak dışarı aktarılmaz. **Kayıtlı parolaları dahil et** seçeneğini açarsanız dosyayı alan herkes parolaları okuyabilir. Özel anahtarlar ve anahtar parolaları dosyaya eklenmez. Eski taşınabilir sürümdeki `data/accounts.npvault` dosyası korunur. Bu dosyayı içe aktarmak için eski ana parolayı girin. Hatırlamıyorsanız sunucu bilgilerinizle yeni bir bağlantı oluşturun.

**Sınırlar.** Uzak dosya önce geçici bir klasöre tamamen indirilir. Büyük dosyaları daha sonra bölüm bölüm düzenleyebilirsiniz. Kesilen aktarım baştan başlar. Doğrudan değiştirmeyi desteklemeyen sunucularda uygulama eski dosyayı geçici olarak yeniden adlandırır ve hata durumunda geri yüklemeyi dener. Bu sırada bağlantı koparsa sunucuda geçici bir yedek kalabilir.

## SSH terminal · SSH terminali

**EN**  Open **SSH → New connection**, enter the host and user, and select password or private key authentication. Check the first server fingerprint with the administrator before trusting it. Saved writable SFTP accounts also appear in the SSH sidebar. The server must allow interactive shells.

- Double-click an account to open or resume a terminal. Use **+** for a separate shell with its own working directory. **Ctrl+Shift+J** hides or restores the terminal. **×** disconnects it. Reconnecting starts a fresh shell.
- Drag the panel edge or use **□** to expand. Select output with the mouse, copy with **Ctrl+Shift+C**, paste with **Ctrl+V** and interrupt a command with **Ctrl+C**. Check the destination and contents of a multiline paste before confirming.
- Right-click an SFTP folder or remote editor tab and select **Open SSH terminal**. For a POSIX shell, **Insert command** prepares a quoted directory change. Check it before pressing Enter. SFTP and SSH may use different root paths. The **SFTP** button returns to the account’s file browser.

**TR**  **SSH → Yeni bağlantı** menüsünde sunucu ve kullanıcı adını yazın. Parola veya özel anahtar seçin. İlk bağlantıda sunucu parmak izini yöneticiyle doğrulayın. Yazma izni açık SFTP hesapları da SSH panelinde görünür. Sunucunun etkileşimli kabuk erişimine izin vermesi gerekir.

- Hesaba çift tıklayarak terminali açın veya mevcut oturuma dönün. **+** ile aynı sunucuda bağımsız bir kabuk açabilirsiniz. **Ctrl+Shift+J** terminali gizler ya da geri getirir. **×** bağlantıyı kapatır. Yeniden bağlanmak yeni bir oturum açar.
- Panelin kenarını sürükleyin veya **□** ile büyütün. Çıktıyı fareyle seçip **Ctrl+Shift+C** ile kopyalayın. **Ctrl+V** yapıştırır, **Ctrl+C** çalışan komutu keser. Birden fazla satır yapıştırırken hedefi ve metni kontrol edin.
- Bir SFTP klasörüne veya uzak dosya sekmesine sağ tıklayıp **SSH terminali aç** seçeneğini kullanın. POSIX uyumlu kabuklar için **Komutu ekle** klasör değiştirme komutunu hazırlar. SFTP ve SSH kök dizinleri farklı olabileceğinden Enter’a basmadan önce yolu kontrol edin. **SFTP** düğmesi aynı hesabın dosya gezginini açar.

**SSH → Edit as text / Metin olarak düzenle**

```toml
[[accounts]]
name = "Demo"
protocol = "SSH"
host = "server.example.org"
user = "editor"
port = 22
environment = "Test"
remember = false
```

## Character encoding · Karakter kodlaması

Click the encoding in the status bar of the regular editor to preview, reopen or convert a file. The 46 choices include byte-order and BOM variants.

FTP ve FTPS hesaplarında **Dosya adı kodlaması** ile içerik kodlamasını ayrı ayrı seçebilirsiniz. Normal editörde durum çubuğundaki kodlamaya tıklayın. Listede `Latin-5` veya `CP1254` gibi adlarla arama yapabilirsiniz. **?** otomatik tahmini gösterir. Örneğin `Ýstanbul` görünüyorsa **Başka kodlamayla yeniden aç → Windows-1254** önizlemesini kontrol edin. Metni UTF-8 olarak kaydetmek için **Kodlamaya dönüştür → UTF-8** seçin ve **Ctrl+S** tuşlarına basın. Hedef kodlamanın desteklemediği bir karakter varsa kayıt engellenir.

| Family · Aile | Options · Seçenekler |
| --- | --- |
| Unicode | UTF-8 with or without BOM, UTF-16 and UTF-32 LE/BE with or without BOM |
| Turkish · Türkçe | Windows-1254, ISO-8859-9 (Latin-5), DOS-857 |
| Other · Diğer | ASCII, Windows-1250–1258, ISO-8859-1–11 and 13–16, DOS-437/850/866, KOI8-R/U, Shift_JIS, EUC-JP, GB18030, Big5, EUC-KR |

## Multi-cursor undo · Çoklu imleçte geri alma

**Undo keeps your cursors.** Press **Ctrl+Z** after a multi-cursor edit to restore all selections and their directions. Type again to replace them together, or use **Ctrl+Y** or **Ctrl+Shift+Z** to redo. This works in the regular editor and in **Edit section** for large files.

**Geri aldığınızda imleçler korunur.** Toplu düzenlemeden sonra **Ctrl+Z** ile tüm seçimleri ve yönlerini geri getirin. Yeni metni doğrudan yazabilir veya **Ctrl+Y** ya da **Ctrl+Shift+Z** ile işlemi yineleyebilirsiniz. Bu özellik büyük dosyalarda **Bölümü düzenle** penceresinde de çalışır.

## Multi-cursor editing and search · Çoklu imleç ve arama

Search across the whole file, then use multiple cursors inside the section you want to change. Up to 10,000 cursors are supported.

Dosyanın tamamında arama yapın, ardından değiştirmek istediğiniz bölümde çoklu imleçle düzenleyin. En fazla 10.000 imleç kullanabilirsiniz.

| Shortcut | English | Türkçe |
| --- | --- | --- |
| Ctrl+F, Enter / F3, Shift+F3 | Search the entire large file, next or previous result | Büyük dosyanın tamamında ara, sonraki veya önceki sonuca git |
| Ctrl+F2 or Ctrl+Shift+L | Select all occurrences in the document or editable section | Belgede veya düzenlenen bölümde tüm eşleşmeleri seç |
| Shift+← / → | Extend or shrink every selection | Her imleçte seçimi genişlet veya daralt |
| Alt+click, Esc | Add or remove a caret, return to one caret | İmleç ekle veya kaldır, tek imlece dön |
| Alt+Shift+I | Place a caret at each selected line end | Seçilen satırların sonuna imleç ekle |
| Alt+Shift+L | Toggle a task list | Görev listesine dönüştür |
| Ctrl+W | Close the active document. The last document leaves the window open during FTP, SFTP or SSH work. Otherwise it exits after any save prompt. | Etkin belgeyi kapat. FTP, SFTP veya SSH kullanırken son belge kapansa da pencere açık kalır. Diğer durumlarda son sekmede kaydetme sorusundan sonra çıkılır. |

## Markdown, logs and everyday text

| Task | How it works |
| --- | --- |
| Write a README | Switch between formatted editing, raw Markdown, split view and preview with **Ctrl+Enter**. Edit tables as grids, tick tasks and draw Mermaid diagrams. |
| Share notes | Copy formatted text into Word or email, print, or export to PDF. PDF and Mermaid use Edge or Chrome in the background. |
| Find a file | Press **Ctrl+P** to compare matching names and paths. Right-click a tab or recent file to reveal it in Explorer. |
| Organize work | Click the vertical **Folders**, **Recent files** and **Drafts** tabs. Pin a panel, hide it in View or reopen one of the last 50 files. |
| Keep a draft | Double-click an untitled tab’s name. Named drafts live under `%TEMP%\NotepadDot\Drafts`. Use **Save as** for permanent copies. |
| Work in a terminal | **Ctrl+"** opens CMD in the selected local folder or the active document’s directory. Select output and press **Ctrl+C** to copy it. Use **Tab** or **Ctrl+Space** for completions and **Right** to accept a history suggestion. Enable **Enhance Windows CMD** in Settings or Setup to use [Notepad. CMD](docs/notepad-cmd.md) when you open **Win+R → cmd**. Paste with **Ctrl+V** or right-click. Review and edit multiple lines before choosing **Run**. Hiding the panel keeps the session running. |
| Edit Windows files | Register text formats during setup, then confirm defaults in Windows Settings. Right-click BAT, CMD or REG files and choose **Edit with Notepad.** |
| Customize the editor | Remap shortcuts, switch themes, toggle word wrap with **Alt+Z** or enter focus mode with **F11**. |

## Türkçe

- **Kod biçimlendirme ve PHP** · **Alt+F6** ile seçimi veya belgeyi biçimlendirin. PHP’de `file_` yazın, oklarla bir öneri seçin. **Tab** ile işlevi ekleyin ve gerekli parametrelerde ilerleyin.
- **Klasörde dosya bul** · **Ctrl+Shift+F** ile dosya adının bir bölümünü yazın. Aynı adlı sonuçları altlarında görünen klasör yolundan ayırt edin. İçerik araması için **Ctrl+Alt+F3** kullanın.
- **Komut satırı** · Yeni CMD oturumu seçili yerel klasörde veya etkin belgenin dizininde başlar. Metin seçip **Ctrl+C** ile kopyalayın. **Ctrl+V** ile yapıştırdığınız çok satırlı komutları çalıştırmadan önce gözden geçirin.
- **Ses ve video** · MP3 veya MP4 dosyasına yerel klasörde tek, uzak klasörde çift tıklayın. Windows’un varsayılan oynatıcısı açılır. Uzaktaki dosya önce geçici olarak indirilir.

**Notepad.**, Windows 10 ve 11 x64 için ücretsiz ve açık kaynaklı bir kod, metin, Markdown ve büyük dosya düzenleyicisidir. Windows 7 ve Windows Server 2008 R2 desteklenmiyor. [Kurulum dosyasını veya taşınabilir ZIP paketini indirin](https://github.com/murathalacoglu-eng/notepad-dot/releases/latest). ZIP kullanıyorsanız klasöre çıkarıp `NotepadDot.exe` dosyasını açın.

[Kod editörü kılavuzu](docs/kod-editoru.md) · [Metin düzenleme araçları](docs/editor-kilavuzu.md) · [Örnek proje](docs/kod-ornekleri/) · [Yazım örneği](docs/Yazim.txt) · [Uzak dosyalar](#ftpsftp-ile-uzak-dosya-düzenleme) · [SSH terminali](#ssh-terminal--ssh-terminali)

- **Klasörde göster** · Yerel veya uzak klasörün üzerindeyken **F5** ile o klasörü yenileyin. Sekmeye çift tıklayarak dosyayı yan panelde seçin. Yerel sekmeye sağ tıklayıp **Klasörde göster** ile Windows Gezgini’ni açın. FTP/SFTP için **Sunucuda göster** seçeneğini kullanın.
- **Kapatılan sekmeyi geri açma** · **Ctrl+Shift+T** tuşlarına basın veya sekmeye ya da sekme çubuğundaki boş alana sağ tıklayıp **Kapatılan sekmeyi geri aç** seçeneğini kullanın. Tekrar bastığınızda bir önceki sekmeye dönersiniz. Son 20 sekmenin geçmişi pencere kapanınca temizlenir. Kayıtlı dosyalar diskten okunur. Adsız metinler yalnızca bellekte, toplam 16 MiB sınırıyla tutulur.
- **Kod katlama** · Birden çok satıra yayılan `{ }`, `[ ]` ve `( )` bloklarını soldaki okla veya **Ctrl+Alt+B** ile açıp kapatın. **Ctrl+Shift+P** ile komut paletini açıp **Tümünü genişlet** komutunu seçebilirsiniz.
- **Kod düzenleme** · 54 kod ve yapılandırma profili arasından dosya türü otomatik seçilir. **Ctrl+Shift+Boşluk** ile önerileri açın, **Tab** ile ilk öneriyi kabul edin. **F12** tanımı arar, **F8** sonraki soruna gider. **Ctrl+Shift+P** komut paletini açar. Sözdizimi denetimi ve dil sunucusu desteği dile göre değişir.
- **Dosya açma** · **Ctrl+O** ve klasör panelinde tüm dosya türleri görünür. Resim ve PDF dosyaları Windows’un görüntüleyicisinde açılır. MP3, WAV, FLAC, MP4, MKV ve WebM gibi dosyalara tek tıklayarak Windows’un varsayılan oynatıcısında açabilirsiniz. Bir dosyayı kodun üzerine bırakırsanız tam yolu eklenir. Dosyayı açmak için sekme alanına bırakın.
- **Toplu düzenleme** · **Ctrl+Shift+L** veya **Ctrl+F2** tüm eşleşmeleri seçer. Alt çubukta seçim sayısını görürsünüz. **Ctrl+Z** ile kayıtlı içeriğe dönünce değişiklik işareti söner. **Görünüm → Satır numaraları** kod ve metin tercihlerini ayrı hatırlar.
- **Yazım ve yardım** · **Görünüm → Yazım denetimi dilleri** ile iki sözlük seçin. Türkçe ve İngilizce çevrimdışı çalışır. Diğer diller Windows sözlüklerini kullanır. **F1** veya Ayarlar yanındaki klavye simgesiyle kısayolları ve kısa kılavuzu açın. Komut adına veya tuşlara göre arayın. Bir satıra tıklayıp yeni tuşlara basarak kısayolu değiştirin.
- **Sunucular** · Tek FTP/SFTP panelinden hesap seçin, klasörleri indirin ve aktarım sayısını ayarlayın. **Ctrl+Shift+J** ile SSH terminaline geçin. Hesapları metin olarak yedeklerken parolaları eklediğinizde dosyayı okuyabilen herkes parolaları da görebilir.
- **Büyük log dosyaları** · 8 MiB ve üzerindeki dosyalar 32 KiB’lık bölümler hâlinde açılır. Kaydırıcıyla istediğiniz yere gidin, **Bölümü düzenle**’yi seçin ve **Ctrl+S** ile kaydedin. Kayıt sırasında aynı klasörde dosyanın tamamı kadar boş yer gerekir. Bu modda yazdırma ve PDF dışa aktarma kapalıdır.
- **Notlar ve Markdown** · **Ctrl+Enter** ile düzenleme, ham metin, bölünmüş görünüm ve önizleme arasında geçin. Tablo, görev listesi ve Mermaid diyagramları ekleyin. PDF ve diyagramlar Edge veya Chrome kullanır.
- **Dosyalar ve taslaklar** · **Ctrl+P** ile dosya adına göre arayın ve yolunu görün. Soldaki panellerden klasörlere, son 50 dosyaya ve taslaklara ulaşın. Adsız sekmenin adına çift tıklayarak taslağı adlandırın. Geçici dosyalar silinebildiğinden kalıcı belgeleri **Farklı kaydet** ile saklayın.
- **Windows ile kullanım** · Kurulumda metin ve kod dosyalarını etkinleştirin. Windows’un **Varsayılan uygulamalar** ekranında .php, .js, .py, .html ve .css gibi uzantılar için Notepad. seçin. Varsayılanı koruyarak dosyayı açmak için sağ tıklayıp **Notepad. ile düzenle** seçeneğini kullanın. Bu komut BAT, CMD ve REG dosyalarında da çalışır. **Ctrl+"** etkin klasörde CMD’yi açıp gizler.
- **Kişiselleştirme** · **Ayarlar → Klavye kısayolları** bölümünde komutu arayıp tuşlarını değiştirin. **Alt+Z** satır kaydırmayı açar. **Ayarlar → Dil** ile Windows dilini izleyin veya istediğiniz dili seçin.

## Languages · Diller

Settings → Language follows Windows by default. Choose a language manually to keep it across restarts.

Türkçe · English · Deutsch · Español · Français · Português · Русский · 简体中文 · 日本語 · हिन्दी · العربية · Bahasa Indonesia

## Editing details

Lists continue on Enter. Pasted images are saved and linked. Format document respects `.editorconfig`. The editor preserves CRLF or LF, reloads external changes and asks before replacing unsaved edits. Tabs can be restored on the next launch.

Choose Light, Dark, Paper or Neon, or follow Windows. Use **Settings → Keyboard shortcuts** to search for a command, assign a different key or restore its default. **Ctrl+B** toggles bold in the editor.

## Keyboard shortcuts

| Shortcut | Action | Shortcut | Action |
|-|-|-|-|
| Ctrl+N, Ctrl+T | New tab | Ctrl+F | Find |
| F1 | Shortcuts and quick guide | Ctrl+Shift+P | Command palette |
| Alt+Space | Quick Search | Ctrl+Shift+Space | Code and SQL suggestions |
| Ctrl+F2, Ctrl+Shift+L | Select all matches | Ctrl+Shift+J | Toggle SSH terminal |
| F12 | Go to definition | Alt+F12 | Peek definition |
| Alt+F6, Shift+Alt+F, Ctrl+Alt+F | Format code | Ctrl+Alt+O, Ctrl+Alt+T | Search file or project symbols |
| F8, Shift+F8 | Next or previous problem | Ctrl+Alt+F3 | Advanced search |
| Ctrl+O | Open | Ctrl+H | Replace |
| Ctrl+Shift+F | Find local files by name | Shift+Insert | Paste into CMD |
| Alt+Z | Toggle word wrap | Ctrl+" | Toggle CMD |
| Ctrl+P | Quick open | F3, Shift+F3 | Find next, previous |
| Ctrl+S | Save | Ctrl+G | Go to line |
| Ctrl+Shift+S | Save as | F5 | Refresh the hovered or focused folder, or insert date and time in the editor |
| Ctrl+Alt+S | Save all | Ctrl+Alt+F | Format document |
| Ctrl+W | Close tab | Ctrl+Enter | Next mode |
| Ctrl+Tab, Ctrl+Shift+Tab | Next, previous tab | Ctrl+Shift+T | Reopen closed tab |
| Ctrl+B, Ctrl+I, Ctrl+Shift+D | Bold, italic, strikethrough | F11 | Focus mode |
| Ctrl+D | Duplicate current line or selection | Ctrl+Shift+E | Toggle folder panel |
| Ctrl+E, Ctrl+K | Inline code, link | Ctrl+Plus, Ctrl+Minus, Ctrl+0 | Zoom |
| Ctrl+Shift+U, Ctrl+Shift+O | Bullet or numbered list | Ctrl+Shift+C | Copy as formatted text |
| Ctrl+Shift+Q, K, G | Quote, code block, table | Tab, Shift+Tab (in a table) | Next, previous cell |

## Command line

```text
NotepadDot.exe [file]                 open a file (-e, -r, -s or -p: in Edit, Raw, Split or Preview)
NotepadDot.exe --new-window [file]    open in a new window instead of the running one
NotepadDot.exe --register-file-types  register supported text file types and script edit commands
NotepadDot.exe --register-preview     show .md files in Explorer's preview pane (needs the DLL)
NotepadDot.exe --unregister-file-types
NotepadDot.exe --version
```

## Build from source

On Windows, with [Rust](https://rustup.rs) (the version in `rust-toolchain.toml` is installed
automatically), install static OpenSSL for the MSVC toolchain with vcpkg.
Set `VCPKG_ROOT` to your vcpkg installation directory.

```text
vcpkg install openssl:x64-windows-static-md
cargo build --locked --release -p rustdown-app
```

This makes `target\release\NotepadDot.exe` and `notepaddot_preview.dll`.
`installer\package.ps1 -SourceDir target\release` builds the installer and the portable zip
(it needs [Inno Setup 6](https://jrsoftware.org/isinfo.php)).

## License

[MIT License and copyright notices](LICENSE) · [Third-party components](THIRD-PARTY-NOTICES.md)
