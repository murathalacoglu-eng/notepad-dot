# Notepad. Veritabanı

## İlk üç deneme

1. **Bağlantı ekleyin.** Sağdaki **DB** sekmesine girin. İlk bağlantıda **Sunucuya bağlan**, **SQLite dosyası aç** veya **Yeni SQLite oluştur** düğmelerinden birini seçin. Gizliyse **Görünüm → Yan panel sekmeleri → VERİTABANI** yolunu kullanın. **＋ → SQLite dosyası aç** ile bir dosya seçin. Sunucular için **＋ → Yeni bağlantı** yolunu izleyin. Gerekiyorsa önce **Test et**, sonra **Kaydet ve bağlan** düğmesine basın.
2. **Örneği hazırlayın.** Yeni, boş bir SQLite dosyası seçin. **SQL** sekmesine [örnek stok betiğini](stok-ornek.sql) kopyalayın. **Ctrl+Shift+Enter** ile bir kez çalıştırın. DB ağacını F5 ile yenileyin.
3. **Bir satırı düzenleyin.** Ağaçta `urunler` tablosuna çift tıklayın. **Veri** bölümünde Defter satırındaki `stok` hücresini F2 ile açın. 18 yerine 20 yazıp Enter’a basın. Hücreden çıkınca yalnızca o alan kaydedilir. Değişiklikten vazgeçmek için hücreden çıkmadan Esc kullanın.

**Kontrol** · SQL sekmesinde aşağıdaki ifadeyi seçip Ctrl+Enter ile çalıştırın. Defter için 20, toplam stok için 86 görmelisiniz. SQL sonuçları salt okunurdur. Tekrar düzenlemek için **Veri** bölümüne geçin.

```sql
SELECT stok, (SELECT SUM(stok) FROM urunler) AS toplam
FROM urunler WHERE id = 101;
```

## Hücre mi, tablo yapısı mı?

**Veri** bölümünde alan adı üstte, veri tipi hemen altında görünür. Uzun TEXT ve MEDIUMTEXT değerlerinde hücrenin sağındaki okla çok satırlı düzenleyiciyi açın. Boş metin ile NULL farklı değerlerdir. Kaydetme hatası görürseniz hatayı inceleyin ve bekleyen değişiklikleri kontrol edin. Daha önce kaydedilmiş bir değeri düzeltmek için hücreyi yeniden düzenleyin.

**Yeni satır, silme ve toplu yapıştırma** işlemlerinde bekleyen değişiklikleri Ctrl+S ile gözden geçirin. Hedef tabloyu, eski ve yeni değerleri kontrol edip onaylayın.

**Sütunlar** bölümünde F2 ile adı düzenleyin, Insert ile yeni sütun ekleyin. **İndeksler** bölümünde normal veya benzersiz indeks ve alan sırasını seçin. **Kısıtlar** bölümünde ilişkileri inceleyin. Yıldızlı sekmede yapı değişiklikleri bekler. Oluşturulan SQL’i kontrol edip uygulayın veya vazgeçin. Kullanılabilen seçenekler motora ve yetkilere bağlıdır.

| Kısayol | Veri tablosunda |
| --- | --- |
| Ctrl+Q | Seçili değere göre süz |
| Ctrl+C / Ctrl+Shift+C | Hücreyi veya görünür başlıklarla birlikte kaydı kopyala |
| F5 | Etkin tabloyu yenile. DB ağacında ilgili dalı yeniler. |
| Sağ tık | Hücrede hızlı filtreyi, başlıkta sıralama, gizleme ve genişlik seçeneklerini aç |

## Yeni veritabanından ilk tabloya

1. Yeni bir yerel dosya için **DB → ＋ → Yeni SQLite oluştur** yolunu izleyin. Kodlamayı seçip **Kaydet ve bağlan** düğmesine basın. Var olan dosya korunur. Sunucuda oluşturmak için bağlantıya sağ tıklayıp **Yeni veritabanı** seçin.
2. Ağaçta silindir simgesi veritabanını gösterir. PostgreSQL'de önce şemayı açın. Sağ tıkla **Yeni tablo** seçin. Boş SQLite dosyasında bu düğme doğrudan ağacın içinde görünür.
3. Tablo adını girin. Birincil anahtar olarak önerilen **id** için **Oto** seçerseniz veritabanı yeni satırların numarasını üretir. **＋ Sütun** ile alan ekleyin. **Benzersiz** aynı değerin tekrarlanmasını kısıtlar. Sütun satırındaki **⋯** menüsünden sırayı değiştirin, sütunu çoğaltın veya taslaktan kaldırın.
4. **SQL editöründe incele** ile hedefi ve komutları kontrol edin. **Çalıştır → Onayla ve çalıştır** sonrasında açık dal yenilenir. Açık bir işlem varsa önce işlemi tamamlayın. Mevcut bir tablonun sağ tık menüsünde **Sütun ekle** ve **İndeks ekle** bulunur.

## Tasarım ekranında hızlı çalışma

- **Oluştur** altında yeni tablo ve görünüm hazırlayabilirsiniz. MySQL, MariaDB ve PostgreSQL için veritabanı, PostgreSQL için şema seçenekleri de bulunur.
- **Düzenle** seçilen nesneye göre değişir. Tabloda sütun, indeks ve kısıt işlemlerine buradan erişin. **Yönetim** altında sunucu ve yetki araçlarını, SQLite için bütünlük kontrolünü bulabilirsiniz.
- Tasarım penceresi açık kaldığı sürece bölümler arasında geçiş yaptığınızda girdiğiniz değerler korunur. Pencereyi kapatmadan önce saklamak istediğiniz taslakları **SQL kopyala** ile alın.
- **＋ Ad**, **＋ E-posta**, **＋ Fiyat**, **＋ Tarih** ve **＋ Aktif** hazır sütun ekler. Adları ve tipleri sonradan değiştirebilirsiniz. Tarih sütunu yeni kaydın oluşturulduğu zamanı, aktiflik alanı varsayılan olarak açık durumunu alır. Aynı hazır sütunu bir daha eklerseniz adına sıra numarası eklenir.
- SQL sekmesinde **Otomatik kayıt → İşlem başlat** ile işlem açın. Açık işlemde **Kalıcı yap** veya **Geri al** düğmelerini kullanın. Bazı sunucularda yapı değişiklikleri otomatik olarak kalıcı olabilir.

## Özel sunucu sertifikaları

Doğrudan bağlantıda Windows sertifika veren kurumu tanımıyorsa sunucunun SHA-256 parmak izini yöneticinizden aldığınız değerle karşılaştırın. Eşleşiyorsa **Bu bağlantı için güven** düğmesine basın. Sonra bağlantıyı kaydedin. Uygulama bu seçimi yalnız o bağlantı kaydında tutar. **Gelişmiş ayarlar → Unut** ile kaldırabilirsiniz.

Kurumunuzun kök sertifikası varsa **CA seç ve yeniden dene** ile dosyayı seçebilirsiniz. Sunucu adı uyuşmazlığı veya süresi dolmuş sertifika ayrıca düzeltilmelidir. Harici yedekleme araçları kendi sertifika ayarlarını kullanır.

## Bağlantıları düzenleme

- Grup yoluna `Müşteriler/Mağaza` gibi bir değer yazabilirsiniz. Bağlantıyı bir grubun üzerine sürükleyerek taşıyın. Sağ tık menüsünden düzenleyin, çoğaltın veya favoriye ekleyin. Listeden kaldırmak yerel bağlantı kaydını siler.
- Ağaçta arama önce yüklü nesneleri tarar. **Sütunlarda ara** ayrıca bağlı sunucunun kataloğunu tarar. PostgreSQL’de arama bağlantının veritabanıyla sınırlıdır. Sorgu sekmesinin hedefini kendi üst çubuğundan kontrol edin.
- **Hesapları yönet → Metin olarak düzenle** ekranında Veritabanı bölümünü veya tüm hesapları seçin. Varsayılan kopya parolaları dışarıda bırakır. Kayıtlı parolaları dahil ederseniz sorgu favorileri de taşınır. Bu metin hassas bilgi içerir. Güvenilen sunucunun açık sertifikası bağlantı kaydıyla taşınır. SQLite verileri, harici CA ve anahtar dosyaları ayrıca taşınmalıdır.
- Canlı ortamda ilk bağlantı salt okunurdur. Yalnız gerektiğinde ilgili sekmede yazmayı açın. Kalıcı salt okunur seçeneği olan bağlantılarda düğme çıkmaz. Sunucu tarafında da uygun yetkilerle sınırlandırılmış bir hesap kullanın.
- Bir bağlantı için en fazla 16 çalışma sekmesi açılabilir. Her sekme kendi oturumunu kullanır. Ağacı kapatmak açık SQL sekmelerindeki işlemleri durdurmaz. Bağlantı ayarlarını değiştirirseniz mevcut çalışma sekmesini kapatıp yeniden açın.

## Tablo ve SQL araçları

| İşlem | Kullanım |
| --- | --- |
| Sayfalama | İlk sayfa 200 satırdır. 50, 200, 500 ve 1000 seçenekleri vardır. |
| Sıralama | Sütun başlığına tıklayın. Birden çok sütun için Shift ile tıklayın. Sağ tıklayıp genişliği ayarlayın, gizleyin veya başa taşıyın. |
| Filtre | Sütun ve işleç seçin. Hücreye sağ tıklayarak değeri dahil edin, hariç tutun veya tek sütunlu yabancı anahtarla ilişkili kayda gidin. |
| Değişiklikler | Satır numarası silme işaretini değiştirir. NULL ve boş metin ayrı seçeneklerdir. Yeni satırdaki atlanmış sütunlar sunucunun varsayılanını kullanır. Bekleyen düzenlemeler için Ctrl+Z ve Ctrl+Y çalışır. |
| Yapı | Sütunları ve indeksleri görün. Bir tabloyu sabitleyip diğerinin Yapı ekranında farkları okuyun. İlişkiler ekranı giden bağlantıları gösterir. |
| Tasarım | **Tasarla** veya sağ tıkla **Tasarım ve yönetim** bölümünden nesne türünü seçin. Oluşturulan SQL’i ayrı sekmede kontrol edin. Motor sürümünüze, yetkilerinize ve bağımlılıklara göre düzenleyin. |
| SQL | Ctrl+Enter seçim veya imleçteki ifade, Ctrl+Shift+Enter betik, Ctrl+Shift+Space öneriler, Alt+F6 uygun sorgularda biçimlendirme, Ctrl+S dosyaya kaydetme işlevini görür. |
| Sonuçlar | Her sonuç ayrı görüntülenir. Çift tık hücreyi kopyalar. Sabitlenen sonucu ikinci sonuçla yan yana inceleyebilirsiniz. ★ SQL adlandırılmış sorguyu kasaya kaydeder. |
| Yenileme | F5 tablo sayfasını yeniler. Ağaca tıkladıktan sonra seçili dalı yeniler. Başka bir oturumdan yapılan değişiklikleri görmek için ilgili veritabanı veya şemayı yenileyin. |
| İşlem yönetimi | BEGIN, COMMIT ve ROLLBACK yalnız geçerli SQL sekmesine aittir. Durdur isteğinin sonucunu bekleyin. Bağlantı koparsa son durumu sunucuda doğrulayana kadar yazmayı tekrarlamayın. |

## Kullanıcılar ve yetkiler

Desteklenen sunucularda **••• → Yetkiler** ekranını açın. Soldaki kullanıcı listesinden doğru kullanıcıyı ve sunucuyu seçin. **Nesne yetkileri** bölümünde veritabanını veya tabloyu arayın. Alttaki **Verilmiş yetkiler** listesinde mevcut izinleri kontrol edin. Bir nesneye tanınan izni tüm sunucuyu etkileyen global yetkilerden ayrı değerlendirin.

Değişiklik sayısını kontrol edip **Kaydet** ile onay ekranına geçin. Yetki kataloğu eksikse görünüm salt okunur kalır. SQLite dosyaları için sunucu kullanıcıları bulunmaz.

## Dosyalar ve yedekleme

- CSV, TSV, XLS, XLSX veya JSON verisini açık bir tabloya sürükleyin. Alanları eşleştirip önizleme sonrası **Satırları hazırla** seçeneğini kullanın. Çok hücreli yapıştırma da yeni satırlar ekler. SQL sekmesine bırakılan veriler için yeni tablo ve INSERT taslağı üretilir. Önerilen TEXT alanlarını ve birincil anahtarı çalıştırmadan önce düzenleyin.
- İçe aktarma önizlemesi 5.000 satır, 512 sütun ve 16 MiB ile sınırlıdır. CSV UTF-8 ve virgül, TSV sekme kullanır. İlk satır sütun adlarıdır. CSV/TSV içinde `\N` NULL kabul edilir. JSON için aynı alanları taşıyan nesne dizisi gerekir. Çalışma kitabının ilk sayfası kullanılır.
- **•••** menüsünde ilk sayfa veya tüm filtrelenmiş satırlar için CSV, TSV, Markdown, JSON ve XLSX çıktısı vardır. Var olmayan bir dosya adı seçin. CSV ve TSV çıktısında formül gibi başlayan metinler tek tırnakla korunur. JSON ve Excel çıktısında hassas sayılar metin olarak saklanır. Birebir veritabanı yedeği için bu çıktıları kullanmayın.
- SQL sonuçları küme başına en fazla 1.000 satır ve 16 MiB gösterir. Çoklu sonuçlarda toplam 32 MiB ve 64 sonuç sınırı vardır. Tüm tabloyu almak için veri görünümünden filtreli aktarımı seçin. SQL sonuç aktarımı sorguyu tekrar çalıştırmaz.
- SQLite yedeği bütünlük kontrolü yapılan ayrı bir dosyadır. Geri almak için bu dosyayı yeni SQLite bağlantısı olarak açın. Diğer motorlarda PATH üzerinde uygun sürümde `mysqldump/mysql`, `mariadb-dump/mariadb` veya `pg_dump/pg_restore` gerekir. Sunucu geri yüklemelerini yalnızca güvenilir yedekle ve boş bir hedefte deneyin.

## Kapsam ve sınırlar

- Yazma izni bulunan ve tam değerleri yüklenmiş tablolarda hücre düzenleme kullanılabilir. Birincil anahtar varsa güncelleme, anahtarı ve düzenlenen alanın önceki değerini kontrol eder. Anahtar yoksa eski değerlerin tamamıyla tek bir satır eşleşmelidir. MySQL ve MariaDB’de InnoDB yanında MyISAM için tek kayıtla sınırlı düzenleme vardır. MyISAM değişiklikleri işlemle geri alınamaz. Görünümler ve serbest SQL sonuçları salt okunurdur.
- Tasarım ekranı SQL taslağı üretir. Otomatik yetki ve sürüm keşfi, tüm tip dönüşümlerinin veri kaybı analizi, SQLite tablolarının otomatik yeniden kurulması, kapsamlı rutin imzası yönetimi ve şema farklarının otomatik uygulanması tamamlanmadı. PostgreSQL tablo tanımı yapısal bir önizlemedir.
- SQL çalıştırmak sunucuda doğrudan değişiklik yapabilir. Betik ilk hatada durur. Önceden tamamlanan ifadeler kalıcı olabilir. İşlem göstergesi tanınan SQL komutlarından çıkarılır. Otomatik COMMIT yapan DDL, prosedürler ve özel oturum ayarlarında durumu sunucudan da doğrulayın.
- Doğrudan TLS bağlantıları ile SSH tüneli farklı seçeneklerdir. MySQL ve MariaDB sürücüsü tünelde ayrı TLS sunucu adı doğrulayamadığı için bu ikisi birlikte seçildiğinde bağlantı durdurulur. TLS doğrulamasını kullanmak için doğrudan bağlanın.
- SQL geçmişi oturumluktur. Kaydedilmemiş sorgular ve açık veritabanı sekmeleri yeniden başlatmada geri yüklenmez. Uzun betikleri dosyaya kaydedin. Diğer arayüz dillerinde bazı yeni alanlar İngilizce gösterilebilir.

## Yerel doğrulama

Geçici veritabanlarında sınandı. Ağ motorları yalnız test süresince bu bilgisayarda 127.0.0.1 üzerinden çalıştı. Gerçek bağlantı kayıtları veya müşteri verileri kullanılmadı.

| Deneme | MySQL 5.7.29 | MariaDB 11.8.10 | PostgreSQL 17.10 | SQLite 3.51.1 |
| --- | --- | --- | --- | --- |
| Bağlanma, sürüm, katalog, sütun arama | Geçti | Geçti | Geçti | Geçti |
| Tablo ve görünüm oluşturma, okuma, kaldırma | Geçti | Geçti | Geçti | Geçti |
| Bileşik anahtar, büyük tamsayı, NULL, boş metin, Türkçe ve emoji | Geçti | Geçti | Geçti | Geçti |
| Parametreli güncelleme, ikinci bağlantıdan çakışma, toplu geri alma | Geçti | Geçti | Geçti | Geçti |
| INSERT betiğiyle kopyalama, anahtarsız tablo ve görünümde yazma engeli | Geçti | Geçti | Geçti | Geçti |
| Milyon satır, sorgu iptali, dosya aktarımı, yedek açıp satır sayımı | Doğrulanmadı | Doğrulanmadı | Doğrulanmadı | Geçti |
| Bağlantı formu, ağaçtan seçim ve SQL sekmesi | Geçti | Geçti | Geçti | Geçti |
| Otomatik numara, benzersiz alan, yinelenen değer kontrolü | Geçti | Geçti | Geçti | Geçti |
| Yerel TLS, parmak izi eşleştirme ve bağlantıya özel güven | Geçti | Geçti | Geçti | Uygulanamaz |
| SSH tüneli, kullanıcı ve rol değişiklikleri | Doğrulanmadı | Doğrulanmadı | Doğrulanmadı | Uygulanamaz |

SQLite performans testi bir tamsayı anahtarı ve kısa bir metin sütunu kullanır. Ayrı test işleminde ilk 200 satır 0,52 ms, bir milyon satırın CSV çıktısı 2,73 saniye, uzun sorgunun iptali 4,26 ms sürdü. Windows'un test işlemi için bildirdiği en yüksek çalışma kümesi yaklaşık 28,7 MiB oldu. Bunlar yerel test verilerinin sonuçlarıdır. Ağ gecikmesi, büyük hücreler ve pencere çizim süresi dahil değildir.

Yerel Windows derlemesinde önceki ve son EXE ile yaklaşık 10 KiB büyüklüğünde aynı Markdown dosyası dönüşümlü olarak 11 kez açıldı. `--diagnostics-open` ölçümündeki `t_core_total_ms` ortancası her ikisinde de 14 ms oldu. Uygulamanın tüm açılışında %5 sınırı ve uzun sorgu sırasında 100 ms görsel geri bildirim hedefi ayrıca ölçülmedi.

Arayüz testleri 990 × 650 boyutunda egui penceresinde düğme tıklamalarını, tabloda veri değişikliğini, SQL onayını ve bağlantıyı yeniden açmayı otomatik olarak sınar. SQLite için ayrıca geçersiz dosya, UTF-16 LE kodlaması ve mevcut dosyanın korunması kontrol edilir.

## Kodun yerleşimi

- `remote/database.rs` bağlantı modeli ve çalışma alanını tutar. `remote/database/` altındaki modüller sürücüleri, tüneli, kataloğu, bağlantı formlarını, SQL ayrıştırmayı, tablo düzenlemeyi, tasarımcıyı ve dosya aktarımını ayırır.
- `explorer.rs`, `explorer_ui.rs`, `menu.rs`, `main.rs`, `status_bar.rs` ve `app_actions.rs` panel, sekme, durum ve kapanış işlemlerini bağlar.
- `remote/work.rs`, `remote/work/tree.rs`, `remote/profiles_text.rs`, `remote/ui/` ve `remote/server.rs` mevcut kasa, bağlantı ağacı, taşınabilir ayarlar ve SSH kodunu paylaşır.
- `help.rs`, `shortcuts/browser.rs`, `translations.rs`, `code/beautify.rs` ve `md/mod.rs` yardım, kısayol, dil, SQL biçimlendirme ve renklendirme entegrasyonunu sağlar. Sürücü bağımlılıkları uygulama manifestinde ve `Cargo.lock` içinde yer alır.
