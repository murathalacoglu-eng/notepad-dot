export const languages=[
  ['English','en','English','İngilizce'],['Turkish','tr','Türkçe','Türkçe'],
  ['German','de','Deutsch','Almanca'],['Spanish','es','Español','İspanyolca'],
  ['French','fr','Français','Fransızca'],['Portuguese','pt','Português','Portekizce'],
  ['Russian','ru','Русский','Rusça'],['Chinese','zh-Hans','简体中文','Basitleştirilmiş Çince'],
  ['Japanese','ja','日本語','Japonca'],['Hindi','hi','हिन्दी','Hintçe'],
  ['Arabic','ar','العربية','Arapça'],['Indonesian','id','Bahasa Indonesia','Endonezce']
]
const win='<svg class="ico" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true"><path d="M1 1h8.4v8.4H1zM10.6 1H19v8.4h-8.4zM1 10.6h8.4V19H1zM10.6 10.6H19V19h-8.4z"/></svg>'
export function faq(t){
  return [
    [t('Notepad Dot ücretsiz mi?','Is Notepad Dot free?'),t('Evet. Como Teknoloji’nin Notepad. editörü açık kaynaklıdır. MIT lisansı kapsamında kişisel ve ticari işlerde ücretsiz kullanabilirsiniz.','Yes. Notepad. from Como Teknoloji is open source and free for personal and commercial work under the MIT license.')],
    [t('Hangi Windows sürümleri destekleniyor?','Which versions of Windows are supported?'),t('Windows 10 ve 11’in 64 bit sürümlerini kullanın. Windows 7, Server 2008 R2, macOS ve Linux için desteklenen bir paket yok.','Use the x64 editions of Windows 10 or 11. Windows 7, Server 2008 R2, macOS and Linux have no supported release.')],
    [t('1 GB günlük dosyasını düzenleyebilir miyim?','Can I edit a 1 GB log file?'),t('Evet. 8 MiB ve üzerindeki dosyalar 32 KiB bölümlerle açılır. Dosyanın tamamında arama yapabilir ve seçtiğiniz bölümü düzenleyebilirsiniz. Kaydetmek için diskte bir tam kopyalık boş alan bırakın.','Yes. Files of 8 MiB and above open in 32 KiB sections. Search the entire file and edit one section at a time. Leave space for one full copy on disk when saving.')],
    [t('Türkçe ve İngilizce yazım denetimi birlikte çalışır mı?','Can I check English and Turkish spelling together?'),t('Görünüm → Yazım denetimi dilleri menüsünden iki dili seçin. Türkçe ve İngilizce sözlükleri çevrimdışı çalışır. Yazım denetimi kod dosyalarında ve 512 KiB üzerindeki belgelerde kapanır.','Choose both languages in View → Spelling languages. Both dictionaries work offline. Spell checking is disabled for code and documents over 512 KiB.')],
    [t('Klasörde dosya adını nasıl ararım?','How do I find a file by name?'),t('Ctrl+Shift+F ile Klasörler panelindeki kutuya geçin. Dosya adının bir bölümünü yazın. Açmak için dosya adına veya yoluna tıklayın.','Press Ctrl+Shift+F in a local folder and type part of the file name. Click the name or its containing folder path to open the file.')],
    [t('Dosyalarım bir sunucuya gönderiliyor mu?','Where do my files go?'),t('Yerel dosyaları çevrimdışı düzenleyebilirsiniz. Klasör yüklerken varsayılan seçenek Bir kez yükle olur. Yerel klasörle eşleştir seçeneğini açarsanız Notepad. çalışırken yerel kayıtlar seçtiğiniz sunucudaki dosyaların üzerine yazılır. FTP veriyi ve parolayı açık gönderir. Mümkünse SFTP veya FTPS seçin.','You can edit files offline. Folder uploads default to Upload once. If you choose Link local folder, later saves overwrite the matching files on your server while Notepad. is open. FTP sends data and passwords in clear text. Prefer SFTP or FTPS when available.')],
    [t('Tabloda düzenlediğim değer ne zaman kaydedilir?','When does a table edit take effect?'),t('Mevcut bir kayıtta düzenlenebilir hücreden çıkınca değişen alan otomatik kaydedilir. Yeni satırlar, silme, toplu yapıştırma ve yapı değişiklikleri için önce onayınız istenir.','When you leave an editable cell in an existing row, the changed field saves automatically. Inserts, deletes, bulk pastes and schema edits require review.')],
    [t('Site parolalarımı nasıl yedeklerim?','How do I back up website logins?'),t('Tarayıcıda siteyi açın ve adres çubuğundaki anahtarla girişi kaydedin. Şifreli uygulama yedeği bu girişleri içerir. Düz metin bağlantı listesinde görünmezler. Yalnız WebView2 içinde kayıtlı parolalar ve çerezler yerel kalır.','Open the site in the browser and save the login with the key icon. Encrypted application backups include these logins. Plain text connection exports omit them. WebView2-only passwords and cookies stay local.')],
    [t('PDF çıktısı için Edge gerekli mi?','Do I need Edge for PDF export?'),t('Edge veya Chrome kuruluysa normal belgeleri PDF olarak kaydedebilir ve Mermaid diyagramlarını görüntüleyebilirsiniz. Büyük dosya modunda PDF çıktısı kapalıdır.','Either Edge or Chrome can export regular documents to PDF and render Mermaid diagrams. PDF export is disabled in large file mode.')]
  ]
}
function demo(t,icon) {
  const files=[['app.js','JS','JavaScript'],['README.md','MD','Markdown'],['server.log','LOG','Log']]
  const content=[
    [
      '<em>const</em> <b>editor</b> = {',
      '  name: <i>"Notepad."</i>,',
      '  platform: <i>"Windows x64"</i>,',
      '  languages: <u>12</u>,',
      '  openSource: <em>true</em>',
      '};','',
      '<em>function</em> <strong>greet</strong>(<b>name</b>) {',
      '  <em>return</em> <i>"'+t('Merhaba','Hello')+', "</i> + name;',
      '}','',
      '<b>console</b>.<strong>log</strong>(<strong>greet</strong>(editor.name));'
    ],
    ['<strong># Notepad.</strong>','',t('Bugünkü notlar','Notes for today'),'','<strong>## '+t('Yapılacaklar','Tasks')+'</strong>','- [x] '+t('Günlükleri incele','Review logs'),'- [x] '+t('Kodu düzenle','Edit code'),'- [ ] '+t('PDF olarak paylaş','Share as PDF'),'','<strong>## '+t('Kısayol','Shortcut')+'</strong>','<i>Ctrl+Enter</i> · '+t('Görünümü değiştir','Switch view')],
    ['<i>09:41:00  INFO</i>   server started','<i>09:41:02  INFO</i>   GET /index.html','<u>09:41:04  WARN</u>   cache miss','<i>09:41:05  INFO</i>   GET /style.css','<i>09:41:06  INFO</i>   GET /app.js','<em>09:41:09  ERROR</em>  request timeout','<u>09:41:10  WARN</u>   retry 1/3','<i>09:41:11  INFO</i>   connected','<i>09:41:12  INFO</i>   GET /assets/','<i>09:41:15  INFO</i>   status 200','<i>09:41:18  INFO</i>   sync complete']
  ]
  return `<figure><div class="editor">
    <div class="tabs"><img src="/notepad-dot/icon.png" alt="" width="23" height="23">
    ${files.map(([name,ext,type],i)=>`<button data-file="${i}" data-type="${type}" aria-pressed="${i===0}"><span>${ext}</span>${name}</button>`).join('')}
    <span class="controls">${icon('minus')}${icon('square')}${icon('x')}</span></div>
    <div class="code">${content.map((lines,j)=>`<div id="sample-${j}" ${j?'hidden':''}>${lines.map((line,i)=>{
      const fold=j===0&&(i===0||i===7)
      return `<div class="line"><span>${j===2?9382+i:i+1}</span>${fold?`<button aria-label="${t('Kod bloğunu aç veya kapat','Toggle code block')} ${i+1}" aria-expanded="true" data-length="${i?1:4}">${icon('chevron-down')}</button>`:''}<code>${line}</code></div>`
    }).join('')}</div>`).join('')}</div>
    <div class="status">${icon('braces')}<span id="syntax">JavaScript</span><span>UTF-8</span><span>CRLF</span><span>100%</span></div>
  </div><figcaption>${icon('mouse-pointer-click')}${t('Etkileşimli örnek · Sekmeleri ve kod oklarını deneyin.','Interactive sample · Try the tabs and folding arrows.')}</figcaption></figure>`
}
function waves(){
  return `<svg class="waves" viewBox="0 0 1600 660" preserveAspectRatio="none" fill="none" aria-hidden="true">${Array.from({length:44},(_,i)=>`<path d="M-90 ${585+i*3} C 380 ${820-i*5} 535 ${506+i*6} 835 ${478+i*3} S 1310 ${600-i*10} 1700 ${365-i*9}"/>`).join('')}</svg>`
}
export function renderHome({t,home,guide,download,repo,v,exe,zip,profiles,icon}){
  const features=[
    ['scan','desktop-tools',t('Ekran görüntüsü ve OCR','Screen capture and OCR'),t('Shift+F2 ile alan seçin, üzerine çizin ve tam boyutta kopyalayın. Alt+T ile ekrandaki metni alın.','Press Shift+F2 to select, annotate and copy an area at full resolution. Use Alt+T to extract text.')],
    ['calendar-clock','tasks',t('Yedekler, Git ve CMD','Backups, Git and CMD'),t('Veritabanlarını zamanlayarak yedekleyin. Git projelerini güncelleyin, CMD çıktısını inceleyin.','Schedule database backups, update Git projects and review Windows command output.')],
    ['notebook-pen','notes',t('Notlar ve taşıma','Notes and migration'),t('Notlarınızı yerel Markdown dosyalarında tutun. Ayarlarınızı şifreli bir yedekle başka bilgisayara taşıyın.','Keep local Markdown notes and move settings to another PC with an encrypted backup.')],
    ['database','database',t('Veritabanı yönetimi','Database workspace'),t('SQLite dosyalarını açın, MySQL, MariaDB ve PostgreSQL sunucularına bağlanın. SQL çalıştırın ve tablo verilerini düzenleyin.','Open SQLite files or connect to MySQL, MariaDB and PostgreSQL. Run SQL and edit table data.')],
    ['network','network',t('Yerel ağ envanteri','Local network inventory'),t('Cihazları kuruma göre ayırın. Yazıcıları veya bilgisayarları süzün, bakım notu ekleyin ve son değişiklikleri görün.','Organize devices by site. Filter printers or computers, add maintenance notes and review recent changes.')],
    ['copy','connections',t('Bağlantı bilgilerini kopyalayın','Copy connection details'),t('Adres, kullanıcı adı ve kayıtlı parola için ayrı kopyalama düğmelerini kullanın. SSH paneli pencereyi geri açtığınızda boyutunu korur.','Copy a host, username or saved password separately. SSH keeps its panel height when you restore the window.')],
    ['layout-grid','quick-access',t('Hızlı Erişim','Quick Access'),t('Alt+Space ile aramaya geçin. Programları ve klasörleri gruplayın. Türe göre süzün, birden fazla kısayolu seçip birlikte taşıyın.','Press Alt+Space to search grouped apps and folders. Filter by type and move multiple shortcuts together.')],
    ['monitor','remote-desktop',t('RDP, VNC ve tarayıcı','RDP, VNC and browser'),t('Uzak masaüstlerini ayrı pencerelerde, web panellerini sekmelerde açın. VNC üst çubuğundan ekranı seçin ve metin aktarın.','Open remote desktops in separate windows and web consoles in tabs. Select a monitor and transfer text from the VNC toolbar.')],
    ['palette','appearance',t('Renkler ve hizalama','Colors and alignment'),t('Seçili metni vurgulayın veya yalnızca kendi panelinizin renklerini değiştirin.','Highlight a selection, align paragraphs or customize your panel colors without changing the document.')],
    ['braces','code',t('Kod düzenleme','Code editing'),t('PHP’de file_ yazıp Tab ile işlevi tamamlayın. Alt+F6 ile kodu biçimlendirin, F12 ile tanıma gidin.','Type file_ in PHP and press Tab to complete a function offline. Format code with Alt+F6 and jump to definitions with F12.')],
    ['folder-search','folder-search',t('Klasörde dosya bul','Find files by name'),t('Ctrl+Shift+F ile alt klasörlerde dosya adı arayın. Aynı adlı dosyaları altlarında görünen klasör yollarıyla ayırt edin.','Press Ctrl+Shift+F to search file names in subfolders. Each result shows its folder path.')],
    ['file-search','large',t('Büyük dosyalar','Large files'),t('1 GB günlükte bir hata arayın. Yalnızca ilgili bölümü açıp düzeltin ve Ctrl+S ile dosyaya kaydedin.','Search a 1 GB log for an error. Edit just the section you need and save the file with Ctrl+S.')],
    ['text-cursor-input','text',t('Çoklu imleç','Multiple cursors'),t('Ctrl+Shift+L ile eşleşmeleri seçin. Tümünü birlikte değiştirin. Geri aldığınızda seçimleriniz de geri gelir.','Press Ctrl+Shift+L to select matches. Replace them together. Undo restores your selections too.')],
    ['folder-sync','transfer',t('FTP, FTPS ve SFTP','FTP, FTPS and SFTP'),t('Klasörü bir kez yükleyin veya eşleştirip sonraki kayıtları otomatik gönderin. Yerel klasöre tıklayarak sunucudaki karşılığını açın.','Upload a folder once or link it to upload future saves automatically. Click a linked local folder to open its remote counterpart.')],
    ['terminal','ssh',t('SSH ve CMD terminali','SSH and CMD terminals'),t('SSH oturumları arasında geçiş yapın. CMD’ye sağ tıkla birden fazla komut yapıştırın ve çalıştırmadan önce satırları inceleyin.','Switch between SSH sessions. Right-click to paste several commands into CMD and review the lines before running them.')],
    ['panels-top-left','markdown',t('Markdown ve PDF','Markdown and PDF'),t('Düzenlerken önizlemeyi yan yana görün. Tablolar, görev listeleri ve Mermaid diyagramları ekleyin, PDF olarak paylaşın.','Preview side by side as you write. Add tables, checklists and Mermaid diagrams, then share a PDF.')],
    ['languages','encoding',t('Karakter kodlamaları','Character encodings'),t('Türkçe karakterleri önizleyin. Windows-1254 ve Latin-5 dahil 46 seçenek arasından dosyayı yeniden açın veya dönüştürün.','Preview characters before converting. Reopen or convert files using 46 encoding choices, including Latin-5 and Windows-1254.')],
    ['spell-check','text',t('İki dilde yazım denetimi','Bilingual spell check'),t('Türkçe ve İngilizce yazdığınız bir metni iki çevrimdışı sözlükle aynı anda kontrol edin.','Check English and Turkish within the same document using two offline dictionaries.')],
    ['panels-left-bottom','files',t('Klasörler ve taslaklar','Folders and drafts'),t('Sekmeye çift tıklayarak dosyayı sol panelde bulun. Taslaklara ad verin, Ctrl+Shift+T ile kapattığınız sekmeyi açın.','Double-click a tab to locate its file in the sidebar. Name drafts and reopen a closed tab with Ctrl+Shift+T.')],
    ['keyboard','shortcuts',t('Kısayol rehberi','Shortcut browser'),t('F1 ile tuşa veya komut adına göre arayın. Değiştirdiğiniz kısayolları görün ve tuş atanmamış komutlara kısayol ekleyin.','Press F1 to search by key or command. Review your changes and assign keys to commands that have no shortcut.')],
    ['play','media',t('Ses ve video','Audio and video'),t('Yerel veya uzak MP3 ve MP4 dosyalarını Windows’ta seçtiğiniz oynatıcıyla açın. Uzak resimleri ve PDF’leri sekmede inceleyin.','Play local or remote MP3 and MP4 files in your default Windows player. Preview remote images and PDFs in tabs.')]
  ]
  return `<section class="hero">${waves()}<div class="wrap intro">
    <div><a class="version" href="${repo}/releases/tag/v${v}"><span></span>v${v} ${t('yayında','available')} ${icon('chevron-right')}</a>
    <h1>${t('Kod, metin ve <br>büyük dosyalar.<br><em>Tek editör.</em>','Code, text and <br>large files.<br><em>One editor.</em>')}</h1>
    <p>${t('Notepad Dot, Como Teknoloji’nin ücretsiz ve açık kaynaklı Windows editörüdür. Kod yazın, SQL tablolarını düzenleyin ve SSH ile sunucunuza aynı pencereden bağlanın.','Notepad Dot is a free, open-source Windows editor from Como Teknoloji. Write code, edit database tables and connect to your server over SSH in one window.')}</p>
    <div class="actions"><a class="btn" href="${exe.url}">${win}${t('Windows için indir','Download for Windows')}</a><a class="btn outline" href="${zip.url}">${icon('file-archive')}${t('Taşınabilir ZIP','Portable ZIP')}</a></div>
    <div class="meta">Windows 10 / 11 · x64 <span>·</span> <a href="${download}">${t('Kurulum ve doğrulama','Setup and verification')} ${icon('arrow-up-right')}</a></div></div>
    ${demo(t,icon)}</div></section>
  <section class="facts"><div class="wrap">${[
    ['languages',languages.length,t('Arayüz dili','Interface languages')],['code-xml',profiles.length,t('Kod ve yapılandırma profili','Code and config profiles')],['file-text','1 GB',t('Test edilen dosya boyutu','Tested file size')],['binary','46',t('Kodlama seçeneği','Encoding choices')]
  ].map(([symbol,n,label])=>`<div>${icon(symbol)}<div><b>${n}</b><span>${label}</span></div></div>`).join('')}</div></section>
  <section class="wrap db-preview" aria-labelledby="db-title">
    <div><small>${icon('database')} DB · SQLite / MySQL / MariaDB / PostgreSQL</small>
    <h2 id="db-title">${t('Bir hücreyi değiştirin.','Edit a single cell.')}</h2>
    <p>${t('Örnek tablodaki stok miktarını değiştirip Enter’a basın. Uygulamada da mevcut bir kayıttaki hücreden çıkınca yalnızca o alan kaydedilir. Tablo yapısındaki değişiklikleri önce inceleyebilirsiniz.','Change a stock quantity in the sample and press Enter. In Notepad., leaving a cell in an existing record saves just the edited field. You can review schema changes before applying them.')}</p>
    <a class="link" href="${guide}#database">${t('İlk SQLite tablonuzu açın','Open your first SQLite table')} ${icon('arrow-right')}</a></div>
    <div class="db-sample"><div>${icon('table-2')} ${t('ürünler','products')} <button type="button" id="reset-stock">${icon('rotate-ccw')} ${t('Sıfırla','Reset')}</button></div>
    <table aria-label="${t('Örnek stok tablosu','Sample stock table')}"><thead><tr><th scope="col">id<span>INT</span></th><th scope="col">${t('ürün','product')}<span>VARCHAR</span></th><th scope="col">${t('stok','stock')} ${icon('pencil')}<span>INT</span></th></tr></thead>
    <tbody>${[[t('Defter','Notebook'),18],[t('Kalem','Pencil'),42],[t('Silgi','Eraser'),24]].map(([name,n],i)=>`<tr><td>${101+i}</td><th scope="row">${name}</th><td><input type="text" inputmode="numeric" autocomplete="off" maxlength="5" aria-label="${name} · ${t('stok','stock')}" value="${n}"></td></tr>`).join('')}</tbody></table>
    <output aria-live="polite">${t('Deneme alanı · Değerler yalnızca bu sayfada değişir.','Demo · Values change only on this page.')}</output></div></section>
  <section class="wrap space" id="features"><small>${t('Özellikler','Features')}</small>
  <h2>${t('Notepad. ile neler yapabilirsiniz?','What can you do with Notepad Dot?')}</h2>
  <div class="cards">${features.map(([symbol,id,title,desc])=>`<a href="${guide}#${id}">${icon(symbol)}<h3>${title}${icon('arrow-up-right')}</h3><p>${desc}</p></a>`).join('')}</div></section>
  <section id="languages" class="tint"><div class="wrap space"><small>${t('Dil desteği','Language support')}</small>
  <h2>${t('12 dilde kullanın.','Available in 12 languages.')}</h2>
  <p>${t('Notepad. açılışta Windows dilini izler. Dili kendiniz seçmek için <b>Ayarlar → Dil</b> menüsünü açın.','Notepad. follows your Windows language by default. Choose another language in <b>Settings → Language</b>.')}</p>
  <div class="langs">${languages.map(([en,tag,native,turkish])=>`<div><b>${tag.split('-')[0].toUpperCase()}</b><span><strong lang="${tag}" dir="auto">${native}</strong>${t(turkish,en)}</span></div>`).join('')}</div>
  <div class="prof-head"><h3>${profiles.length} ${t('kod ve yapılandırma profili','code and configuration profiles')}</h3><label>${icon('search')}<input id="filter" type="search" aria-label="${t('Dil veya uzantı ara','Find a language or extension')}" placeholder="${t('Dil veya uzantı ara','Language or extension')}"></label></div>
  <p>${t('Düz metin ve Markdown ayrıca desteklenir. Yerleşik sözdizimi denetimi şu 10 profilde çalışır.','Plain text and Markdown are also supported. Built-in syntax checks cover these 10 profiles.')} <b>PHP, SQL, JavaScript, TypeScript, TSX, Python, HTML, CSS, XML, JSON.</b></p>
  <div class="profiles">${profiles.map(([n,ext])=>`<span title="${ext}" data-ext="${ext}">${n}</span>`).join('')}</div><p id="none" role="status" hidden>${t('Eşleşen profil bulunamadı.','No matching profile.')}</p></div></section>
  <section class="wrap space faq" id="faq"><div><small>${t('Yardım','Help')}</small><h2>${t('Sık sorulan sorular','Common questions')}</h2>
  <a class="link" href="${guide}">${t('Kullanım kılavuzu','Read the guide')} ${icon('arrow-right')}</a></div>
  <div>${faq(t).map(([q,a])=>`<details><summary>${q}${icon('plus')}</summary><p>${a}</p></details>`).join('')}</div></section>`
}

export function renderGuide({t,tr,docs,md,download,icon,repo,home}) {
  const textDocs=docs.editor.split('## Varsayılan kısayollar')
  const phpTitle='## PHP işlevlerini yazarken tamamla'
  const codeHelp=textDocs[0].slice(textDocs[0].indexOf(phpTitle),textDocs[0].indexOf('## Yazım, yardım ve görünüm'))
  const textHelp=textDocs[0].replace(codeHelp,'').replace(/## Hızlı Erişim[\s\S]*?(?=## Yazım, yardım ve görünüm)/,'')
  const [shortcuts,settings]=textDocs[1].split('## Kendi düzenini kur')
  const part=(title,next)=>docs.editor.split('## '+title+'\n')[1].split('## '+next+'\n')[0].trim()
  const sections=[
    ['install',t('Kurulum ve ilk adımlar','Installation and first steps'),
      `<ol><li><a href="${download}">${t('Kurulum paketini veya ZIP dosyasını indirin','Get the installer or portable ZIP')}</a>. ${t('ZIP kullanıyorsanız önce bir klasöre çıkarın, sonra NotepadDot.exe dosyasını açın.','For portable use, extract the ZIP first and run NotepadDot.exe.')}</li>
      <li>${t('Ayarlar → Dil menüsünde Windows dilini izleyin veya 12 dilden birini seçin.','Use Settings → Language to follow Windows or select one of the 12 languages.')}</li>
      <li>${t('Ctrl+O ile dosya açın. Ctrl+S ile kaydedin. F1 ile kısayolları ve kısa kılavuzu görüntüleyin.','Open a file with Ctrl+O. Save with Ctrl+S. Press F1 to see the shortcuts and built-in help.')}</li></ol>
      <a href="${repo}/tree/main/docs/kod-ornekleri/">${t('Örnek projeyi inceleyin','Explore sample files')} ↗</a>`],
    ['desktop-tools',t('Masaüstü araçları ve ekran görüntüsü','Desktop tools and screen capture'),md(t(docs.desktop,
      `Open **Settings → Shortcuts and tools → Desktop Tools** to change or disable shortcuts. They work while Notepad. is running, including when minimized to the notification area.

| Shortcut | Action |
| --- | --- |
| Shift+F2 | Select an area. Drag a handle to resize. Draw, highlight, add text, pixelate, read QR codes or pin the image. |
| Ctrl+C in the capture editor | Copy the original pixels as PNG and bitmap with monitor density. The destination may fit the image to the page. |
| Ctrl+S in the capture editor | Save to your chosen folder. Use the disk icon to pick another location or format. |
| Shift+F1 | Save all displays. |
| Alt+C / Alt+M | Pick a color or measure an area. |
| Alt+T | Select text for local Windows OCR. Choose an installed OCR language in settings. |
| Ctrl+Shift+V | Open clipboard history. |

**Remember last area** is on by default. The editor reuses the coordinates in this session and captures fresh content. Press Esc to cancel. Captures are local.

Clipboard history starts enabled and holds 20 entries for up to 120 minutes in memory by default. Items over 2 MB are skipped. Turn it off before copying sensitive information. Windows clipboard history is managed separately.`))+`<a href="/notepad-dot/capture-editor.png"><img class="capture-editor" src="/notepad-dot/capture-editor.png" width="1040" height="770" loading="lazy" alt="${t('Seçimin yanında çizim araçları ve altında kopyalama, kaydetme ve yazdırma düğmeleri','Drawing tools beside a selection, with copy, save and print actions below it')}"></a>`],
    ['tasks',t('Görevler, Git ve CMD','Tasks, Git and CMD'),md(t(docs.tasks.split('## Programı başka bilgisayara taşıyın')[0],
      `Choose **Tasks** in the status bar. Use the **+** menu to start a new task.

1. **Backups** · Select a saved MySQL or MariaDB server, choose databases, a folder, retention and ZIP options. Review the last result for each database. ZIP and SQL files are unencrypted. Protect the output folder.
2. **Git** · Import GitHub projects, review the branch and local folder, and schedule downloads. Git for Windows is required. Local edits or a repository lock can prevent an update. Inspect changes before pushing.
3. **CMD** · Type trusted Windows commands directly. F5 runs the script in one session. F9 runs the current line separately. Ctrl+D duplicates a line. Right-click the single-line run button for row actions. Ctrl+S saves the script and schedule. Keep passwords out of scripts.

Schedules use local time and run while the application is open. Missed runs are not replayed.`))],
    ['notes',t('Notlar ve başka bilgisayara taşıma','Notes and moving to a new PC'),md(t(docs.tasks.split('## Programı başka bilgisayara taşıyın')[1],
      `Open **Notes** below Drafts and choose **+**. Notes are saved locally as plain Markdown files. Search by title or the first line.

In **Settings → Backup and restore**, create an encrypted application backup. Keep the password separately. Restore the file on the other PC, review what will change, then restart the application. Check paths before enabling restored tasks.

The backup includes notes, drafts, open text buffers, preferences, saved connection profiles, website logins saved with the key icon, vault passwords, Quick Access, jobs, command history and recovery copies. You can include your own UTF-8 password CSV with url, username and password columns. This adds browser profiles to the backup. WebView2-only credentials, cookies, external SSH keys, Git credentials, project folders and external database dumps need separate transfer. Restoring scheduled runs and Windows CMD integration requires a separate choice.`))],
    ['database',t('DB ile veritabanı yönetimi','Managing databases in DB'),md(t(
      `**İlk deneme** · Sağdaki **DB** sekmesine gidin. **Yeni SQLite oluştur** ile boş bir dosya oluşturun. Mevcut bir dosya için **SQLite dosyası aç** seçeneğini kullanın. MySQL, MariaDB veya PostgreSQL için **Sunucuya bağlan** ile sunucu bilgilerini girip bağlantıyı test edin.

1. **SQL** ile bir sorgu açın. Bağlantıyı denemek için \`SELECT 1\` yazıp **Ctrl+Enter** tuşlarına basın. **Ctrl+Shift+Space** önerileri açar. **Ctrl+Shift+Enter** tüm betiği çalıştırır.
2. Deneme için [stok örneğini](${repo}/blob/main/docs/stok-ornek.sql) yeni ve boş bir SQLite dosyasında bir kez çalıştırın. Ağaçta F5’e basın ve **urunler** tablosuna çift tıklayın. **Veri** bölümüne geçin. Bir hücreye sağ tıklayarak değerine göre süzün. Birden çok sütunu sıralamak için Shift ile başlıklara tıklayın.
3. Düzenlenebilir mevcut bir hücreyi **F2** ile açın. Hücreden çıkınca değişen alan otomatik kaydedilir. Uzun metin için hücrenin yanındaki oka tıklayın. **Ctrl+Q** seçili değere göre süzer. **F5** etkin tabloyu veya ağaç dalını yeniler.
4. Yeni kayıtları, silme işlemlerini ve toplu yapıştırmaları uygulamadan önce kontrol edin. Tablo yapısını düzenlediğinizde sekmede yıldız görünür. Üretilen SQL’i inceleyip onaylayın.

**Sütunlar** ve **İndeksler** bölümlerinden tabloyu tasarlayın. Desteklenen sunucularda **Yetkiler → Nesne yetkileri** ile kullanıcı ve tablo bazında izinleri inceleyin. Özel sunucu sertifikalarına güvenmeden önce parmak izini doğrulayın. [Veritabanı kılavuzunu okuyun](${repo}/blob/main/docs/veritabani-kullanim.md).`,
      `**First connection** · Open **DB** on the right. Create an empty SQLite file or open an existing one. For MySQL, MariaDB or PostgreSQL, choose the server option, enter your connection details and test the connection.

1. Open **SQL** and try \`SELECT 1\` with **Ctrl+Enter**. **Ctrl+Shift+Space** offers suggestions. **Ctrl+Shift+Enter** runs the full script.
2. Run the [sample inventory script](${repo}/blob/main/docs/stok-ornek.sql) once in a new, empty SQLite database. Press F5 in the tree, double-click **urunler** and open **Data**. Right-click a cell to filter by its value. Shift-click column headers to sort by multiple columns.
3. Press **F2** on an editable cell in an existing record. Leaving the cell saves only the changed field. Use the arrow for long text, **Ctrl+Q** to filter by value and **F5** to refresh the focused table or tree branch.
4. Review inserts, deletes and bulk pastes before applying them. An asterisk marks pending schema edits. Check the generated SQL before confirming.

Use the designer to define columns and indexes. On supported servers, select **Accounts → Object privileges** to review access by user and table. Verify the fingerprint before trusting a private server certificate. Available actions depend on your database and permissions.`))],
    ['network',t('AĞ ile cihaz envanteri','Network inventory'),md(t(
      'Yalnızca yönetmeye yetkili olduğunuz yerel ağlarda çalışın. Alt çubukta **AĞ → Kurum ekle** ile kurumunuzu kaydedin. **Yönet → CSV raporu al** mevcut listenizi içe aktarır. **Ctrl+F** ile bir cihazı bulun. Bakım notu ekleyin, **Geçmiş** ile değişiklikleri inceleyin. İsteğe bağlı boşta yenileme yerel Windows kayıtlarını kullanır. Envanter dosyası şifrelenmez. Notlara parola yazmayın. [Envanter kılavuzu]('+repo+'/blob/main/docs/ag-envanteri.md)',
      'Use only private networks you are authorized to manage. Open **Network** from the status bar and add your organization. Use **Manage → Import report** to load an existing CSV. Find a device with **Ctrl+F**, add a maintenance note and review its history. Optional idle refresh uses local Windows records. The local inventory file is unencrypted. Keep passwords out of notes.'))],
    ['connections',t('Bağlantı bilgileri ve parolalar','Connection details and passwords'),md(t(
      'FTP/SFTP, SSH, RDP, VNC, Tarayıcı veya DB panelinde kaydı seçin. Altta adresi, kullanıcı adını veya kayıtlı parolayı ayrı kopyalayın. SQLite için adres, dosya yoludur. Maskeli parola panoda okunabilir. WebView2, web formu parolalarını ayrı bir profilde tutar. Bağlantı yedeği bunları içermez. SSH panelini üst kenarından boyutlandırın. Pencereyi simge durumundan geri getirince yükseklik korunur.',
      'Select a saved FTP/SFTP, SSH, RDP, VNC, browser or DB entry. Use the bottom controls to copy its address, username or saved password separately. SQLite uses the file path. Masked passwords are readable on the clipboard. WebView2 keeps web form passwords in a separate profile outside your connection export. Drag the upper edge of the SSH panel to resize it. Restoring the window preserves its height.'))],
    ['quick-access',t('Hızlı Erişim','Quick Access'),md(t(part('Hızlı Erişim','Markdown araçları'),'Press **Alt+Space** to open **Quick Search**. If the shortcut is taken, automatic mode tries **Ctrl+Alt+Space**. Open Quick Access in the status bar to manage groups. Drop a group of shortcuts, apps, files or folders onto the tab or its status bar button. Click once to open an item. Use List for paths, or switch back to icons.\n\nChoose **Sort** to order the group by name, type or extension. Use **All types** to narrow the list. Select entries with Ctrl-click or Shift-click, then drag them onto a group or choose **Group from selection**. Select all and Invert act only on the visible results. Drag a group heading to change its position.\n\n**Delete** removes entries without touching the original files. **F2** renames a single label. **Ctrl+Z** and **Ctrl+Y** undo and redo up to 20 changes in the current session.'))],
    ['remote-desktop',t('RDP, VNC ve tarayıcı','RDP, VNC and browser'),md(t(
      'RDP veya VNC paneline adresi yazıp Enter’a basın. **+** ile bağlantıyı kaydedin. Uzak masaüstü ayrı pencerede açılır. **F11** ile büyütün, **Esc** ile geri dönün. Sekmede çalışmak için **Görev çubuğunda ayrı göster** seçeneğini kapatın. Tarayıcı siteleri varsayılan olarak sekmede açar ve WebView2 Runtime kullanır.\n\n**VNC görüntüsü ve fare**\n\nVNC panelinde IP alanının yanındaki dişliden **Genel ayarlar** bölümünü açın. Aynı ağda **Hızlı yerel ağ**, yavaş bağlantıda **Düşük bant** seçin. **Anlık · Windows** ile imleç, sunucu desteklediğinde ekranın yenilenmesini beklemeden hareket eder. Kaydedip yeniden bağlanın. **A** görüntüyü pencereye sığdırır. Taşan görüntüyü tekerlekle kaydırın.\n\n**İki monitör ve pano**\n\nÜst çubuktan **1**, **2** veya **Tümü** seçin. İki eşit monitör tek geniş görüntü olarak geliyorsa **Ekran → Yan yana → 2** seçin. Metin kopyalayıp yapıştırmak için iki tarafta da pano paylaşımını açın. Dosya yapıştırırken aynı sunucuya ait FTP/SFTP hesabından hedef klasör seçin.',
      'Enter an address in RDP or VNC and press Enter. Save it with **+**. Remote desktops open in separate windows. Press **F11** to expand and **Esc** to restore. Clear **Show separately on taskbar** to work in a tab. The built-in browser opens sites in tabs by default and uses WebView2 Runtime.\n\n**VNC display and mouse**\n\nClick the gear next to the VNC address for **General settings**. Choose **Fast LAN** on your local network or **Low bandwidth** on slower links. **Instant · Windows** moves the cursor without waiting for the next screen update on compatible servers. Save your changes and reconnect. Click **A** to fit the window. Scroll oversized desktops with the wheel.\n\n**Two monitors and clipboard**\n\nChoose **1**, **2** or **All** on the toolbar. For two equal monitors sent as one wide image, choose **Screen → Side by side → 2**. Enable clipboard sharing on both sides for text. To paste files, choose a destination folder through an FTP/SFTP account on the same host.'))],
    ['appearance',t('Renk ve pencere ayarları','Colors and window settings'),md(t(part('Markdown araçları','PHP işlevlerini yazarken tamamla'),'Use the two **A** buttons on the Markdown toolbar to change text and background colors. **Selection** writes HTML into the document. **Panel** changes only your view. Check paragraph alignment in Preview or Split. The **+** menu appears when the insertion tools no longer fit.\n\nClosing the window hides it in the notification area by default. Click the tray icon or pinned taskbar shortcut to restore your current tab. Right-click the tray icon and choose Exit to quit, or disable this behavior in Settings.'))],
    ['files',t('Dosyalar ve taslaklar','Files and drafts'),md(t(
      'Klasörleri sol panelden açın ve iğne simgesiyle sabitleyin. **Ctrl+P** ile ad ve yola bakarak dosyayı bulun. Kayıtlı sekmeye çift tıklayarak dosyayı yan panelde seçin. Yerel sekmeye sağ tıklayıp **Klasörde göster** ile Windows Gezgini’ni açın. Uzak dosyalarda **Sunucuda göster** ilgili hesaba gider. Yerel veya uzak klasörün üzerindeyken **F5** ile klasörü yenileyin. Son dosyalar listesi 50 dosya tutar.\n\nAdsız sekmenin başlığına çift tıklayın ve bir ad yazın. Taslaklar **%TEMP%\\NotepadDot\\Drafts** konumunda tutulur. Kalıcı kopya için **Ctrl+Shift+S** kullanın. Görünüm menüsünden panelleri açıp kapatabilirsiniz. Resim ve PDF dosyaları Windows görüntüleyicisinde açılır.',
      docs.everyday+'\n\nDouble-click a saved tab to select it in the sidebar. Choose **Show in folder** from a local tab’s context menu to select it in Windows Explorer. For a remote file, use **Show on server**. Hover over a folder and press **F5** to refresh it.'))],
    ['text',t('Metin ve çoklu imleç','Text and multiple cursors'),
      md(t(textHelp.replace('## İki dakikada dene',''),`Select a word and press **Ctrl+Shift+L** or **Ctrl+F2**. Use Shift+Left or Shift+Right to adjust all selections. **Alt+click** adds another caret and **Alt+Shift+I** places one at each selected line end. The status bar shows the count. Type once to replace every match. Undo with **Ctrl+Z** to recover the selections. Use **Ctrl+Y** to redo. **Esc** returns to a single caret.

Use **Tab** or **Shift+Tab** to change the indentation of selected lines. **Ctrl+D** duplicates a selection or the current line. Press **Ctrl+F** to open Find in the upper right and type over the selected query. Replace with **Ctrl+H** or use **Ctrl+Alt+F3** for regex searches across a folder. Use **Ctrl+Shift+F** to find local files by name.

Under **View → Spelling languages**, select English and Turkish to check both offline. Other dictionaries depend on Windows. Spell checking is disabled for code and documents over 512 KiB.`))],
    ['folder-search',t('Klasörde dosya bul','Find files by name'),md(t(part('Klasörde dosya bul','Büyük dosyalar'),`Open a local folder and press **Ctrl+Shift+F**. Type part of a file name or an extension. To narrow the search, right-click a subfolder and choose **Search in folder**.
Click a file name or its path to open it. Press **Esc** in the field or click **×** to return to the folder tree.
The panel shows up to 2,000 file names. Use **Ctrl+Alt+F3** for text search.`))],
    ['panels',t('Yan paneller ve aktarım','Side panels and transfers'),md(t(part('Yan panelleri yerleştir ve dosya aktar','Sunucudaki dosyayı kaydet'),`Drag **Folders** to one edge and **FTP/SFTP** to the other. Reorder the vertical tabs by dragging. Resize the panels independently and double-click a divider to reset its width. The pin keeps both open. The layout is restored on restart.
Drag a file or folder between local and server panels to copy it. Within the same account, drag to move or hold **Ctrl** to copy.
Expand a matching folder in FTP/SFTP to see its contents. Clear the search with **Esc** or **×** without closing expanded folders.`))],
    ['management',t('Dosya yönetimi ve aktarım geçmişi','File management and transfer history'),md(t(part('Klasörlerde seçim ve sürükleme','CMD’de klasör seçimi, kopyalama ve yapıştırma'),`In **Folders**, use Ctrl-click to add or remove individual items and Shift-click to select a range. Ctrl+A selects the current list. Use Ctrl+X, Ctrl+C and Ctrl+V to cut, copy and paste. Ctrl+D makes a numbered copy. Alt+Enter opens Windows properties.

Check the destination while dragging. Hold Ctrl to copy locally or Shift to move. Hover over a folder to expand it. Open ★ to adjust the delay or bookmark a folder. Dragging between local and server panels copies by default. For a single file, Shift requests a confirmed move that removes the source after verification.

Existing folders merge. Choose one rule for remaining conflicts or decide file by file. Keep both versions to create a numbered copy. Cancelling preserves completed changes.

Open **Transfers** from the status bar. Click **Problems** to filter errors and cancellations. Click a source or destination to copy its path. A click on a status icon copies the row. Hiding the panel via View keeps transfers running. The × button disconnects. The history stays in memory until you clear it or exit.`))],
    ['media',t('Ses ve video','Audio and video'),md(t(part('Ses ve video oynatma','Klasörde dosya bul'),`Click a local audio or video file such as MP3 or MP4, or double-click a file on FTP, FTPS or SFTP. Windows opens the default player for that format. Playback depends on the installed player and codecs.

A remote file downloads to a temporary folder first. Keep the tab open while playing. Choose **Play in Windows** to play it again or **Save local copy** to keep the file.`))],
    ['code',t('Kod tamamlama, biçimlendirme ve katlama','Code completion, formatting and folding'),
      md(t(docs.code.replace('## İlk beş dakika',codeHelp+'## İlk beş dakika'),docs.coding+`
Click the arrow in the gutter or press **Ctrl+Alt+B** inside a multiline block. Curly braces, parentheses and square brackets can be folded. **Ctrl+Shift+P → Unfold all** opens all folds. A search result reveals the required lines. Reopening an outer block preserves its inner folds.

Use **F2** to preview a symbol or paired tag rename. Click a CSS color swatch to pick another color. Preview changes in a code draft before applying them. Configure an installed language server or a run command for a trusted project. Inspect the working directory before starting a command.

Above 1 MiB, 100,000 lines or 65,536 bytes on a single line, local analysis is restricted. Folding arrows require full analysis. Inspect partial matches carefully when working with mixed PHP and HTML templates.`))+`<a href="${home}#languages">${t('Dillere ve dosya uzantılarına göz atın','Browse languages and extensions')} →</a>`],
    ['large',t('Büyük dosyalar','Large files'),md(t(`1. **Ctrl+O** ile günlük dosyasını açın. 8 MiB ve üzerindeki dosyalarda 32 KiB boyutunda bölümler gösterilir.
2. **Ctrl+F** ile tüm dosyada arama yapın. **F3 / Shift+F3** ile sonuçlar arasında geçin. Kaydırıcıyla veya bölüm numarasıyla doğrudan konuma gidin.
3. **Bölümü düzenle** ile etkin parçayı değiştirin. Çoklu imleç bu bölümün içinde çalışır. **Ctrl+S** ile kaydedin.

Windows testleri 1 GiB dosyayı açmayı ve düzenlenen bir bölümü kaydetmeyi kapsar. Kaydetme sırasında aynı diskte bir tam kopya için yeterli boş alan gerekir. Kod analizi, tam belge araçları, yazdırma ve PDF çıktısı bu modda kullanılamaz.`,docs.big+'\nUse Ctrl+F to search across all sections. F3 and Shift+F3 move between hits. Multi-cursor editing is scoped to the active editable section.'))],
    ['transfer',t('FTP, FTPS ve SFTP','FTP, FTPS and SFTP'),md(t(docs.transfer,docs.transferEn))],
    ['ssh',t('SSH ve CMD','SSH and CMD'),md(t(`**SSH → Yeni bağlantı** ile sunucuyu, bağlantı noktasını ve kullanıcı adını girin. Parola veya özel anahtar seçin. İlk bağlantıda sunucu parmak izini yöneticinizle doğrulayın. Sunucunun etkileşimli kabuk erişimine izin vermesi gerekir.

- Her oturumun kendi çalışma klasörü vardır. **Ctrl+Shift+J** ile paneli gizleyip geri getirin. **×** bağlantıyı keser.
- **Ctrl+Shift+C** ile seçimi kopyalayın, **Ctrl+Shift+V** ile yapıştırın. **Ctrl+C** çalışan komutu keser.
- SFTP klasörüne sağ tıklayıp **SSH terminali aç** seçeneğini kullanın. SFTP ve SSH kökleri farklı olabileceğinden yolu kontrol edin.
- Yerel komut satırını etkin belgenin klasöründe açmak için **Ctrl+"** kullanın. Tab veya Ctrl+Space ile tamamlayın, sağ ok ile geçmiş önerisini kabul edin. Ayarlar → Windows CMD özelliklerini geliştir seçeneğiyle Win+R üzerinden cmd açarken de aynı özellikleri kullanın.

### CMD’de klasör seçimi, kopyalama ve yapıştırma

${part('CMD’de klasör seçimi, kopyalama ve yapıştırma','Ses ve video oynatma')}`,`Open **SSH → New connection**, enter the host, port and username and select a password or private key. Verify the fingerprint with your administrator before trusting a new host. Interactive shell access is required.

- Each session has a working directory. **Ctrl+Shift+J** hides or restores the panel. **×** disconnects it.
- Copy with **Ctrl+Shift+C**, paste with **Ctrl+Shift+V**, interrupt a command with **Ctrl+C**.
- Right-click an SFTP folder and choose **Open SSH terminal**. Verify the path when SFTP and SSH have different roots.
- Press **Ctrl+"** to open CMD in the selected local folder or the active document’s directory. Select output and press **Ctrl+C** to copy it. Press Tab or Ctrl+Space for completion, Right to accept a suggestion. Enable Enhance Windows CMD in Settings to use the same features with Win+R → cmd.

### Paste into CMD

Right-click the terminal or press **Ctrl+V**, **Ctrl+Shift+V** or **Shift+Insert**. A single line waits for Enter. Multiple lines or a trailing newline open a preview. Edit the commands, cancel with **Esc** or choose **Run** to send them in order. Later lines may still run if one command fails.`))],
    ['markdown',t('Markdown ve PDF','Markdown and PDF'),md(t('**Ctrl+Enter** ile biçimli düzenleme, ham metin, bölünmüş görünüm ve önizleme arasında geçin. **Ctrl+B** ile kalın, **Ctrl+I** ile italik yazın. Tabloda Tab ve Shift+Tab ile hücre değiştirin. Enter ile satır ekleyin. Görev kutularını işaretleyin veya Mermaid bloğu ekleyin.\n\n**Ctrl+Shift+C** biçimlendirilmiş metni panoya kopyalar. **Dosya → PDF olarak kaydet** ve Mermaid için Edge veya Chrome gerekir. Yazdırma varsayılan tarayıcıda açılır.','Cycle through formatted editing, raw text, split view and preview with **Ctrl+Enter**. Apply bold with **Ctrl+B**, italic with **Ctrl+I**. Use Tab and Shift+Tab to navigate table cells. Press Enter for another row. Add task lists or Mermaid diagrams.\n\n**Ctrl+Shift+C** copies formatted text. **File → Save as PDF** and Mermaid require Edge or Chrome. Printing opens your default browser.'))],
    ['encoding',t('Karakter kodlamaları','Character encoding'),md(t('Durum çubuğundaki kodlamaya tıklayın. **?** işareti otomatik tahmini gösterir. Örneğin “Ýstanbul” görüyorsanız **Başka kodlamayla yeniden aç → Windows-1254** önizlemesini inceleyin. **Kodlamaya dönüştür → UTF-8** seçeneğiyle dönüştürüp kaydedin. Listede bayt sırası ve BOM seçenekleriyle toplam 46 seçenek bulunur.','Click the encoding in the status bar. A **?** indicates a guess. To fix incorrectly displayed characters, preview **Reopen with encoding**. To save in another encoding, choose **Convert to encoding** and save. The 46 options include byte order and BOM variants.')+'\n\n'+docs.encoding)],
    ['settings',t('Ayarlar ve arama','Settings and search'),md(t(settings.split('## CMD’de klasör seçimi, kopyalama ve yapıştırma')[0],`Search for a command under **Settings → Keyboard shortcuts** to remap it, then export the TOML file for another PC. The indentation menu sets tabs or spaces and widths from 1 to 16. Toggle guides, line numbers, the minimap and whitespace markers in editor settings. **Alt+Z** toggles word wrap. **F11** enters focus mode.

Use **Ctrl+Shift+P** for natural sorting, duplicate removal, case conversion, JSON/XML formatting, URL escaping, Base64 and HTML tools. Clipboard history is optional and retains up to 20 items in a session. Advanced search shows up to 2,000 results and scans up to 20,000 files in a folder.`))],
    ['shortcuts',t('Klavye kısayolları','Keyboard shortcuts'),`<p>${t('F1 ile komuta veya tuşa göre arayın. Değiştirdiklerim ve Atanmamış filtreleriyle listeyi daraltın. Tuş atamak için bir komuta tıklayın.','Press F1 to search by command or keys. Filter modified or unassigned commands, click a row to remap it or press Esc to cancel.')}</p>`+md(t(shortcuts,docs.shortcuts))+(tr?md(`
### Dosyalar ve görünüm

| Kısayol | İşlem |
| --- | --- |
| Ctrl+N veya Ctrl+T | Yeni sekme aç |
| Ctrl+O / Ctrl+P | Dosya aç / hızlı aç |
| Ctrl+S / Ctrl+Shift+S / Ctrl+Alt+S | Kaydet / farklı kaydet / tümünü kaydet |
| Ctrl+W / Ctrl+Shift+T | Etkin sekmeyi kapat / kapatılanı geri aç |
| Ctrl+Tab / Ctrl+Shift+Tab | Sonraki / önceki sekme |
| Ctrl+Shift+E | Klasörler panelini aç veya kapat |
| Ctrl+F / Ctrl+H / Ctrl+G | Bul / değiştir / satıra git |
| F3 / Shift+F3 | Sonraki / önceki eşleşme |
| Alt+Z / F11 | Satır kaydırma / odak modu |
| Ctrl+Enter | Düzenleme ve önizleme modları arasında geç |
| Ctrl+B / Ctrl+I / Ctrl+Shift+D | Kalın / italik / üstü çizili |
| Ctrl+E / Ctrl+K | Satır içi kod / bağlantı |
| Ctrl+Shift+J / Ctrl+" | SSH / CMD paneli |
| F1 | Kısayollar ve kısa kılavuz |
`):'')],
    ['cli',t('Komut satırı','Command line'),md(tr?docs.cli.replace('open a file (-e, -r, -s or -p: in Edit, Raw, Split or Preview)','Dosyayı aç (-e düzenleme, -r ham, -s bölünmüş, -p önizleme)').replace('open in a new window instead of the running one','Yeni pencerede aç').replace('register supported text file types and script edit commands','Dosya türlerini ve düzenleme komutlarını kaydet').replace("show .md files in Explorer's preview pane (needs the DLL)",'Gezginde .md önizlemesini etkinleştir (DLL gerekir)'):docs.cli)]
  ]
  return `<div class="wrap docs"><aside><small>${t('Kılavuz','Documentation')}</small>${sections.map(([id,n])=>`<a href="#${id}">${n}</a>`).join('')}</aside><article>
  <h1>${t('Kullanım kılavuzu','User guide')}</h1><label>${icon('search')}<input type="search" id="search" aria-label="${t('Kılavuzda ara','Search guide')}" placeholder="${t('Kılavuzda ara','Search guide')}"></label>
  <p id="none" hidden role="status">${t('Sonuç bulunamadı.','No matches.')}</p>
  ${sections.map(([id,n,content])=>`<section id="${id}"><h2>${n}</h2>${content}</section>`).join('')}</article></div>`
}

export function renderDownloads({t,v,repo,guide,exe,zip,icon}){
  return `<div class="wrap space downloads"><small>Windows 10 / 11 · x64</small>
  <h1>${t('Notepad. indir','Download Notepad.')}</h1>
  <p>${t('Ücretsiz ve açık kaynaklı','Free and open source')} · <a href="${repo}/releases/tag/v${v}">v${v} · ${t('Sürüm notları','Release notes')} ↗</a></p>
  <div class="kits">${[exe,zip].map((file,i)=>`<section>${i?icon('file-archive'):win}
  <h2>${i?t('Taşınabilir ZIP','Portable ZIP'):t('Windows kurulumu','Windows installer')}</h2>
  <p>${i?t('Klasöre çıkarın ve NotepadDot.exe dosyasını çalıştırın. Ayarlar yanındaki data klasöründe saklanır.','Extract the archive and launch NotepadDot.exe. Settings stay in the adjacent data folder.'):t('Kurulumu çalıştırın. Başlat menüsü kısayolu, dosya türleri ve Markdown önizlemesi için bu sürümü seçin.','Run the installer for a Start menu shortcut, file type registration and Markdown previews in File Explorer.')}</p>
  <a class="btn" href="${file.url}">${icon('download')}${i?'ZIP':'EXE'} ${t('indir','download')} · ${file.size}</a>
  <a href="${file.url}.sha256">SHA-256 ↗</a><code>${file.hash}</code></section>`).join('')}</div>
  <article><h2>${t('İndirmeyi doğrulayın','Verify your download')}</h2><p>${t('Paketlerin kaynağını GitHub üzerinden doğrulayabilirsiniz. Windows yayıncı imzası (Authenticode) bulunmuyor. İndirdiğiniz klasörde PowerShell açın. İlgili komutun sonucunu yukarıdaki SHA-256 değeriyle karşılaştırın. Eşleşmezse dosyayı çalıştırmayın.','GitHub provides signed build provenance. The files do not have Windows Authenticode signatures. Open PowerShell in the download folder. Compare the corresponding output with the SHA-256 value above. Do not run the file if the values differ.')}</p><pre><code>Get-FileHash .\\${exe.name} -Algorithm SHA256
Get-FileHash .\\${zip.name} -Algorithm SHA256</code></pre>
  <h2>GitHub Artifact Attestations</h2><p>${t('GitHub CLI ile dosyanın Notepad. deposunda bu sürüm için üretildiğini doğrulayın. İndirdiğiniz paketle eşleşen komutu çalıştırın.', 'Use GitHub CLI to verify the file was built by the Notepad. repository for this release. Run the command matching your download.')}</p>
  <pre><code>${[exe,zip].map(file=>`gh attestation verify .\\${file.name} --repo murathalacoglu-eng/notepad-dot --source-ref refs/tags/v${v} --signer-workflow murathalacoglu-eng/notepad-dot/.github/workflows/release.yml`).join('\n')}</code></pre>
  <p><a href="https://cli.github.com/">GitHub CLI ↗</a> · <a href="${repo}/attestations">${t('Doğrulama kayıtları','Attestations')} ↗</a></p>
  <h2>${t('Varsayılan uygulamayı seçin','Set your default editor')}</h2><p>${t('Kurulumun ardından Windows Ayarları → Uygulamalar → Varsayılan uygulamalar menüsünden Notepad. seçin. PHP, JS, PY, CSS, TXT, LOG, MD gibi uzantıları onaylayın. BAT, CMD ve REG dosyalarına sağ tıklayıp Notepad. ile düzenle komutunu seçin.','After setup, go to Windows Settings → Apps → Default apps and select Notepad. Choose extensions such as PHP, JS, PY, CSS, TXT, LOG and MD. Right-click BAT, CMD and REG files and choose Edit with Notepad.')}</p>
  <a class="link" href="${guide}">${t('Kullanım kılavuzu','User guide')} ${icon('arrow-right')}</a></article></div>`
}
