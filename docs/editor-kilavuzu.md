# Notepad. · Editör kılavuzu

## API ve Site Ölçüm

Sağdaki **API** sekmesini aç. Gizliyse **Görünüm → Yan panel sekmeleri → API** yolunu kullan. Adresi yazıp **Gönder** veya **Ctrl+Enter** ile tek istek gönder. Editörde seçtiğin adresi veya cURL komutunu sağ tıkla **API’de aç** komutuyla aktarabilirsin. İçe aktarma sırasında komut çalıştırılmaz.

- **POST** için **Gövde → JSON** seç. Örneğin `{"şehir":"İzmir"}` yaz. **Testler** bölümüne beklediğin HTTP durumunu ve istersen `/sonuç/id` gibi bir JSON Pointer yolu ekle. **Ağaç** görünümünde bir alanın sağ tık menüsüyle de test ekleyebilirsin.
- **Değişkenler** altında Yerel, Test ve Canlı için farklı `baseUrl` değerleri tanımla. Adreste `{{baseUrl}}/api/urunler` kullan. Canlı ortamda veri değiştiren istek için onay gerekir. Yönlendirmeleri yanıt koduyla birlikte görebilirsin.
- Kaydetmek için **Ctrl+S** kullan. Adres ve gövde kayda dahil olur. Gizli bilgileri değişken olarak yaz. **Kimlik** bölümünde kasada saklamayı seçmediğin parolalar, değişken değerleri ve özel başlık değerleri oturumda kalır. Yedekten dönünce yerel dosyaları yeniden seç.
- Yanıtın ilk 1 MiB'ı önizlenir. Büyük veya ikili bir yanıtı kaydedeceksen göndermeden önce **⋯ → Sonraki yanıtı dosyaya yaz** seçeneğini kullan. İptal işlemi sunucuya ulaşmış bir değişikliği geri alamaz.

### Site ölçümü nasıl yapılır?

1. **Site Ölçüm → Yerel demo → Başlat** ile başla. Demo bilgisayarında çalışır. Yavaş demo gecikmeyi, Demo 503 sunucu hatasını gösterir.
2. Kendi siten veya test etmek istediğin adres için **Sitem** seç ve adresi yaz.
3. GET sayısına tıklayıp aynı anda göndermek istediğin eşzamanlı istek sayısını yaz (canlı adreste 1–1.000, yerel demoda 1–5.000; varsayılan 3) ve **Başlat** düğmesine bas. Tüm istekler aynı anda paralel olarak gönderilir ve tamamlandıkça canlı listelenir. Yönlendirmeler izlenmez; yanıt başına 15 saniye ve en fazla 2 MiB okuma sınırı uygulanır.
4. **İstekler** bölümünde her yanıtın süresini ve durum kodunu, **Karşılaştır** bölümünde aynı senaryonun önceki sonucuna göre farkını incele. P95 değeri 800 ms ise ölçülen sürelerin %95'i en çok 800 ms sürmüştür. Yalnız HTTP istekleri ölçülür; gerçek tarayıcıların indirdiği ek dosyalar ve betikler kapsam dışıdır.

**Durdur** veya **Esc** ölçümü durdurur. İstek ayrıntılarını oturumu kapatmadan HTML veya CSV olarak al. **Özeti sakla** ile özetin program yedeğine girmesini sağlayabilirsin.

### Sonucu nasıl okumalıyım?

| Ekrandaki sonuç | Ne anlama gelir? |
| --- | --- |
| Üç HTTP 200 | Üç istek de başarılı yanıt aldı. Daha uzun gözlem için istek sayısını artırabilirsin. |
| P95 800 ms | Yanıtların %95'i en çok 800 ms içinde tamamlandı. Yavaşlayan istekleri **İstekler** listesinde süreye göre sıralayarak görebilirsin. |
| HTTP 429 | Sunucu istekleri sınırladı. Ölçüm durur. Yeniden denemeden önce sunucunun bekleme süresine uy. |

Karşılaştırma için aynı adresi ve istek sayısını koru.

## Notlar içinde tablo

Notlar panelinde klasörü seçip **+ → Yeni tablo** komutunu kullan. Adı gir ve **Oluştur** düğmesine bas. Uzantıyı program ekler. Aynı menüde **Yeni not** seçeneği de var. Tablo açıldığında **Ad**, **Değer** ve **Açıklama** sütunları hazırdır. Boş bir hücreye tıklayıp doğrudan yazabilirsin.

**Dosya → Yeni tablo** ile adsız bir tabloda çalışmaya başla. İlk kayıtta Ctrl+S ile konum seç. **Klasörler** panelinde bir klasöre sağ tıklayıp **Yeni tablo** ile dosyayı doğrudan o dizinde oluşturabilirsin. Üstteki artı işaretli sayfa yeni dosya, artı işaretli klasör yeni klasör oluşturur. Alt satırdaki yol parçalarına tıklayarak üst dizinlere gidebilirsin.

- **Arama** için Ctrl+F ile **Ara ve filtrele…** alanına geç. **Tüm sütunlar** listesinden istersen tek bir sütun seç. Sayaç eşleşen ve toplam satır sayılarını gösterir. **Temizle** arama, sütun filtresi ve sıralamayı sıfırlar.
- Yalnızca tanımlı sütunlar görünür. **+ Sütun** ile sağa bir sütun ekleyebilirsin. Daha geniş bir alan yapıştırdığında gereken sütunlar otomatik eklenir. Son sütunda Tab bir sonraki satırın başına, ilk sütunda Shift+Tab önceki satırın sonuna geçer.
- **+ Satır** tablonun sonuna ekler. Araya eklemek, taşımak veya silmek için başlığa ya da satır numarasına sağ tıkla. Ctrl+Z son işlemi geri alır, Ctrl+Y yineler.
- **Sütun ayarları** ile başlığı, türü ve genişliği düzenle. Sütunun sağ kenarını sürükleyerek genişliğini değiştirebilir, kenara çift tıklayarak içeriğe sığdırabilirsin. Sıralamak için sütun başlığına tıkla.
- **Düzenlemek** için F2 veya çift tıklamayı kullan. Enter aşağı, Tab sağa, Shift ile ikisi de ters yönde ilerler. Esc değişiklikten vazgeçer. Hücreden çıkınca geçerli değişiklikler kaydolur.
- **Çoklu seçim** için sürükle veya Shift ile seç. Ctrl+C ve Ctrl+V ile birden fazla hücre kopyalayıp yapıştır. Örneğin C2'ye `=A2*B2` yaz ve sağ alt köşeyi aşağı çek. C3'te `=A3*B3` oluşur. `=TOPLA(C2:C10)`, `=ORTALAMA(C2:C10)`, `MIN`, `MAX` ve `SAY` kullanılabilir. Eşittir işaretiyle başlayan düz metin için başa tek tırnak ekle.
- **Renk** menüsünden seçili hücreleri renklendir. **Dışa aktar** görünür satırları yeni bir XLSX, CSV veya TSV dosyasına yazar. Filtre varken tüm satırları da seçebilirsin. Çıktı şifresizdir. Formüllerin sonuçları aktarılır. Bağlantı ve kasa sütunları ile hücre biçimleri dışarıda kalır.
- Yeni tablolar `.table` uzantısını kullanır. İlk kayıttan sonra düzenlemeler otomatik kaydedilir. Sınırlar 100.000 satır, 128 sütun ve 64 MiB’dir. **Farklı kaydet** bağımsız bir tablo oluşturur. Yeni bir dosya adı seç.
- Eski `.nptab` dosyasını açabilirsin. **.table olarak kaydet** ile yeni kopyayı oluştur. Eski dosya değişmez ve içindeki açık metin yerinde kalır. Kopyayı kaydetmeden önce yapılan düzenlemeler bellektedir.
- Parolasız tablolar Not Defteri’nde düz metin olarak okunmaz. Dosyanın içinde açma anahtarı da bulunduğu için bu seçenek gizlilik sağlamaz. İstersen kaydedilmiş tabloda **••• → Parola ekle** ile en az sekiz karakterli bir parola belirle. **Kilitle** ile ekranı kapatabilir, mevcut parolayı girerek **Parolayı kaldır** komutunu kullanabilirsin. Parola unutulursa kurtarılamaz. Parolaları saklamak için uygulamanın kasasını kullan.
- **••• → Önceki sürümü ayrı kaydet** son düzenlemeden önceki durumu yeni bir dosyaya çıkarır. En fazla bir önceki düzenleme tutulur. Büyük değişikliklerde ve parola değiştiğinde bu kayıt bulunmayabilir. Notlar içindeki tablolar şifreli profil yedeğine girer. Dışarıdaki tablo dosyalarını ayrıca yedekle.

## İki dakikada dene

1. Windows Gezgini’nden bir veya birkaç metin dosyasını sekme alanına bırak. Kodun üzerine bırakırsan dosyanın tam yolu eklenir. Açık dosyayı tekrar bıraktığında mevcut sekmeye geçilir. Klasörü bıraktığında sol panelde açılır. Bağlı FTP paneli dosya yüklemek içindir.
2. Birkaç satırı seç. Tab ile içeri al, Shift+Tab ile geri çıkar. Seçimin bittiği satırın ilk karakterinden önce durursan son satır aynı kalır. Ctrl+Z ve Ctrl+Y ile geri alıp yinele.
3. Aynı kelimeyi birkaç yerde yaz. Birini seçip Ctrl+F2 veya Ctrl+Shift+L kullan. Shift ile sağa veya sola ilerle. Her imlecin seçimi birlikte değişir. İmleç sayısı kadar satır yapıştırırsan her biri farklı satırı alır.
4. Ctrl+Shift+P ile komut paletini aç. “Doğal sıralama” veya “JSON” ara. Oklarla seçip Enter ile çalıştır. Metin işlemleri seçim varsa seçime, yoksa belgenin tamamına uygulanır.
5. Ctrl+F ile sağ üstteki arama alanını aç. Mevcut sorgu seçilir. Yeni aramayı doğrudan yazabilirsin. Bu özellik büyük dosyalarda da çalışır.
6. Ctrl+Alt+F3 ile gelişmiş aramayı aç. Örneğin Regex seçiliyken `ürün-(\d+)` ara ve değiştirme alanına `stok-$1` yaz. Aramayı çalıştır. Önizlemeyi kontrol ettikten sonra Tümünü değiştir’i kullan.

## Notları klasörlerde grupla

1. **Notlar** panelinde üstteki klasör düğmesine bas. Bir ad yazıp Enter’a bas. Bu düğme ana düzeyde klasör oluşturur. Alt klasör için mevcut klasöre sağ tıkla ve **Yeni klasör** seç.
2. Klasör seçiliyken **+** ile o klasörde not oluştur. Mevcut bir notu klasöre sürükle veya sağ tıkla ve **Klasöre taşı** menüsünden hedefi seç. Klasör dışına çıkarmak için **Ana liste** seç. Notun ilk satırını görmek için imleci adının üzerine getir.
3. Klasöre tıklayarak açıp kapat. F2 adını değiştirir. Bir klasörü başka bir klasöre sürüklediğinde alt klasörleri de taşınır. Arama kapalı klasörlerde de çalışır. Aramayı temizleyince önceki görünüm geri gelir.

Bu klasörler notları panelde gruplar. Diskteki Markdown dosyalarının yolları değişmez. **Klasörü kaldır** işlemi alt klasörleri de kaldırır ve içlerindeki notları ana listede korur. Normal not silme komutu dosyayı siler. Klasör düzeni ve notlar şifreli yedeğe dahildir.

## Hızlı Erişim

Alt çubukta Aktarımlar’ın yanındaki dört kareye tıkla. Hızlı Erişim tek sekmede açılır. PROGRAMLAR veya KLASÖRLER grubunu seçip masaüstünden bir ya da birkaç kısayol, dosya veya klasör bırak. Alt çubuktaki simgeye de bırakabilirsin. Ekleme sırasında program çalıştırılmaz.

**Alt+Space** ile Hızlı ara penceresini aç. Bu tuşu başka bir program kullanıyorsa otomatik ayar **Ctrl+Alt+Space** tuşunu dener. Etkin kısayol Hızlı Erişim’deki **Hızlı ara** düğmesinde görünür.

- Bir ad veya grup yaz. Hızlı Erişim eşleşmeleri yıldız ve grup adıyla en üstte çıkar. **Enter** açar, **Ctrl+Enter** klasörde gösterir, **Esc** kapatır. Dosya sonucuna sağ tıklayarak etkin gruba ekleyebilirsin.
- **Hızlı ara → ⚙** altında grupları, kısayolu, dosya geçmişini ve kapsamı seç. İstersen yalnızca Hızlı Erişim’de ara. **Çalıştır** ile bir program adı veya komut gir.
- Standart klasörler Masaüstü, Belgeler ve İndirilenler’dir. **Dosyalar ve klasörler → + Klasör** ile başka yerel klasörler ekle. **Yenile** ile dizini yeniden oluştur. Yerel dizin 200.000 öğeyle sınırlıdır. Çalışan WinRust disk dizinleri varsa onların sonuçları da eklenir.
- İçerik araması için `text:teklif *.txt` yaz. Dosya adlarını veya yollarını sonuçlardan çıkarmak için ayarlardaki listeye satır başına bir tane yaz.

- **Aç ve bul** — Tek tıkla aç. Ad, grup veya yol aramak için arama alanını kullan. **Liste** görünümü uzun adları ve konumları gösterir. **Simgeler** ile ızgaraya dön.
- **Sırala** — Geçerli grubun tamamını ada, türe veya uzantıya göre sırala. Örneğin Dosya2, Dosya10’dan önce gelir. İstersen sırayı ters çevir. Sıralama bir kez uygulanır, sonrasında elle düzenleyebilirsin.
- **Tüm türler** — Yalnızca klasörleri, programları, belgeleri veya başka bir türü göster. Windows kısayolunun hedefi tanınırsa hedefin türü kullanılır. Tanınamayanlar Kısayollar altında kalır.
- **Çoklu seçim** — **Seç** düğmesine ya da simgenin sol üst kutusuna tıkla. **Ctrl+tık** tek tek, **Shift+tık** aralık seçer. **Tümünü seç** ve **Tersini seç** yalnızca görüntülenen sonuçları etkiler. **Esc** seçimden çıkar.
- **Taşı** — Seçtiklerini bir grup başlığına sürükle veya **Seçimden grup** ile yeni bir grup oluştur. Mavi çizgi, grupta hangi araya bırakacağını gösterir. Grup başlıklarını da sürükleyerek sıralayabilirsin.
- **Kaldır** — **Delete** yalnızca seçili kayıtları Hızlı Erişim’den çıkarır. Asıl dosyalar yerinde kalır. **F2** tek kaydın görünen adını değiştirir. Sağ tık menüsünden bir kaydın hedefini değiştirebilirsin.
- **Geri al ve yinele** — Hızlı Erişim’de **Ctrl+Z**, **Ctrl+Y** veya üstteki düğmelerle son 20 değişikliği geri alıp yinele. Bu geçmiş oturumla sınırlıdır. Kısayollar, grup sırası ve liste görünümü yeniden açıldığında korunur.

Örneğin bir grup içindeki tüm klasörleri ayrı bir gruba taşımak için **Tüm türler → Klasörler → Seç → Tümünü seç → Seçimden grup** adımlarını izle. Gruba ad verip Enter’a bas.

## Markdown araçları

Metni seçip altı renkli **A** ile yazı rengini, renkli zeminli **A** ile arka planı seç. Hazır renklerden birine tıkla veya özel renk seçip **Uygula**’ya bas. **Seçim** belgede saklanır. **Panel** tüm Markdown ve düz metin sekmelerinin görünümünü değiştirir. Bir rengi kaldırmak için aynı menüde **Sıfırla**’yı kullan.

Sola, ortaya ve sağa hizalama seçili satırlara veya imlecin bulunduğu satıra uygulanır. Hizalamayı Önizleme veya Bölünmüş görünümde kontrol et. Dar pencerede hizalama tek düğmede, tablo, kod bloğu, alıntı ve çizgi ise **+** altında toplanır. Belgeye kaydedilen renk ve hizalama HTML etiketleri kullanır. Başka Markdown görüntüleyicileri bu biçimleri kaldırabilir.

## Bildirim alanı

Windows’ta **X** veya **Alt+F4** pencereyi gizler. Saatin yanındaki Notepad. simgesine veya görev çubuğuna sabitlediğin uygulama simgesine tıklayarak aynı pencereye geri dön. Açık sekmelerin ve seçili belgen korunur. Yeni boş sekme için **Ctrl+N** kullan. Gerekirse gizli simgeler okuna bak. Tamamen çıkmak için simgeye sağ tıklayıp **Çıkış**’ı seç. **Ayarlar → Kapatınca bildirim alanına küçült** seçimini kaldırırsan pencere eskisi gibi kapanır.

## PHP işlevlerini yazarken tamamla

PHP dosyasında `file_` yaz. İlk üç öneri `file_get_contents`, `file_put_contents` ve `file_exists` olur. `file_p` yazıp **Tab** tuşuna basarsan `file_put_contents($filename, $data)` eklenir. Seçili ilk alanın yerine `'rapor.txt'` yaz, **Tab** ile ikinci alana geç, `$icerik` yaz ve son **Tab** ile parantezin dışına çık. Var olan parantezler korunur.

- **Alt+Space** Hızlı ara penceresini açar. Grupları düzenlemek için alt çubuktan Hızlı Erişim’i aç.
- **Ctrl+Shift+Space** önerileri elle açar. Oklarla veya fare tekerleğiyle gez. **Esc** listeyi kapatır. **Ctrl+Z** eklenen şablonu geri alır.
- PHP 8.4 kataloğu çevrimdışı çalışır. Sunucundaki PHP sürümü ve etkin eklentiler farklı olabilir. `PDO::` yazarken sınıfa ait sabitler ve statik yöntemler önerilir. Yakında `$db = new PDO(...)` gibi bir atama varsa `$db->prep` yazınca `prepare` da önerilir. Tür çıkarımı basit atamalarla sınırlıdır.
- **Ctrl+Alt+O** ile dosyadaki, **Ctrl+Alt+T** ile projedeki simgeleri ara. İlk proje araması dizini arka planda hazırlar. PHP önerileri bu taramayı beklemez.

## Tek tuşla kodu biçimlendir

Yeni bir sekme aç. `{"ürün":"Çay","adet":2}` yapıştır ve **Alt+F6** tuşlarına bas. Dosyayı kaydetmeden JSON düzenini görürsün. Dil algılanmazsa durum çubuğundan dili seç.

- **Alt+F6**, **Shift+Alt+F**, **Ctrl+Alt+F** ve kod çubuğundaki **{ }** aynı işlemi başlatır. Seçim varsa yalnızca seçili blokları, yoksa tüm belgeyi düzenler. Eksiksiz ifadeleri seç. **Ctrl+Z** tek adımda geri alır.
- **Ayarlar → Kod biçimlendirme** bölümünde tüm diller veya açık dosyanın dili için girintiyi belirle. Destekleyen biçimlendiricilerde hedef satır genişliğini ayarla. Projede bulunan `.editorconfig` ve JSON biçimindeki `.prettierrc` veya `.prettierrc.json` dosyalarının girinti ve genişlik seçenekleri okunabilir. Sekmede açıkça seçilen girinti önceliklidir.
- **Kaydederken biçimlendir** başlangıçta kapalıdır. Açtığında desteklenen kod dosyalarında **Ctrl+S** önce belgenin tamamını düzenler. İşlem başarısız olursa kaydetmeden önce uyarıyı kontrol et. Biçimlendirmeden kaydetmek için ayarı kapat. Uzak dosyalar da normal kaydetme ve çakışma denetimlerinden geçer.
- **Tab** ile HTML’de `ul.menu>li*3>a`, CSS’te `p20` gibi kısaltmaları aç. **Kod parçacıklarım** bölümüne ad ve şablon yaz. Örneğin JavaScript’te `yazdir` adına `console.log(«değer»);` kaydet. İsmi yazmaya başlayıp öneriyi seç, Tab ile alanlar arasında ilerle.
- **Tek tık** imleci yerleştirir ve görünür satırlarda aynı adlı değişkenleri veya fonksiyonları sarıyla vurgular. **Çift tık** adı seçer. PHP’de `$ip` ve `$ip_adresi` ayrı değerlendirilir.
- **Ctrl** basılıyken adın üzerine gel. Fare işaretçisi ele dönüşür ve adın altı çizilir. **Ctrl+tık** veya **F12** ile tanıma git. Tek tanım başka bir proje dosyasındaysa o dosya açılır. Birden fazla aday varsa listeden seç. Doğrudan tanıma Ctrl+tık yaparak kullanımları görebilirsin.
- **Shift+F12** sözcüğün geçtiği satırları arar. Yorumlar ve aynı adlı başka değişkenler de eşleşebilir. **Alt+F12** tanım önizlemesini, **Ctrl+Shift+M** sorun listesini açar.
- **</> → Böl** menüsünden sağa veya aşağıya ikinci görünüm aç. Listeden bir sekme seç. Bir satıra tıklayınca o dosyada düzenlemeye geçersin. **×** yalnızca ek görünümü kapatır.

### Hangi diller nasıl düzenlenir?

| Dosya türü | Yerleşik işlem |
| --- | --- |
| JavaScript / JSX, TypeScript / TSX, PHP, HTML, Vue, CSS, SCSS, Less, XML, JSONC, YAML, Kubernetes, GraphQL | Prettier ve eklentileri. PHP içindeki eksiksiz HTML bölümlerinin script ve style içerikleri de işlenir. |
| SQL | Kod çubuğunda SQL, MySQL, PostgreSQL, SQLite ve T-SQL bulunur. Genel SQL, PostgreSQL ve T-SQL için uygun sorgularda yerleşik hızlı biçimlendirme denenir. Diğer sorgular SQL Formatter ile işlenir. |
| JSON, C, C++, C#, Java, Rust, Go, Python | Sözdizimi ağacına göre boşluk ve girinti düzeni. Özel biçimlendiricilerin tüm stil kurallarını uygulamaz. JSON’da yinelenen alanlar ve büyük sayılar korunur. |
| Kotlin, Swift, Dart, R, Perl, Scala, PowerShell, Nginx, Groovy, Zig, Bash, Ruby, Lua, Elixir, Julia, CMake, Apache, LaTeX, Pascal, Visual Basic, Clojure, Batch | Çok satırlı yapılarda yalnızca blok girintisi. Karmaşık dizgilerde veya eşleşmeyen bloklarda işlem durabilir. |
| Markdown | Mevcut Markdown biçimlendiricisi. |
| Diğer kod dilleri | Biçimlendirme destekleyen etkin bir dil sunucusu gerekir. |

Basit PHP ve JavaScript atamalarıyla kısa CSS kuralları için hızlı biçimlendirme kullanılır. Prettier desteklediği dillerde JSON biçimindeki proje ayarlarından `singleQuote` ve `semi` seçeneklerini de okuyabilir.

**İsteğe bağlı araçlar.** Kod biçimlendirme ayarlarında açık dosyanın dilini seç. Rust için rustfmt (2024), Python için Ruff, Go için gofmt, C, C++, C# ve Java için clang-format seçebilirsin. Yalnızca güvendiğin bir çalıştırılabilir dosyayı seç. Seçim bu oturum boyunca geçerlidir. Araç bütün yerel belgeyi işler. Seçili bloklar ve FTP/SFTP dosyaları yerleşik biçimlendiriciyi kullanır.

Tüm belgeyi biçimlendirme sınırı 4 MiB’dir. Daha büyük bir dosya normal düzenleyicide açıksa sözdizimi ayrıştırıcısı olan dillerde toplam 256 KiB’a kadar eksiksiz bloklar seçebilirsin. En çok 256 seçim desteklenir. Parçalı büyük dosya modunda biçimlendirme kapalıdır. İşlem sırasında yazmaya devam edersen eski sonuç uygulanmaz. **Esc** ile iptal edebilirsin. Otomatik düzenleme sözdizimi denetiminin veya projenin testlerinin yerini tutmaz.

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

Yerel bir dosyanın sekmesine sağ tıklayıp **Klasörde göster** seçeneğini kullanırsan Windows Dosya Gezgini dosyayı seçerek açılır. Sekmeye çift tıklarsan Notepad. içindeki **Klasörler** paneli dosyaya kadar genişler. Uzak dosyalarda **Sunucuda göster** ilgili hesaptaki konuma gider. Adsız sekmenin adına çift tıklayarak taslağa ad verebilirsin.

**Son dosyalar** ve **Taslaklar** panellerinde dosya adının altında klasör adı küçük, gri yazıyla görünür. Tam yolu okumak için fareyi dosyanın üzerinde beklet. Klasörün sağ tık menüsündeki **Yeni dosya** ile `notlar.md`, `index.php` veya uzantısız bir dosya oluşturabilirsin.

Yerel veya uzak bir klasörün üzerine gel ve **F5** tuşuna bas. Fare başka bir klasörün üzerinde değilse klavye odağındaki klasör yenilenir. Metin düzenlerken **F5** tarih ve saat ekler.

## Yan panelleri yerleştir ve dosya aktar

İlk açılışta **Klasörler**, **Son dosyalar** ve **Taslaklar** solda, **FTP/SFTP** ve **SSH** sağda yer alır. Daha önce kaydettiğin düzen korunur.

Sekmeleri sıralamak için yukarı veya aşağı sürükle. Karşı tarafa geçirmek için sekmeyi pencerenin diğer kenarındaki mavi alana bırak veya sağ tıklayıp **Sağa taşı** ya da **Sola taşı** seçeneğini kullan. Örneğin solda **FTP/SFTP**, sağda **Klasörler** açık kalabilir. İğne iki paneli birlikte sabitler.

Panelin editöre bakan kenarını sürükleyerek genişliğini ayarla. Ayırıcıya çift tıklayarak varsayılan genişliğe dönebilirsin. Uygulama sekme sırasını, konumları ve iki kenarın genişliğini saklar.

Bir dosya veya klasörü karşı paneldeki hedef klasöre bırak. Yerelden sunucuya yüklenir, sunucudan yerele indirilir. Kaynak yerinde kalır. Klasör yüklemelerinde `.env`, `.git`, `.ssh` ve özel anahtar dosyaları gibi hassas içerikler atlanır.

## FTP/SFTP’de klasör bul

Listede **.. Üst klasör** satırına tıklayarak bir üst klasöre geç. Daha üst klasörleri görmek için yanındaki oku aç ve gitmek istediğin yolu seç. Kök dizindeyken bu satır görünmez.

Arama alanına adın bir bölümünü yaz. Arama, sunucudan daha önce yüklenen açık klasörleri tarar. Alt öğe eşleşirse ona giden klasörler de görünür. Eşleşen klasöre tek tıklarsan arama metni kalır ve o klasörün tüm görünür içeriğini gezebilirsin. Çift tıklarsan klasör yeni başlangıç konumu olur ve filtre temizlenir.

Filtreyi kaldırmak için arama kutusunun yanındaki **×** düğmesine tıkla veya kutudayken **Esc** tuşuna bas. Açtığın klasörler açık kalır. Noktayla başlayan dosya ve klasörler için `.*` kutusunu işaretle.

## Yerel klasörü sunucuyla eşleştir

1. **Klasörler** panelinden tek bir klasörü **FTP/SFTP** panelindeki hedefe sürükle. Örneğin `magaza` klasörünü `/www` üzerine bırakırsan uzak yol `/www/magaza` olur.
2. Hesabı ve iki yolu kontrol et. **Bir kez yükle** sonraki kayıtları göndermez. **Yerel klasörle eşleştir** seçeneği ilk aktarım başarılı olunca izlemeyi başlatır. Aynı adlı dosyalar için verdiğin kararlar ilk yüklemeyi kapsar.
3. Notepad. açıkken `magaza/css/site.css` dosyasını kaydettiğinde uygulama `/www/magaza/css/site.css` dosyasının üzerine tekrar sormadan yazar. Yerel klasöre ya da alt klasörüne tıklarsan sunucudaki karşılığı açılır.
4. Uygulama kapalıyken yaptığın değişiklikleri göndermek için dosyaya veya klasöre sağ tıklayıp **FTP’ye gönder** seçeneğini kullan. **Aktarımlar** panelinde kaynağı ve hedefi incele.
5. **FTP/SFTP → Eşleşmiş klasörler** menüsünden duraklat, sürdür veya eşleşmeyi kaldır. Eşleşmeyi kaldırmak dosyaları silmez.

**✓ Otomatik yükleme** görünürken yeni oluşturulan, klasöre kopyalanan ve düzenlenen dosyalar da gönderilir. Hesap satırını daraltmak izlemeyi durdurmaz. **Bağlantıyı kes** veya **Kapat ve bağlantıyı kes** ile durdurduğun izleme, aynı hesaba tekrar bağlanıp klasör listesi yüklenince başlar. Elle duraklattığın eşleşmeler için **Sürdür** seçeneğini kullan. İzleme kapalıyken eklenen dosyaları **FTP’ye gönder** ile aktar. Bu sırada silinen dosyalar sonradan sunucudan silinmez.

Aktarım tek yönlüdür. Yerelde sildiğin dosyalar varsayılan olarak sunucuda kalır. Eşleştirirken veya **FTP/SFTP → Eşleşmiş klasörler** menüsünden ilgili klasör için **Yerelde sildiğim dosyaları sunucudan da sil** kutusunu işaretlersen sonraki dosya silme işlemlerin sunucuya da yansır. Sunucudan silme kalıcıdır. Bu ayar klasörleri topluca silmez. Uzak değişiklikler otomatik indirilmez. Eşleştirmeden önce klasördeki hassas dosyaları kontrol et.

## Sunucudaki dosyayı kaydet

FTP/SFTP sekmesini gizleyip yeniden açtığında veya başka bir yan sekmeden geri döndüğünde aynı hesap, klasörler, filtre, seçili satır ve kaydırma konumu korunur. Bu görünüm açık uygulama oturumu boyunca saklanır. **Bağlantıyı kes** seçeneği ve aktarım panelini kapatmak bağlantıyı sonlandırır.

Yeni bir belgeyi veya yerel bir metin dosyasını göndermek için **Dosya → FTP/SFTP’ye kaydet…** seçeneğini kullan. Aynı seçenek **FTP/SFTP** menüsünde ve sekmenin sağ tık menüsünde de bulunur. Hesabı seç, önerilen klasörü kontrol et ve dosya adını uzantısıyla yaz. Daha önce listelenen klasörlerden birini seçebilir veya sunucudaki klasörün tam yolunu girebilirsin. Editördeki güncel metin, kaydedilmemiş değişiklikler dahil, belgenin karakter kodlamasıyla gönderilir. Hedefte aynı adlı dosya varsa ne yapacağını seçebilirsin.

**Düzenlemeye sunucuda devam et** yeni, adsız belgelerde açıktır. Yükleme başarılı olunca sekme sunucudaki dosyaya bağlanır. Yerel dosyalarda seçenek başlangıçta kapalıdır. Bu durumda sunucuya bir kopya gönderilir ve **Ctrl+S** yerel dosyayı kaydetmeye devam eder.

FTP, FTPS veya SFTP üzerinden açtığın dosyada **Kaydet** ya da **Ctrl+S** değişiklikleri doğrudan dosyanın açıldığı hesaba ve konuma gönderir. Yan panelde başka hesaba geçmiş olsan da hedef değişmez. Sunucudaki dosya bu sırada değişmişse kayıt durur. **Yerel kopya kaydet** ile düzenlemelerini koruyup iki sürümü karşılaştırabilirsin. Birden çok öğe birlikte gönderildiğinde veya doğrudan hassas bir dosya seçildiğinde aktarım öncesinde onay istenir.

## Dosyaları tek sekmede önizle

Klasörler, klasör araması, Son Dosyalar veya Taslaklar listesinde bir dosyaya tek tıkla. Eğik yazılan sekme adı, dosyanın geçici olarak açıldığını gösterir. Başka bir dosyaya tek tıkladığında aynı sekmede o dosyayı görürsün. Açık başka bir sekmeye geçersen önizleme kapanır.

Dosyayı açık tutmak için listedeki adına veya sekme başlığına çift tıkla. İlk düzenleme de sekmeyi kalıcı yapar. Değişikliği geri alsan bile sekme açık kalır. Zaten açık olan kalıcı sekmeler tek tıklamayla önizlemeye dönüşmez. Kendiliğinden kapanan önizlemeler **Ctrl+Shift+T** geçmişine eklenmez.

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
| Alt+F6 / Shift+Alt+F / Ctrl+Alt+F | Kodu biçimlendir |
| Ctrl+Alt+O / Ctrl+Alt+T | Dosyada veya projede simge ara |
| Ctrl+Alt+Shift+V / Ctrl+Alt+V | Girintiyi değiştirmeden yapıştır / pano geçmişini aç |
| Ctrl+Shift+P / Ctrl+Alt+P | Komut paleti / Markdown paragrafı |
| Ctrl+Alt+F3 | Gelişmiş arama |
| Ctrl+Shift+F | Dosya ve klasörleri ada göre ara |
| Alt+Space | Hızlı ara |
| Ctrl+Shift+Space | Kod veya SQL önerilerini aç |
| F5 | Klasörü veya DB’de etkin tabloyu yenile, metin editöründe tarih ve saat ekle |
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

FTP, FTPS veya SFTP panelinde bir klasöre sağ tıklayıp **Yeni dosya** veya **Yeni klasör** seç. Açık dizinde oluşturmak için dizin yoluna ya da listenin boş alanına sağ tıkla. Yeni dosyanın adını yazıp **Kaydet** düğmesine tıkla veya Enter tuşuna bas. Yeni dosya sunucuda oluşturulur ve düzenlemek için açılır. Mevcut bir dosyayı değiştirmek için o dosyayı aç.

## Adres çubuğu ve favoriler

**Klasörler**, **FTP**, **FTPS** ve **SFTP** panellerinde adresin bir bölümüne tıklayarak doğrudan o klasöre gidebilirsin. Örneğin `D:\siteler\ornek-site` yolunda **siteler** adının sağındaki oka tıkla ve listeden başka bir proje seç. Uzun adreslerde **…** ile diğer üst klasörleri aç. Uzak klasörlerin listesi ok açılınca ilgili hesaptan istenir. Sunucuda listeleme izni gerekir. Listeyi açmak geçerli konumu değiştirmez.

Yerel panelde **Alt+D** tuşlarına bas veya adresin sonundaki boşluğa tıkla. Yerel yol veya `\\sunucu\paylaşım` adresini yaz. Önerilerden bir klasör seçebilir, **Enter** ile gidebilir ya da **Esc** ile vazgeçebilirsin. Tam yolu kopyalamak için adrese sağ tıkla.

**Üst klasör**, **Yenile**, **Favoriler** ve **…** araç çubuğunda yer alır. Klasör ağacında **Alt+Sol** ve **Alt+Sağ** ile oturum içindeki konumlara dönebilirsin. **… → Klasör görünümü** menüsünden gizli öğeleri, dosya uzantılarını, bağlantı çizgilerini, sabit favorileri ve alt klasör aramasını açıp kapatabilirsin. Aramayı temizlemek için imleç arama alanındayken **Esc** tuşuna bas.

FTP, FTPS ve SFTP panellerinde ilk düğme üst klasörü açar. Yerel klasörlerde olduğu gibi yolu tıklayabilirsin. Başka bir yol yazmak için adresin sonundaki boşluğa tıkla veya **… → Adresi düzenle** seçeneğini kullan. Enter ile git, Esc ile vazgeç. Dosya ve klasör yükleme işlemlerine **…** menüsünden de ulaşabilirsin. Salt okunur hesaplarda yükleme ve yeni öğe oluşturma gösterilmez. Arama, sunucudan daha önce listelenen klasörlerde çalışır.

## Favorileri düzenle

**Klasörler** veya **FTP/SFTP** panelinde klasörü yıldıza sürükle ya da klasöre sağ tıklayıp **Favorilere ekle** seçeneğini kullan. Açık klasörü eklemek için yıldız menüsündeki ilk seçeneğe tıkla.

**Yıldız → Favorileri yönet** penceresinde ilgili adın veya grubun üzerine tıklayıp yaz. Grup adını aynı verdiğin kayıtlar yıldız menüsünde bir araya gelir. **Sabitle** işaretli klasörler arama alanının altında tek tıkla açılır. Satırı solundan sürükleyerek veya oklarla taşı. Sıralamak için aramayı temizle.

**Kaldır** yalnızca favori kaydını listeden çıkarır. Yanlışlıkla kaldırdıysan **Kaldırmayı geri al** seçeneğini kullan. **Kaydet** tüm düzenlemeleri uygular. **İptal** veya Esc bu penceredeki değişiklikleri bırakır. Uzak klasörler her sunucu hesabı için ayrı tutulur. Görünen adı değiştirmek yerel veya uzak klasörün adını değiştirmez.

## Klasörlerde seçim ve sürükleme

**Klasörler** veya **FTP/SFTP** listesinde bir satırı seç. **S** tuşuna her basışında adı S ile başlayan bir sonraki dosya veya klasöre geçersin. Listenin sonunda başa dönersin. Hızlıca `si` yazarsan `siteler` gibi bu harflerle başlayan bir ad seçilir. Bir saniye bekleyince yeni bir arama başlar. Seçtiğini açmak için **Enter** tuşuna bas.

Klasör ağacında **↑** ve **↓** tuşlarıyla bir satır seç. **→ Sağ ok** klasörü genişletir ve ilk öğeyi seçer. **← Sol ok** üst klasörü seçer. Listenin en üst düzeyinde sol ok, araç çubuğundaki **Üst klasör** düğmesiyle aynı işi yapar. Boş klasörde seçim yerinde kalır. Ok tuşlarıyla gezerken dosyalar açılmaz.

**Ctrl** ile tek tek, **Shift** ile aralık seç. Boş alandan sürükleyerek birden fazla satırı işaretleyebilirsin. Klasör ağacında odak bir satırdayken aşağıdaki tuşları kullanabilirsin.

| Tuş | İşlem |
| --- | --- |
| Ctrl+A | Görünen listedeki öğeleri seç |
| Ctrl+X, Ctrl+C, Ctrl+V | Kes, kopyala, yapıştır |
| Ctrl+D | Aynı klasörde numaralı kopya oluştur |
| Ctrl+Shift+N | Yeni klasör oluştur |
| Ctrl+Z, Ctrl+Y | Desteklenen yerel işlemi geri al, yinele |
| Alt+←, Alt+→, Alt+↑ | Önceki klasör, sonraki klasör, üst klasör |
| Alt+Enter | Windows özelliklerini aç |
| Delete, Shift+Delete | Geri Dönüşüm Kutusu'na taşı, onayla kalıcı sil |

Yerel dosyayı aynı sürücüde taşırsın. Farklı sürücüye sürüklediğinde kopyalanır. **Ctrl** kopyalar, **Shift** taşır, **Alt** kısayol oluşturur. Sağ fare tuşuyla sürüklediğinde işlemi bıraktığın yerde seçebilirsin. Yeni kopyaları ve aynı sürücüde doğrudan taşınan öğeleri geri alabilirsin. Sonradan değiştirilmiş bir kopya geri alınırken silinmez. Birleştirme, üzerine yazma, silme ve sunucu işlemleri bu geçmişe girmez.

Sürükleme sırasında renkli ipucunda işlemi ve hedefi kontrol et. Klasör satırı o klasörü, dosya satırı dosyanın bulunduğu klasörü, boş alan panelin kökünü hedefler. Kapalı klasörün üzerinde 700 ms bekleyince klasör genişler. Süreyi **… → Klasör görünümü** menüsünden değiştirebilirsin. Son kullanılan yerel klasörleri yıldız menüsünde bulabilirsin.

Yerel klasör ve sunucu arasında sürüklemek kaynağı korur. Tek dosyada **Shift** ile taşırsan ayrıca onay istenir. Kaynak ancak kopya SHA-256 ile doğrulandıktan sonra kaldırılır. Sunucudaki kaynak kalıcı olarak silinir. Klasörleri iki sistem arasında sürüklediğinde kaynak her zaman korunur.

## Aynı isimli dosyalar

Yerel kopyalamada ve bilgisayar ile sunucu arasında klasör aktarırken aynı adlı klasörler birleştirilir. Hedefteki diğer dosyalar korunur. İlk çakışmada **Tümünün üzerine yaz**, **Yalnızca daha yeniler** veya **Mevcutların tümünü atla** ile kalan çakışmalar için bir kez karar ver. **Sadece bu dosya** ile tek tek ilerleyebilirsin. Yeni dosyalar her durumda aktarılır. **İptal** tamamlanmış dosyaları geri almaz.

**Diğer seçenekler** altında iki kopyayı numaralandırarak saklayabilir, yalnızca SHA-256 değerleri farklı dosyaları aktarabilir veya eski dosyayı bilgisayarda yedekleyebilirsin. Yedeklerin klasörü pencerede gösterilir. Yedekler otomatik silinmez. Tarihler bilinmiyorsa **Yalnızca daha yeniler** o dosyayı atlar. Hesap düzenleme ekranından yükleme ve indirme için ayrı varsayılan kararlar belirleyebilirsin.

## Aktarım geçmişi

**Aktarımlar** paneli kapalıyken alt çubukta **Düzenle** düğmesinin solundaki **Aktarımlar** ile geçmişi aç. **Görünüm → Aktarımlar** da paneli gösterir veya gizler. Buradan gizlemek devam eden işleri durdurmaz. Paneldeki **×** ise önceki davranışını korur ve bağlantıyı keser.

Kaynak ve hedef yollarına tıklayarak ayrı ayrı kopyalayabilirsin. Durum simgesine tıklayarak satırı kopyala. Hata ayrıntısını görmek için simgenin üzerine gel. **Sorunlar** düğmesi, başarısız veya iptal edilen işlemler varsa görünür. Bu düğmeyle geçmişi süz, tüm kayıtlar için yeniden tıkla. Bekleyen işler her iki görünümde de kalır. Geçmiş panel gizliyken de tutulur. **Geçmişi temizle** düğmesine basınca veya program kapandığında silinir.

## İki sunucu ve klasör karşılaştırma

Bir hesaba bağlan. Diğer hesabın adına sağ tıklayıp **İkinci panelde aç** seçeneğini kullan. Paneller arasında sürüklediğinde dosyalar geçici bir yerel klasör üzerinden kopyalanır. Kaynağa dokunulmaz. Klasör yükleme kuralları burada da geçerlidir. Hassas dosyalar dışarıda bırakılır.

Sunucu panelinde yol satırına sağ tıklayıp **Yerel klasörle karşılaştır…** seçeneğini kullan. Karşılaştırma açık dizinin dosyalarını kapsar. Boyut ve tarih eşleşmesi tek başına dosyaların aynı olduğunu kanıtlamaz. **SHA-256 doğrula** gerektiğinde sunucudan içerik okur. Küçük metin dosyalarında **↔** ile farklı satırları görebilirsin. Aktarılacak dosyaları işaretleyip yönü seç. Karşılaştırma kendiliğinden dosya silmez.

Aynı hesap içinde bir dosyayı veya klasörü başka bir klasöre sürükleyerek taşı. Kopyalamak için bırakırken **Ctrl** tuşunu basılı tut. Sağ tık menüsünden veya **Ctrl+X** ve **Ctrl+C** ile de kesebilir ya da kopyalayabilirsin. Hedef klasörde **Yapıştır** veya **Ctrl+V** kullan. İşlemi onaylamadan önce kaynak ve hedef yollarını kontrol et.

Taşıma sunucuda yapılır. Kopyalama sırasında dosyalar geçici olarak bilgisayardan geçer. Klasör kopyasına gizli dosyalar ve boş alt klasörler de dahildir. Aynı adlı hedef varsa işlem durur.

## CMD’de klasör seçimi, kopyalama ve yapıştırma

**Ctrl+"** ile komut satırını aç. Klasörler panelinde bir klasör seçiliyse CMD orada başlar. Aksi durumda açık dosyanın klasörünü kullanır. Gizlediğin bir oturumu yeniden açarsan o oturum kaldığı yerden devam eder.

Metni fareyle seçip **Ctrl+C**, **Ctrl+Shift+C** veya sağ tıkla kopyala. Seçim yokken **Ctrl+C** çalışan komutu keser, sağ tık panodakini yapıştırır. Yapıştırmak için **Ctrl+V** ya da **Shift+Insert** de kullanabilirsin. Tek satır, Enter tuşuna basana kadar komut satırında kalır.

Birden fazla satır veya sonu satır sonuyla biten bir komut yapıştırırsan önizleme açılır. Komutları düzenleyebilir, **İptal** veya **Esc** ile vazgeçebilirsin. **Çalıştır** tüm satırları açık CMD oturumuna sırayla iletir. Bir komut hata verirse sonraki komutlar yine çalışabilir.

## Ses ve video oynatma

Klasörler panelinde MP3 veya MP4 gibi bir ses veya video dosyasına tıkla. Windows ilgili dosya türü için seçtiğin oynatıcıyı açar. Oynatma desteği o uygulamanın tanıdığı biçimlere ve codec’lere bağlıdır.

FTP, FTPS veya SFTP panelinde çift tıkla. Dosya önce geçici klasöre indirilir. Oynatma sırasında Notepad. sekmesini açık tut. **Windows’ta oynat** ile aynı kopyayı tekrar açabilir, **Yerel kopya kaydet** ile kalıcı olarak saklayabilirsin.

## Klasörde dosya bul

Klasörler panelindeki **Ara** kutusuna dosya veya klasör adının bir bölümünü veya uzantısını yaz. **Ctrl+Shift+F** imleci bu kutuya getirir. Tek bir alt klasörde aramak için klasöre sağ tıkla ve **Klasörde ara** seçeneğini kullan.

Örneğin `index.php` yazdığında her eşleşmenin altında klasör yolu görünür. Dosyayı açmak için adına veya yoluna tıkla. Bir klasör sonucuna tıkladığında ağaç o klasöre kadar genişler ve içeriği görünür. Aramayı temizleyip klasör ağacına dönmek için kutudayken **Esc** tuşuna bas veya **×** düğmesine tıkla.

Arama, dosyaların içeriğini okumadan alt klasörleri tarar. Bağlantılı dizinleri ve derleme klasörlerini atlar. Gizli dosyalar kapalıyken noktayla başlayan dizinleri de atlar. En fazla 2.000 eşleşme gösterir. Dosya içeriklerini taramak için **Ctrl+Alt+F3** ile gelişmiş aramayı aç.

## Büyük dosyalar

8 MiB ve üzerindeki dosyalarda büyük dosya modu devreye girer. Ctrl+F ile parça parça ara. Değişiklik için bölüm düzenlemeyi kullan. Tam belgeyi belleğe alan araçlar bu modda kapalıdır.
