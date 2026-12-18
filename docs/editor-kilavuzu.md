# Notepad. · Editör kılavuzu

## İki dakikada dene

1. Windows Gezgini’nden bir veya birkaç metin dosyasını sekme alanına bırak. Kodun üzerine bırakırsan dosyanın tam yolu eklenir. Açık dosyayı tekrar bıraktığında mevcut sekmeye geçilir. Klasörü bıraktığında sol panelde açılır. Bağlı FTP paneli dosya yüklemek içindir.
2. Birkaç satırı seç. Tab ile içeri al, Shift+Tab ile geri çıkar. Seçimin bittiği satırın ilk karakterinden önce durursan son satır aynı kalır. Ctrl+Z ve Ctrl+Y ile geri alıp yinele.
3. Aynı kelimeyi birkaç yerde yaz. Birini seçip Ctrl+F2 veya Ctrl+Shift+L kullan. Shift ile sağa veya sola ilerle. Her imlecin seçimi birlikte değişir. İmleç sayısı kadar satır yapıştırırsan her biri farklı satırı alır.
4. Ctrl+Shift+P ile komut paletini aç. “Doğal sıralama” veya “JSON” ara. Oklarla seçip Enter ile çalıştır. Metin işlemleri seçim varsa seçime, yoksa belgenin tamamına uygulanır.
5. Ctrl+Alt+F3 ile gelişmiş aramayı aç. Örneğin Regex seçiliyken `ürün-(\d+)` ara ve değiştirme alanına `stok-$1` yaz. Aramayı çalıştır. Önizlemeyi kontrol ettikten sonra Tümünü değiştir’i kullan.

## Yazım, yardım ve görünüm

**F1** veya Ayarlar yanındaki klavye simgesiyle kısayol penceresini aç. Komut adını veya tuşları yaz. Örneğin Ctrl Shift L yazınca tüm eşleşmeleri seçme komutunu bulursun. Dar pencerede kategorileri açılır listeden seç.

- Bir komuta tıklayıp yeni tuşlara bas. **Esc** ile atamayı iptal edebilirsin. **Sabit** satırlar değiştirilemez.
- **Değiştirdiklerim** altında ↺ ile bir kısayolu varsayılana döndür. **Atanmamış** altında **Tuş ata** ile yeni kısayollar ekle.
- Kısayol penceresindeki **Ayarlar** menüsünden atamalarını dışa veya içe aktar. **Kısa kılavuz** sekmesinde kullanım ipuçlarını oku.

 **Görünüm → Yazım denetimi dilleri** ile Türkçe ve İngilizceyi birlikte seçebilir veya ikinci dili kapatabilirsin. [Örnek metin](Yazim.txt) ile iki dilde hatalı sözcükleri dene. Yazım denetimi kod dosyalarında ve 512 KiB üzerindeki belgelerde kapalıdır.

**Görünüm → Satır numaraları** ayarı kod ve düz metin için ayrı tutulur. Çoklu seçimde seçim sayısı alt çubukta görünür. Kaydettiğin metne ve kodlamaya geri dönersen sekmedeki değişiklik işareti söner.

## Kod dosyalarını Windows’tan aç

Kurulumda metin ve kod dosyaları seçeneğini işaretle. Kurulu veya taşınabilir sürümde **Ayarlar → Metin ve kod için Notepad. varsayılan olsun…** komutunu da kullanabilirsin. Windows’ta örneğin **.php** için **Notepad.** seç. Her uzantı için seçimini ayrı yapabilirsin. Varsayılan programı değiştirmeden tek dosyayı açmak için Windows Gezgini’nde sağ tıklayıp **Notepad. ile düzenle** seçeneğini kullan.

## Açık dosyayı klasöründe bul

Kayıtlı dosyanın sekmesine çift tıkla veya sekmeye sağ tıklayıp **Klasörde göster** seçeneğini kullan. **Klasörler** paneli açılır, dosyaya kadar genişler ve dosyayı seçer. Dosya açık klasörün dışındaysa panel dosyanın kendi klasörüne geçer. FTP/SFTP dosyaları ilgili sunucuda gösterilir. Adsız sekmenin adına çift tıklayarak taslağa ad verebilirsin.

Yerel veya uzak bir klasörün üzerine gel ve **F5** tuşuna bas. Fare başka bir klasörün üzerinde değilse klavye odağındaki klasör yenilenir. Metin düzenlerken **F5** tarih ve saat ekler.

## Yan panelleri yerleştir ve dosya aktar

Sekmeleri sıralamak için yukarı veya aşağı sürükle. Karşı tarafa geçirmek için sekmeyi pencerenin diğer kenarındaki mavi alana bırak veya sağ tıklayıp **Sağa taşı** ya da **Sola taşı** seçeneğini kullan. Örneğin solda **FTP/SFTP**, sağda **Klasörler** açık kalabilir. İğne iki paneli birlikte sabitler.

Panelin editöre bakan kenarını sürükleyerek genişliğini ayarla. Ayırıcıya çift tıklayarak varsayılan genişliğe dönebilirsin. Uygulama sekme sırasını, konumları ve iki kenarın genişliğini saklar.

Bir dosya veya klasörü karşı paneldeki hedef klasöre bırak. Yerelden sunucuya yüklenir, sunucudan yerele indirilir. Kaynak yerinde kalır. Klasör yüklemelerinde `.env`, `.git`, `.ssh` ve özel anahtar dosyaları gibi hassas içerikler atlanır.

## FTP/SFTP’de klasör bul

Arama alanına adın bir bölümünü yaz. Arama, sunucudan daha önce yüklenen açık klasörleri tarar. Alt öğe eşleşirse ona giden klasörler de görünür. Eşleşen klasöre tek tıklarsan arama metni kalır ve o klasörün tüm görünür içeriğini gezebilirsin. Çift tıklarsan klasör yeni başlangıç konumu olur ve filtre temizlenir.

Filtreyi kaldırmak için arama kutusunun yanındaki **×** düğmesine tıkla veya kutudayken **Esc** tuşuna bas. Açtığın klasörler açık kalır. Noktayla başlayan dosya ve klasörler için `.*` kutusunu işaretle.

## Sunucudaki dosyayı kaydet

Klasörler, Son dosyalar veya Taslaklar sekmesine geçip FTP/SFTP’ye döndüğünde seçtiğin hesap, açık klasörler, seçili satır ve filtre korunur. **Bağlantıyı kes** bu görünümü temizler.

Yeni bir belgeyi veya yerel bir metin dosyasını göndermek için **Dosya → FTP/SFTP’ye kaydet…** seçeneğini kullan. Aynı seçenek **FTP/SFTP** menüsünde ve sekmenin sağ tık menüsünde de bulunur. Hesabı seç, önerilen klasörü kontrol et ve dosya adını uzantısıyla yaz. Daha önce listelenen klasörlerden birini seçebilir veya sunucudaki klasörün tam yolunu girebilirsin. Editördeki güncel metin, kaydedilmemiş değişiklikler dahil, belgenin karakter kodlamasıyla gönderilir. Aynı isimde bir dosyanın üzerine yazılmaz.

**Düzenlemeye sunucuda devam et** yeni, adsız belgelerde açıktır. Yükleme başarılı olunca sekme sunucudaki dosyaya bağlanır. Yerel dosyalarda seçenek başlangıçta kapalıdır. Bu durumda sunucuya bir kopya gönderilir ve **Ctrl+S** yerel dosyayı kaydetmeye devam eder.

FTP, FTPS veya SFTP üzerinden açtığın dosyada **Kaydet** ya da **Ctrl+S** değişiklikleri doğrudan dosyanın açıldığı hesaba ve konuma gönderir. Yan panelde başka hesaba geçmiş olsan da hedef değişmez. Sunucudaki dosya bu sırada değişmişse kayıt durur. **Yerel kopya kaydet** ile düzenlemelerini koruyup iki sürümü karşılaştırabilirsin. Yeni dosya yüklerken onay istenir.

## Kapatılan sekmeyi geri aç

**Ctrl+Shift+T** ile son kapattığın sekmeyi geri aç. Sekme başlığına, boş sekme çubuğuna veya **+** düğmesine sağ tıklayarak da aynı komuta ulaşabilirsin. Kısayolu art arda kullanarak en son kapattığın sekmelerden geriye doğru ilerleyebilirsin. Komut, geri açılacak sekme kalmadığında pasif görünür.

Geçmiş pencere başına 20 sekmeyle sınırlıdır. Kayıtlı dosyalar diskten tekrar okunur. Kaydetmeden vazgeçtiğin bir dosyadaki değişiklikler geri yüklenmez. Adsız sekmelerin metinleri toplam 16 MiB sınırıyla yalnızca bellekte tutulur. Pencereyi kapattığında geçmiş temizlenir.

## Varsayılan kısayollar

| Tuş | İşlem |
| --- | --- |
| Tab / Shift+Tab | Seçili satırları girintile / girintiyi azalt |
| Ctrl+] / Ctrl+[ | Satır girintisini artır / azalt |
| Home | İlk metin karakteri ile satır başı arasında geç |
| Ctrl+L | Satırı seç |
| Ctrl+D | Seçimi veya etkin satırı çoğalt |
| Alt+↑ / ↓ | Satırları taşı |
| Alt+Shift+↑ / ↓ | Satırları yukarıya veya aşağıya kopyala |
| Ctrl+Shift+Delete | Satırları sil |
| Ctrl+Shift+Enter / Ctrl+Alt+Enter | Üste / alta satır ekle |
| Ctrl+/ / Ctrl+Shift+A | Satır yorumunu / blok yorumunu aç veya kaldır |
| Alt+Shift+→ / ← | Seçimi genişlet / daralt |
| Ctrl+Shift+\ | Eşleşen paranteze git |
| Ctrl+Alt+↑ / ↓ | Üste veya alta imleç ekle |
| Ctrl+Alt+D / Ctrl+U | Sonraki eşleşmeyi ekle / son eklenen imleci kaldır |
| Alt+tıklama / Alt+Shift+sürükleme | İmleç ekle / sütun seç |
| Esc | Tek imlece dön |
| Ctrl+F3 | Yer imi ekle veya kaldır |
| Alt+F3 / Alt+Shift+F3 | Sonraki / önceki yer imine git |
| Alt+← / → | Düzenleme konumları arasında gezin |
| Ctrl+Alt+J | Son düzenlemeye git |
| Ctrl+Alt+B | Bloğu katla veya aç |
| Ctrl+Shift+V / Ctrl+Alt+V | Girintiyi değiştirmeden yapıştır / pano geçmişini aç |
| Ctrl+Shift+P / Ctrl+Alt+P | Komut paleti / Markdown paragrafı |
| Ctrl+Alt+F3 | Gelişmiş arama |
| Ctrl+Shift+F | Klasörlerde dosya adı ara |
| F5 | Klasörde yenile, editörde tarih ve saat ekle |
| Ctrl+H | Açık belgede değiştir |

## Kendi düzenini kur

- Alt çubuktaki girinti menüsünden etkin belge için Tab veya boşluk ve 1–16 sütun seçebilirsin. Otomatik algılama dosyanın girintisini kullanır. Varsayılan dört boşluktur.
- Dişli simgesindeki **Editör davranışları** ile satır numaralarını, girinti kılavuzlarını, boşluk işaretlerini, sütun çizgisini ve küçük belge haritasını ayarla. Değişiklikleri kaydet. Parantez ve tırnak tamamlama, liste devamı, akıllı Home ve yapıştırma da buradan ayarlanır.
- Pano geçmişi başlangıçta kapalıdır. Açarsan oturum boyunca en fazla 20 kayıt tutulur. Hassas içeriklerle çalışırken kapalı tut. Arama geçmişi ayrıca açılır.
- Kısayol ayarlarında komut ara, tuşlarını değiştir ve ayarlarını TOML dosyasına aktar. Başka bilgisayarda içe aktarabilirsin.

## Metin ve arama araçları

**Düzenle → Metin işlemleri** ile sıralama, tekrarlı veya boş satırları ayıklama, numaralandırma, önek, sonek, hizalama, harf ve değişken adı dönüşümleri yapılır. Ayraç isteyen işlemlerde üstteki alana örneğin `=` gir. JSON ve XML biçimlendirme, URL, Base64 ve HTML dönüşümleri de aynı listede.

Gelişmiş arama belge, seçim, açık sekmeler veya klasörde çalışır. Sonuçta bir satıra tıklayarak konumuna git. Liste ilk 2.000 sonucu gösterir. Bu penceredeki değiştirme etkin belgeyi veya seçimi kapsar. Klasör taraması en fazla 20.000 dosyayı inceler. Büyük dosyaları ve bazı gizli ya da derleme klasörlerini atlar.

## Uzak dosyaları ve klasörleri yönetme

FTP, FTPS veya SFTP panelinde bir klasöre sağ tıklayıp **Yeni dosya** veya **Yeni klasör** seç. Açık dizinde oluşturmak için dizin yoluna ya da listenin boş alanına sağ tıkla.

Aynı hesap içinde bir dosyayı veya klasörü başka bir klasöre sürükleyerek taşı. Kopyalamak için bırakırken **Ctrl** tuşunu basılı tut. Sağ tık menüsünden veya **Ctrl+X** ve **Ctrl+C** ile de kesebilir ya da kopyalayabilirsin. Hedef klasörde **Yapıştır** veya **Ctrl+V** kullan. İşlemi onaylamadan önce kaynak ve hedef yollarını kontrol et.

Taşıma sunucuda yapılır. Kopyalama sırasında dosyalar geçici olarak bilgisayardan geçer. Klasör kopyasına gizli dosyalar ve boş alt klasörler de dahildir. Aynı adlı hedef varsa işlem durur.

## CMD’de klasör seçimi, kopyalama ve yapıştırma

**Ctrl+"** ile komut satırını aç. Klasörler panelinde bir klasör seçiliyse CMD orada başlar. Aksi durumda açık dosyanın klasörünü kullanır. Gizlediğin bir oturumu yeniden açarsan o oturum kaldığı yerden devam eder.

Metni fareyle seçip **Ctrl+C**, **Ctrl+Shift+C** veya sağ tıkla kopyala. Seçim yokken **Ctrl+C** çalışan komutu keser, sağ tık panodakini yapıştırır. Yapıştırmak için **Ctrl+V**, **Ctrl+Shift+V** ya da **Shift+Insert** de kullanabilirsin. Tek satır, Enter tuşuna basana kadar komut satırında kalır.

Birden fazla satır veya sonu satır sonuyla biten bir komut yapıştırırsan önizleme açılır. Komutları düzenleyebilir, **İptal** veya **Esc** ile vazgeçebilirsin. **Çalıştır** tüm satırları açık CMD oturumuna sırayla iletir. Bir komut hata verirse sonraki komutlar yine çalışabilir.

## Ses ve video oynatma

Klasörler panelinde MP3 veya MP4 gibi bir ses veya video dosyasına tıkla. Windows ilgili dosya türü için seçtiğin oynatıcıyı açar. Oynatma desteği o uygulamanın tanıdığı biçimlere ve codec’lere bağlıdır.

FTP, FTPS veya SFTP panelinde çift tıkla. Dosya önce geçici klasöre indirilir. Oynatma sırasında Notepad. sekmesini açık tut. **Windows’ta oynat** ile aynı kopyayı tekrar açabilir, **Yerel kopya kaydet** ile kalıcı olarak saklayabilirsin.

## Klasörde dosya bul

Klasörler panelindeki **Ara** kutusuna dosya adının bir bölümünü veya uzantısını yaz. **Ctrl+Shift+F** imleci bu kutuya getirir. Tek bir alt klasörde aramak için klasöre sağ tıkla ve **Klasörde ara** seçeneğini kullan.

Örneğin `index.php` yazdığında her eşleşmenin altında klasör yolu görünür. Dosyayı açmak için adına veya yoluna tıkla. Aramayı temizleyip klasör ağacına dönmek için kutudayken **Esc** tuşuna bas veya **×** düğmesine tıkla.

Arama, dosyaların içeriğini okumadan alt klasörleri tarar. Bağlantılı dizinleri, noktayla başlayan dizinleri ve derleme klasörlerini atlar. En fazla 2.000 eşleşme gösterir. Dosya içeriklerini taramak için **Ctrl+Alt+F3** ile gelişmiş aramayı aç.

## Büyük dosyalar

8 MiB ve üzerindeki dosyalarda büyük dosya modu devreye girer. Ctrl+F ile parça parça ara. Değişiklik için bölüm düzenlemeyi kullan. Tam belgeyi belleğe alan araçlar bu modda kapalıdır.
