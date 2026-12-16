<img src="assets/icon.png" width="64" align="right" alt="Notepad.">

# Notepad. · Windows text editor

**[Download for Windows · Windows için indir](https://github.com/murathalacoglu-eng/notepad-dot/releases/latest)**　 [Türkçe](#türkçe)　 [Keyboard shortcuts](#keyboard-shortcuts)　 [Report a bug](https://github.com/murathalacoglu-eng/notepad-dot/issues)

Open a 1 GB log, edit a section and save it without loading the whole file into memory. Edit remote files over SFTP, FTPS or FTP. Convert Windows-1254 and other encodings to UTF-8. Write Markdown with a live preview, edit configuration files and run CMD in the folder you’re working in.

**Windows 10 / 11 x64** · **12 languages** · **Portable ZIP or installer** · **MIT**

| Download 1.3.0 | Choose this if you want to… |
| --- | --- |
| **[Windows installer · Kurulum EXE](https://github.com/murathalacoglu-eng/notepad-dot/releases/download/v1.3.0/NotepadDot-1.3.0-setup.exe)** | Add a Start menu entry, register file types or enable Markdown preview in File Explorer. |
| **[Portable edition · Taşınabilir ZIP](https://github.com/murathalacoglu-eng/notepad-dot/releases/download/v1.3.0/NotepadDot-1.3.0-portable.zip)** | Extract the ZIP and run `NotepadDot.exe`. Settings stay in the adjacent `data` folder. |

The binaries are unsigned. Compare the SHA-256 hash with the matching checksum on the [release page](https://github.com/murathalacoglu-eng/notepad-dot/releases/tag/v1.3.0) before running them.

## Large file editor for Windows

Working with a big log file? Open it with **Ctrl+O**. At 8 MiB, Notepad. switches to a paged reader. Move the slider or enter a page number to jump through the file. Choose **Edit section**, make your changes and press **Ctrl+S**.

- The editor reads 32 KiB sections. Windows tests cover opening a 1 GiB file and saving an edited section.
- Saving streams a replacement file in the same folder. Keep enough free disk space for one complete copy.
- Printing and PDF export are available in the regular editor. Large files use the section editor.

## FTP, FTPS and SFTP editor for Windows

1. Choose **FTP/SFTP → New connection**. Enter the host, username and remote folder. For SFTP, enter a password or choose a private key. Check the SHA-256 fingerprint with the server administrator before trusting it. Choose **Save and connect**.
2. Open the **FTP/SFTP** tab in the left sidebar. Pick a profile from **Accounts** or click its row to connect. Click the active row again to disconnect. Double-click a file to edit it. **Ctrl+P** can search open files and the last directory listing for each account without connecting again.
3. For older FTP and FTPS servers, set **File name encoding** independently of file contents. Check the document encoding at the bottom. A **?** marks a guess. **Reopen with encoding** interprets the existing bytes again. **Convert to encoding** changes how the next save writes the text. Unrepresentable characters block the save.
4. Press **Ctrl+S**, check the account and path, then confirm. The app verifies the upload and checks the server copy against the opening hash. If it changed, save a separate copy and compare. To upload new files or folders, drop them onto the account panel. Change the target name in the confirmation dialog if needed.

| Connection | Authentication and transport |
| --- | --- |
| SFTP | SSH password or private key. The accepted host key is pinned. |
| FTPS | Explicit TLS with certificate validation. |
| FTP | Passive, binary transfer. Passwords and data travel in clear text. Use SFTP or FTPS when available. |

**Explorer and transfers.** Click a folder to expand it in the tree. Double-click to enter it. With a file or folder focused, use **F2** to rename it or **Delete** to review a deletion. Read-only accounts disable both commands. Hover over toolbar icons for hints. Click the **Transfers** heading and drag the top edge to resize the panel. Collapse the panel to keep transfers running. Closing it disconnects, cancels the current and queued transfers, and keeps the panel hidden across restarts until you choose **View → Transfers**. Connection failures still open a dialog with retry and connection settings.

**Folders.** Right-click a folder and choose **Download**, then pick its parent folder on your PC. The app creates a new folder with the original name and keeps empty subfolders. It stops if the destination already exists. Confirming **Delete** permanently removes the folder and all its contents, including hidden files. Cancelling a batch leaves completed changes in place. Cancelling a save prompt keeps the expanded folders open.

**Transfer speed.** In the account’s **Advanced settings → Parallel transfers**, choose 1–8 simultaneous connections for multi-file operations (default 3). If the server refuses extra connections, the remaining ones continue. This setting does not split individual files or guarantee a particular speed.

**Opening accounts.** Both the installed and portable apps protect saved accounts with your Windows sign-in. No master password is required. New profiles have **Remember password** on by default. Click an account in the FTP/SFTP tab to connect. To connect when the app starts, turn on **Advanced settings → Connect at startup** and keep the account visible in the sidebar. Drag a dialog by its title or double-click the title to center it.

**FTP/SFTP → Edit as text.** Paste one TOML block per account, or replace the editor contents with a current plain-text `.npvault` export. Preview the changes before saving. Matching names update existing accounts. Omitted accounts remain saved. Passwords are hidden by default. Including passwords or adding a `password` field makes them readable in copied text.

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
2. Soldaki **FTP/SFTP** sekmesini açın. Üstteki **Hesaplar** listesinden seçim yapın veya hesabın satırına tıklayın. Dosyaya çift tıklayarak düzenlemeye başlayın. Bağlantıyı kesmek için açık hesaba tekrar tıklayın. **Ctrl+P** açık dosyaları ve hesapların son listelenen klasörlerindeki dosyaları arar.
3. **Ctrl+S** ile kaydederken hesap ve yolu kontrol edin. Sunucudaki dosya değişmişse kayıt durur. **Sunucuda farklı kaydet** veya **Yerel kopya kaydet** ile çalışmanızı koruyabilirsiniz. Yeni dosya ve klasörleri hesap paneline sürükleyip bırakarak yükleyebilirsiniz.
4. Normal boyutlu bir dosyanın yüklemesi başarısız olduysa aynı Windows kullanıcısıyla aynı hesap ve dosyayı yeniden açın. Kurtarma kopyası varsa **FTP/SFTP → Gönderilmemiş değişiklikleri kurtar** seçeneği görünür. Değişiklikleri denetleyip yeniden kaydedin.

**Gezgin ve aktarımlar.** Klasörü ağaçta genişletmek için bir kez, içine girmek için iki kez tıklayın. Dosya veya klasör seçiliyken **F2** ile adını değiştirebilir, **Delete** ile silme onayını açabilirsiniz. Bu işlemler salt okunur hesaplarda devre dışıdır. Araç simgelerinin açıklamalarını görmek için üzerlerinde bekleyin. **Aktarımlar** başlığına tıklayarak paneli genişletin ve üst kenarından sürükleyerek boyutunu ayarlayın. Paneli daraltırsanız aktarımlar sürer. Paneli kapatırsanız bağlantı kesilir ve bekleyen işler iptal edilir. **Görünüm → Aktarımlar** seçilene kadar uygulamayı yeniden başlattığınızda da kapalı kalır. Bağlantı hatalarında açılan pencereden yeniden deneyebilir veya bağlantı ayarlarını düzenleyebilirsiniz.

**Klasörler.** Klasöre sağ tıklayıp **İndir** seçeneğini kullanın. Bilgisayarınızda hedef olarak bir üst klasörü seçin. Uygulama aynı adla yeni bir klasör oluşturur ve boş alt klasörleri de korur. Hedefte aynı adlı bir klasör varsa işlem durur. Silmeyi onaylarsanız gizli dosyalar dahil tüm içerik kalıcı olarak silinir. Toplu işlemi iptal etmek tamamlanan adımları geri almaz. Kaydetme sırasında yükleme onayını iptal ederseniz açık klasörler korunur.

**Aktarım hızı.** Hesabın **Gelişmiş ayarlar → Eşzamanlı aktarım** bölümünden çok dosyalı işlemler için 1–8 bağlantı seçebilirsiniz. Varsayılan değer 3’tür. Sunucu ek bağlantıları reddederse diğer bağlantılar çalışmaya devam eder. Bu ayar tek dosyayı parçalara bölmez. Hız sunucuya ve ağınıza bağlıdır.

**Bağlantıyı açma.** Kurulu ve taşınabilir sürümlerde kayıtlı hesaplar Windows oturumunuzla korunur. Ana parola gerekmez. Yeni bağlantılarda **Parolayı hatırla** varsayılan olarak açıktır. Bağlanmak için FTP/SFTP sekmesinde hesabınıza tıklayın. Uygulama açıldığında otomatik bağlanmak için **Gelişmiş ayarlar → Başlangıçta bağlan** seçeneğini açın ve hesabı sol panelde görünür tutun. Pencereleri başlıklarından sürükleyebilir, başlığa çift tıklayarak ortalayabilirsiniz. Düz FTP parolayı ve içeriği açık gönderir. Mümkünse SFTP veya FTPS seçin.

**FTP/SFTP → Metin olarak düzenle.** Her hesap için aşağıdaki gibi bir TOML bloğu yapıştırın. Güncel bir düz metin `.npvault` dışa aktarma dosyasının tüm içeriğini de düzenleyicideki metnin yerine yapıştırabilirsiniz. Kaydetmeden önce değişiklikleri önizleyin. Aynı adlı hesaplar güncellenir, metinde bulunmayan hesaplar korunur. Parolalar varsayılan olarak gizlidir. Parolaları dahil ederseniz veya `password` alanı eklerseniz kopyalanan metinde açıkça görünürler.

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
| Ctrl+W | Close the active tab and exit on the last tab after any save prompt | Etkin sekmeyi kapat, son sekmede kaydetme sorusundan sonra çık |

## Markdown, logs and everyday text

| Task | How it works |
| --- | --- |
| Write a README | Switch between formatted editing, raw Markdown, split view and preview with **Ctrl+Enter**. Edit tables as grids, tick tasks and draw Mermaid diagrams. |
| Share notes | Copy formatted text into Word or email, print, or export to PDF. PDF and Mermaid use Edge or Chrome in the background. |
| Find a file | Press **Ctrl+P** to compare matching names and paths. Right-click a tab or recent file to reveal it in Explorer. |
| Organize work | Click the vertical **Folders**, **Recent files** and **Drafts** tabs. Pin a panel, hide it in View or reopen one of the last 50 files. |
| Keep a draft | Double-click an untitled tab’s name. Named drafts live under `%TEMP%\NotepadDot\Drafts`. Use **Save as** for permanent copies. |
| Work in a terminal | **Ctrl+"** toggles CMD in the document folder. An existing Clink autorun configuration is honored. Hiding the panel keeps the session running. |
| Edit Windows files | Register text formats during setup, then confirm defaults in Windows Settings. Right-click BAT, CMD or REG files and choose **Edit with Notepad.** |
| Customize the editor | Remap shortcuts, switch themes, toggle word wrap with **Alt+Z** or enter focus mode with **F11**. |

## Türkçe

**Notepad.**, Windows 10 ve 11 için ücretsiz ve açık kaynaklı bir metin, Markdown ve büyük dosya düzenleyicisidir. [Kurulum dosyasını veya taşınabilir ZIP paketini indirin](https://github.com/murathalacoglu-eng/notepad-dot/releases/latest). ZIP kullanıyorsanız klasöre çıkarıp `NotepadDot.exe` dosyasını açın.

- **Büyük log dosyaları** · 8 MiB ve üzerindeki dosyalar 32 KiB’lık bölümler hâlinde açılır. Kaydırıcıyla istediğiniz yere gidin, **Bölümü düzenle**’yi seçin ve **Ctrl+S** ile kaydedin. Kayıt sırasında aynı klasörde dosyanın tamamı kadar boş yer gerekir. Bu modda yazdırma ve PDF dışa aktarma kapalıdır.
- **Notlar ve Markdown** · **Ctrl+Enter** ile düzenleme, ham metin, bölünmüş görünüm ve önizleme arasında geçin. Tablo, görev listesi ve Mermaid diyagramları ekleyin. PDF ve diyagramlar Edge veya Chrome kullanır.
- **Dosyalar ve taslaklar** · **Ctrl+P** ile dosya adına göre arayın ve yolunu görün. Soldaki panellerden klasörlere, son 50 dosyaya ve taslaklara ulaşın. Adsız sekmenin adına çift tıklayarak taslağı adlandırın. Geçici dosyalar silinebildiğinden kalıcı belgeleri **Farklı kaydet** ile saklayın.
- **Windows ile kullanım** · Kurulumdan sonra Windows’un **Varsayılan uygulamalar** ekranında istediğiniz uzantıları seçin. BAT, CMD ve REG dosyalarında sağ tık menüsündeki düzenleme komutunu kullanın. **Ctrl+"** etkin klasörde CMD’yi açıp gizler.
- **Kişiselleştirme** · **Ayarlar → Klavye kısayolları** bölümünde komutu arayıp tuşlarını değiştirin. **Alt+Z** satır kaydırmayı açar. **Ayarlar → Dil** ile Windows dilini izleyin veya istediğiniz dili seçin.

## Languages · Diller

Settings → Language follows Windows by default. Choose a language manually to keep it across restarts.

Türkçe · English · Deutsch · Español · Français · Português · Русский · 简体中文 · 日本語 · हिन्दी · العربية · Bahasa Indonesia

## Editing details

Windows spell check provides suggestions, dictionary additions and ignore actions. Lists continue on Enter. Pasted images are saved and linked. Format document respects `.editorconfig`. The editor preserves CRLF or LF, reloads external changes and asks before replacing unsaved edits. Tabs can be restored on the next launch.

Choose Light, Dark, Paper or Neon, or follow Windows. Use **Settings → Keyboard shortcuts** to search for a command, assign a different key or restore its default. **Ctrl+B** toggles bold in the editor.

## Keyboard shortcuts

| Shortcut | Action | Shortcut | Action |
|-|-|-|-|
| Ctrl+N, Ctrl+T | New tab | Ctrl+F | Find |
| Ctrl+O | Open | Ctrl+H | Replace |
| Alt+Z | Toggle word wrap | Ctrl+" | Toggle CMD |
| Ctrl+P | Quick open | F3, Shift+F3 | Find next, previous |
| Ctrl+S | Save | Ctrl+G | Go to line |
| Ctrl+Shift+S | Save as | F5 | Insert time and date |
| Ctrl+Alt+S | Save all | Ctrl+Alt+F | Format document |
| Ctrl+W | Close tab | Ctrl+Enter | Next mode |
| Ctrl+Tab, Ctrl+Shift+Tab | Next, previous tab | Ctrl+Shift+T | Outline panel |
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
automatically):

```text
cargo build --release -p rustdown-app
```

This makes `target\release\NotepadDot.exe` and `notepaddot_preview.dll`.
`installer\package.ps1 -SourceDir target\release` builds the installer and the portable zip
(it needs [Inno Setup 6](https://jrsoftware.org/isinfo.php)).

## License

[MIT License and copyright notices](LICENSE) · [Third-party components](THIRD-PARTY-NOTICES.md)
