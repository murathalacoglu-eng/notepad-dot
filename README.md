# Notepad.

**[Download for Windows · Windows için indir](https://github.com/murathalacoglu-eng/notepad-dot/releases/latest)**

A lightweight Markdown editor for Windows 10 and 11 (x64). Use the installer or unzip the portable package and run **NotepadDot.exe**.

Windows 10 ve 11 (64 bit) için Markdown düzenleyicisi. Kurulum dosyasını çalıştırın veya taşınabilir ZIP paketini çıkarıp **NotepadDot.exe** dosyasını açın.

**[Source · Kaynak kod](https://github.com/murathalacoglu-eng/notepad-dot/) · [Report a problem · Sorun bildir](https://github.com/murathalacoglu-eng/notepad-dot/issues)**

## Language · Dil

Use **Settings → Language** to follow Windows or choose a language. The selection is remembered. Unsupported Windows display languages default to English.

**Ayarlar → Dil** menüsünden Windows dilini izleyebilir veya bir dil seçebilirsiniz. Tercihiniz kaydedilir. Desteklenmeyen Windows dillerinde uygulama İngilizce açılır.

Türkçe · English · Deutsch · Español · Français · Português · Русский · 简体中文 · 日本語 · हिन्दी · العربية · Bahasa Indonesia

## Using Notepad. · Kullanım

- **Ctrl+P** shows the full path below each matching file name. Hover over a long path to read it in full.
- Files of 8 MiB or more open in 32 KiB sections. Use the slider, go to a page and choose **Edit section → Save** (Ctrl+S). Each save streams a new copy in the same folder, so allow free space for the entire file. Use **Ctrl+F** to search the entire file, then Enter or F3 for the next result and Shift+F3 for the previous one. Printing and PDF export are unavailable in this mode.
- **Ctrl+W** closes the active tab and exits on the last tab after any save prompt.
- Select text and press **Ctrl+F2** or **Ctrl+Shift+L** to edit all matching occurrences. Hold **Shift** and press **←/→** to adjust every selection. Task list uses **Alt+Shift+L**. **Alt+Shift+I** adds a cursor at each selected line end. **Alt+click** adds or removes a cursor. Press Esc to exit. In a large file, these edits affect only the section you are editing.
- In setup, enable file registration and select Notepad. for your preferred extensions in Windows Default apps. Right-click BAT, CMD or REG files and choose **Edit with Notepad.** to open as text. On Windows 11 you may need **Show more options**.
- Right-click a saved tab or an entry in **Recent files** and choose **Reveal in File Explorer** to select that file in its folder.
- **Folder tree**, **Recent files** and **Drafts** are vertical tabs on the left. Choose which tabs to show in **View → Sidebar tabs**. Drafts lists every file in the draft folder, most recently modified first. Click a tab to show or hide its pane. Pin it to keep it open. Recent files keeps the last 50 opened or saved files, newest first. Clearing the list leaves your files on disk.
- **Ctrl+B** toggles bold in the focused editor. If another application intercepts it, you can reassign Bold in Settings.
- **Ctrl + "** opens CMD below the document in its folder. An unsaved tab uses the Explorer folder or your home folder. Press the shortcut again to hide CMD without ending the session. The × button ends it. New sessions use the standard Windows CMD startup configuration, including Clink when registered for automatic startup. Open the panel in another folder for a separate session. New sessions run cls once.
- **Settings → Keyboard shortcuts** lets you search for a command or shortcut. Click a binding and press the new keys. Esc cancels recording. The reset arrow restores one binding. Locked editor shortcuts are shown for reference.
- **Double-click the title of an untitled tab** and press Enter to name a draft. It is saved under **%TEMP%\NotepadDot\Drafts**. Existing files are never replaced when naming a draft. Windows can clear temporary files, so use Save as for anything you want to keep.

- **Alt+Z** satır kaydırmayı açar veya kapatır. Kısayolu Ayarlar → Klavye kısayolları bölümünden değiştirebilirsiniz.
- **Ctrl+P** sonuçlarında dosya adının altında küçük yazıyla dosya yolu gösterilir. Uzun bir yolun tamamını görmek için üzerine gelin.
- 8 MiB ve üzerindeki dosyalar 32 KiB bölümler halinde açılır. Kaydırıcıyla istediğiniz bölüme geçin, **Bölümü düzenle** düğmesine basın ve **Ctrl+S** ile kaydedin. Her kayıtta aynı klasörde geçici bir kopya oluşturulduğundan diskte dosya boyutu kadar boş alan gerekir. **Ctrl+F** ile tüm dosyada arama yapın. Enter veya F3 sonraki, Shift+F3 önceki eşleşmeyi gösterir. Bu modda yazdırma ve PDF aktarımı kapalıdır.
- **Ctrl+W** etkin sekmeyi kapatır. Son sekmede kaydedilmemiş değişiklikleri sorup pencereden çıkar.
- Bir metni seçip **Ctrl+F2** veya **Ctrl+Shift+L** ile tüm eşleşmeleri birlikte düzenleyin. **Shift+←/→** ile her imleçte seçimi genişletin veya daraltın. Görev listesi için **Alt+Shift+L** kullanın. **Alt+Shift+I** seçili satırların sonuna imleç ekler. **Alt+tıklama** ile imleç ekleyip kaldırabilirsiniz. Esc tek imlece döner. Büyük dosyalarda çoklu imleç düzenlediğiniz bölümde çalışır.
- Kurulumda dosya türlerini kaydetmeyi seçin. Windows Varsayılan uygulamalar sayfasında .txt, .log, .ini, .env, .md ve istediğiniz diğer uzantılar için Notepad. seçin. BAT, CMD veya REG dosyalarına sağ tıklayıp **Notepad. ile düzenle** seçeneğini kullanın. Windows 11’de önce **Daha fazla seçenek göster** gerekebilir.
- Dosya sekmesine veya **Son dosyalar** listesindeki bir dosyaya sağ tıklayıp **Klasörde göster** seçeneğiyle dosyayı Windows Gezgini’nde seçili açabilirsiniz.
- **Görünüm → Sol panel sekmeleri** menüsünden **Klasörler**, **Son dosyalar** ve **Taslaklar** sekmelerini ayrı ayrı gösterebilir veya gizleyebilirsiniz. Taslaklar, taslak klasöründeki tüm dosyaları son değişiklik tarihine göre sıralar. Soldaki sekmelere tıklayarak panelleri açıp kapatabilirsiniz. Paneli açık tutmak için iğneye tıklayın. Son dosyalarda açtığınız veya kaydettiğiniz son 50 dosya en yeniden eskiye sıralanır. Listeyi temizlemek dosyaları silmez.
- **Ctrl+B** metin alanında seçili yazıyı kalın yapar veya kalınlığı kaldırır. Başka bir uygulama bu kısayolu yakalarsa Ayarlar menüsünde Kalın komutuna farklı bir kısayol atayabilirsiniz.
- **Ctrl + "** etkin dosyanın klasöründe CMD açar. Adsız sekmede Explorer klasörü veya kullanıcı klasörü kullanılır. Aynı kısayol paneli gizler, × oturumu sonlandırır. Yeni oturumlar Windows CMD başlangıç ayarlarını kullanır. Otomatik başlatmaya kayıtlı Clink ilk açılışta yüklenir. Yeni oturumlarda cls bir kez çalışır.
- **Ayarlar → Klavye kısayolları** ekranında komut adını ya da tuşları arayın. Kısayola tıklayıp yeni tuşlara basın. Esc ile iptal edebilir, sıfırlama okuyla eski atamaya dönebilirsiniz. Kilitli düzenleyici kısayolları bilgi amaçlı gösterilir.
- **Adsız sekmenin başlık yazısına çift tıklayın**, adını yazıp Enter’a basın. Taslak **%TEMP%\NotepadDot\Drafts** altında otomatik kaydedilir. Windows geçici dosyaları temizleyebileceği için kalıcı belgelerde Farklı kaydet’i kullanın.

## Features

**Write**

- **Formatted editing.** Headings, bold, links, lists, quotes and code look like the preview while you type; the Markdown marks show only on the line you are editing.
- **Tables as a grid.** Columns line up; right-click to insert or delete rows and columns, Tab moves between cells.
- **Mermaid diagrams.** Flowcharts and other diagrams are drawn in the editor and the preview.
- **Spell check** with Windows' own checker: wavy underlines, suggestions on right-click, Add to dictionary.
- **Lists continue themselves**, task boxes tick with a click, and a pasted image is saved as a file and linked.
- **Formatting toolbar and shortcuts** for bold, italic, links, lists, tables, code and more.
- **Find and replace**, Go to line, and Format document (honours `.editorconfig`).

**Read and share**

- **Four modes:** Edit (formatted), Raw (plain text, like Notepad), Split (raw text next to the preview) and Preview. Ctrl+Enter switches. Each tab keeps its own mode; new files open in the mode you used last, or the one set in Settings → *New files open in*.
- **Outline panel** of the headings, a **folder panel** with a pin button, and **Quick open** (Ctrl+P). Unpin the folder panel to let it collapse when the pointer leaves. Hover over the left strip to reopen it.
- **Print** and **Save as PDF**, diagrams included.
- **Copy as formatted text** to paste into email or Word with the formatting kept.

**Fits into Windows**

- **Tabs**, restored on the next start, and one window that files open into.
- **Light, Dark, Paper and Neon themes**, or follow Windows.
- **File Explorer preview pane:** see `.md` files formatted without opening them (installer only).
- **Open `.md` files with Notepad.** from Explorer, and Recent files in the File menu.
- **Changed elsewhere?** A file changed by another program reloads; with unsaved edits, Notepad. asks first.
- **Line endings kept** (CRLF or LF, as the file has them), word wrap, zoom, focus mode and a status bar.

## Download

Get the latest version from the [Releases page](https://github.com/murathalacoglu-eng/notepad-dot/releases/latest). Windows 10 or 11, 64-bit.

| | Installer | Portable |
|-|-|-|
| File | `NotepadDot-<version>-setup.exe` | `NotepadDot-<version>-portable.zip` |
| Install | Per user, no administrator rights | Unzip anywhere and run `NotepadDot.exe` |
| Start menu, uninstall | Yes | No |
| Text file associations | Register during setup, then confirm in Windows Default apps | Settings → *Make Notepad. the default text editor…* |
| Explorer preview pane | A tick in the installer | No |
| Settings kept in | Your user profile | A `data` folder next to the exe |

The downloads are not code-signed yet, so Windows SmartScreen may warn the first time: choose
**More info → Run anyway**. Each release lists SHA-256 checksums.

Save as PDF and Mermaid diagrams use Microsoft Edge or, if it is absent, Google Chrome in the background with a separate profile. If neither is installed, use Print and select Microsoft Print to PDF.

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
| Ctrl+Shift+U, O, L | Bullet, numbered, task list | Ctrl+Shift+C | Copy as formatted text |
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
