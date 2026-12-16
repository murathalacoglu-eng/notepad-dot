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

Kayıtlı dosyanın sekmesine çift tıkla veya sekmeye sağ tıklayıp **Klasörde göster** seçeneğini kullan. Soldaki **Klasörler** paneli açılır, dosyaya kadar genişler ve dosyayı seçer. Dosya açık klasörün dışındaysa panel dosyanın kendi klasörüne geçer. FTP/SFTP dosyaları ilgili sunucuda gösterilir. Adsız sekmenin adına çift tıklayarak taslağa ad verebilirsin.

Yerel veya uzak bir klasörün üzerine gel ve **F5** tuşuna bas. Fare başka bir klasörün üzerinde değilse klavye odağındaki klasör yenilenir. Metin düzenlerken **F5** tarih ve saat ekler.

## Sunucudaki dosyayı kaydet

FTP, FTPS veya SFTP üzerinden açtığın dosyada **Kaydet** ya da **Ctrl+S** değişiklikleri doğrudan dosyanın açıldığı hesaba ve konuma gönderir. Sol panelde başka hesaba geçmiş olsan da hedef değişmez. Sunucudaki dosya bu sırada değişmişse kayıt durur. **Yerel kopya kaydet** ile düzenlemelerini koruyup iki sürümü karşılaştırabilirsin. Yeni dosya yüklerken onay istenir.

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
| Ctrl+Shift+F | Klasörler panelinde ara ve değiştir |
| F5 | Klasörde yenile, editörde tarih ve saat ekle |
| Ctrl+H | Açık belgede değiştir |

## Kendi düzenini kur

- Alt çubuktaki girinti menüsünden etkin belge için Tab veya boşluk ve 1–16 sütun seçebilirsin. Otomatik algılama dosyanın girintisini kullanır. Varsayılan dört boşluktur.
- Dişli simgesindeki **Editör davranışları** ile satır numaralarını, girinti kılavuzlarını, boşluk işaretlerini, sütun çizgisini ve küçük belge haritasını ayarla. Değişiklikleri kaydet. Parantez ve tırnak tamamlama, liste devamı, akıllı Home ve yapıştırma da buradan ayarlanır.
- Pano geçmişi başlangıçta kapalıdır. Açarsan oturum boyunca en fazla 20 kayıt tutulur. Hassas içeriklerle çalışırken kapalı tut. Arama geçmişi ayrıca açılır.
- Kısayol ayarlarında komut ara, tuşlarını değiştir ve ayarlarını TOML dosyasına aktar. Başka bilgisayarda içe aktarabilirsin.

## Metin ve arama araçları

**Düzenle → Metin işlemleri** ile sıralama, tekrarlı veya boş satırları ayıklama, numaralandırma, önek, sonek, hizalama, harf ve değişken adı dönüşümleri yapılır. Ayraç isteyen işlemlerde üstteki alana örneğin `=` gir. JSON ve XML biçimlendirme, URL, Base64 ve HTML dönüşümleri de aynı listede.

Gelişmiş arama belge, seçim, açık sekmeler veya klasörde çalışır. Sonuçta bir satıra tıklayarak konumuna git. Liste ilk 2.000 sonucu gösterir. Bu penceredeki değiştirme etkin belgeyi veya seçimi kapsar. Klasörde toplu değiştirme için Ctrl+Shift+F kullan. Klasör taraması en fazla 20.000 dosyayı inceler. Büyük dosyaları ve bazı gizli ya da derleme klasörlerini atlar.

## CMD’ye komut yapıştırma

**Ctrl+"** ile komut satırını aç. Terminalin içine sağ tıkla veya **Ctrl+V**, **Ctrl+Shift+V** ya da **Shift+Insert** kullan. Tek satır, Enter tuşuna basana kadar komut satırında kalır.

Birden fazla satır veya sonu satır sonuyla biten bir komut yapıştırırsan önizleme açılır. Komutları düzenleyebilir, **İptal** veya **Esc** ile vazgeçebilirsin. **Çalıştır** tüm satırları açık CMD oturumuna sırayla iletir. Bir komut hata verirse sonraki komutlar yine çalışabilir.

## Ses ve video oynatma

Klasörler panelinde MP3 veya MP4 gibi bir ses veya video dosyasına tıkla. Windows ilgili dosya türü için seçtiğin oynatıcıyı açar. Oynatma desteği o uygulamanın tanıdığı biçimlere ve codec’lere bağlıdır.

FTP, FTPS veya SFTP panelinde çift tıkla. Dosya önce geçici klasöre indirilir. Oynatma sırasında Notepad. sekmesini açık tut. **Windows’ta oynat** ile aynı kopyayı tekrar açabilir, **Yerel kopya kaydet** ile kalıcı olarak saklayabilirsin.

## Klasörde ara ve değiştir

1. **Ctrl+Shift+F** ile Klasörler panelinde aramayı aç. Bir alt klasörü aramak için o klasöre sağ tıkla ve **Klasörde ara** seçeneğini kullan. Editörde seçtiğin kısa, tek satırlık metin arama kutusuna gelir.
2. **Ad** ile dosya adlarını, **Metin** ile diskteki dosya içeriklerini ara. Örneğin ilk kutuya `eskiAlan`, dosya filtresine `*.php, *.js` yaz. **Aa** büyük/küçük harf ayrımını, **ab** tam kelimeyi, `.*` düzenli ifadeleri açar. Sonuca tıklayarak satıra git.
3. **Değiştir** sekmesinde yeni metni yaz. Boş bırakırsan eşleşmeler silinir. Düzenli ifadelerde yakalama grupları için `$1` kullanabilirsin. Eski ve yeni metni karşılaştır. İşleme dahil etmeyeceğin dosyaların işaretini kaldır. **Uygula** ile listeyi incele ve **Değiştir** ile diske yazmayı onayla.
4. **Geri al** ile son toplu işlemi aynı oturumda geri alabilirsin. Sonradan değişmiş dosyalar korunur. **Durdur** devam eden işlemi keser. Tamamlanmış dosyalar için ayrıca geri alma gerekir.

Tarama bağlantıları, noktayla başlayan dizinleri ve derleme klasörlerini atlar. İçerik araması 8 MiB altındaki metin dosyaları içindir. En fazla 2.000 sonuç gösterilir. Toplu değiştirmede 64 MiB önizleme bütçesi vardır. Sınıra takılan bir dosya kısmen değiştirilmez. Aramayı daraltarak tekrar dene. Kaydedilmemiş açık dosyalar ve önizlemeden sonra değişmiş dosyalar yazma sırasında atlanır.

## Büyük dosyalar

8 MiB ve üzerindeki dosyalarda büyük dosya modu devreye girer. Ctrl+F ile parça parça ara. Değişiklik için bölüm düzenlemeyi kullan. Tam belgeyi belleğe alan araçlar bu modda kapalıdır.
