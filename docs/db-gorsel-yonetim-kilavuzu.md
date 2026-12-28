# Notepad. DB kullanım ve doğrulama notları

## Bir tabloya ulaşma

DB ağacında bağlantıyı ve veritabanını genişletin. PostgreSQL için şemayı da seçin. Tablolar grubunda sayı, MySQL ve MariaDB tablolarında sunucunun bildirdiği yaklaşık boyut görünür. Tek tıklama Özellikler bölümünü günceller. Tabloya çift tıklayınca **Veri** açılır. Aynı tablo açıksa mevcut sekme öne gelir. Tasarım için **Sütunlar** sekmesine geçin. Veri görünümünde SQL tanımını yalnızca gerekirse **DDL** düğmesiyle açın.

DB belgesi açıkken klasik düzende gezgin solda, seçili nesnenin özellikleri gezginin altında görünür. DB başlığında iğnenin yanındaki **◧** düğmesiyle oturum boyunca kendi panel düzeninize geçebilirsiniz. Bir özelliğin değerini kopyalamak için çift tıklayın.

## Yapı değişikliklerini uygulama

1. **Sütunlar** bölümünde adı değiştirmek için hücreye çift tıklayın veya satırı seçip **F2** tuşuna basın. Yeni adı aynı hücreye yazın. **Esc** taslağı iptal eder. **+ Sütun** ile en alta yeni bir satır ekleyip adını ve türünü girin.
2. MySQL, MariaDB ve PostgreSQL’de mevcut sütunun tipini hücreden değiştirin. Varsayılan değer hücresine çift tıklayarak sabit bir değer girin veya açılır menüyü kullanın. PK kutusu, henüz anahtar olmayan tabloda birincil anahtar oluşturur. Birleşik anahtar için sütunları sırayla işaretleyin. Not Null, Unsigned ve Auto seçenekleri motor ve sütun türüne bağlıdır. **İndeksler** sekmesinde yeni indeksin adını ve sütunlarını kendi satırında seçin.
3. Yapı değişikliği hazır olduğunda sekmede **\*** görünür. Alt bölmede oluşturulan SQL’i kontrol edin. **Değişiklik betiği** kodu ayrı SQL sekmesine taşır. **Değişiklikleri uygula** veya **Ctrl+S** ile onaya geçebilirsiniz. İptal ederseniz taslağı düzenlemeye devam edebilirsiniz.
4. Tablo değişikliği başarıyla uygulanınca aynı belge güncellenir. Yeni tablo da oluşturulduktan sonra kendi tasarımında açılır. Yeni tabloya tekrar dönmek için ağaçta aramanız gerekmez.


| Görseller | Notepad. içindeki karşılığı |
|---|---|
| G1, G3 | Tablo sekmesinde Sütunlar, Kısıtlar, İndeksler, Seçenekler, Tetikleyiciler, desteklenen sistemlerde Bölümler ve Veri. SQL tanımı altta açık gelir. Başlıktan daraltın veya ayırıcıdan boyutlandırın. |
| G2, G7 | Veritabanına sağ tıklayın. Yeni nesne, Veritabanını düzenle, Ayrıntıları göster ve Özellikler ilgili hedefle açılır. |
| G4 | Verileri getir ile kayıt ızgarasını açın. İlk satırda ad, ikinci satırda tür görünür. Başlığa tıklama sıralar. Shift ile ek sıralama yapılır. Başlığa sağ tıklama genişlik, başa taşıma ve gizleme seçeneklerini getirir. |
| G5 | Bağlantıda Hesap ve yetkiler menüsü veya DB belgesinde Yetkiler düğmesi. Bir hesabı, sonra Nesne yetkileri bölümünü ve hedefi seçin. |
| G6 | Bağlantı menüsünde düzenleme, benzer profil, kapatma, yönetim araçları ve arama. Profili kaldır yerel bağlantı kaydına yöneliktir. |
| G8 | Tabloda sağ tıkla tasarım, veri, bakım, içe ve dışa aktarma, gönderme, çoğaltma, boşaltma ve silme. Motorun desteklediği işlemler gösterilir. |
| G9 | İndeksler bölümünde normal veya benzersiz indeks ekleyin. Sütunları istediğiniz sırada işaretleyin. Kaldırırken mevcut indeks listesinden seçim yapın. |
| G10 | Yeni nesne üzerinden Yeni tablo açın. MySQL ve MariaDB motor, karakter kümesi ve karşılaştırma seçenekleri sunucudan okunur. PK birincil anahtar, Oto otomatik numara, Not Null boş değer yasağıdır. |
| G11 | Katalogda bulunan nesneler türüne göre gruplanır. Boş gruplar yer kaplamaz. |

## Veri değiştirirken

1. Hücreye tıklayıp yazmaya başlayınca eski değer değişir. Mevcut metni düzenlemek için çift tıklayın veya **F2** kullanın. **Esc** o hücredeki son düzenlemeyi iptal eder.
2. Ok tuşlarıyla hücre seçin. **Tab** sağa, **Enter** aşağı gider. **Shift** ile yönü tersine çevirin. **Ctrl+C** seçili değeri kopyalar. Excel’den bir dikdörtgen kopyalayıp sol üst hücreyi seçerek **Ctrl+V** ile yapıştırın. Hedef, mevcut sayfadaki düzenlenebilir hücrelere sığmalıdır.
3. **Ctrl+0** kabul eden hücreyi NULL yapar. Sağ tık menüsünde NULL, boş metin ve yeni kayıtta DEFAULT ayrı seçeneklerdir. Alt çubukta **+** kayıt ekler, **−** seçili satırı silinmek üzere işaretler.
4. Mevcut bir kayıtta tek hücreyi düzenleyip **Tab**, **Enter** veya başka hücreye tıklama ile çıkınca o değer otomatik kaydedilir. **Esc** ile iptal edin. Başarısız kayıtta değer ekranda kalır. Düzeltip **Ctrl+S** ile yeniden deneyin.
5. **TEXT**, **MEDIUMTEXT** ve benzer alanlarda oka tıklayarak veya hücreye çift tıklayarak çok satırlı editörü açın. **Enter** yeni satır ekler. **Ctrl+Enter** veya **✓** düzenlemeyi tamamlar.
6. Toplu yapıştırma, satır ekleme ve silme işlemlerinde **Ctrl+S** veya alt çubuktaki **✓** ile değişiklikleri inceleyin. Hedefi doğruladıktan sonra **Uygula ve kaydet** seçin. Anahtarlı tabloda bir çakışma varsa sunucudaki değerlerle karşılaştırın.
7. Birincil anahtar yoksa eski değerlerin tamamı yalnızca bir kayıtla eşleşmelidir. MyISAM’da her seferinde tek kayıt kaydedilir. Kaydedilen değişiklik geri alınamaz. Salt okunur bağlantılar, eksik veya ikili veri içeren sonuçlar ve desteklenmeyen tablo motorları yazmaya kapalıdır.

## Kodlama ve yetkiler

MySQL ailesinde bağlantı utf8mb4 kullanır. Tablonun saklama karakter kümesi ayrıca belirlenir. Varsayılanı değiştirmek ile mevcut metinleri dönüştürmek farklı işlemlerdir. Dönüşümden önce yedek alın. Şüpheli metin seçildiğinde olası Türkçe karşılık yalnız önizleme olarak verilir. Öneriyi kontrol edip kopyalayabilirsiniz. Otomatik toplu düzeltme yapılmaz.

Yetkiler ekranında onay kutuları oturumun okuyabildiği doğrudan izinleri gösterir. Rollerle devralınan izinler ve sunucunun gizlediği kayıtlar için bu liste tek başına yeterli olmayabilir. İzinleri değiştirdikten sonra SQL üret ile betiği inceleyin veya Uygula ile onay ekranına geçin. Roller ve SSL için motor desteği ile yönetici izinleri gerekir. SQLite sunucu hesabı yönetimi sunmaz.

## Sınırlar

PostgreSQL için görüntülenen tablo SQL'i bir yapı özetidir. Yeni tetikleyicilerin gövdesi, özel kısıt ifadeleri ve bazı ileri yönetim işlemleri SQL gerektirir. Bölümler sekmesi katalog bilgisini gösterir. Sunucu yedekleri ve geri yükleme ilgili veritabanı araçlarının bulunmasına ve sunucu yetkilerine bağlıdır. Aynı adlı nesneler üzerinde işlem yapmadan önce üst çubuktaki bağlantı ve hedefi kontrol edin.
