# Görevler

Alt çubukta **GÖREVLER** düğmesine tıklayın. Bu düğme görünmüyorsa **Görünüm → GÖREVLER** yolunu kullanın.

**Alt+Space** Hızlı Erişim'i açar. Pencereyi küçülttüğünüzde veya program sistem tepsisindeyken de kullanabilirsiniz. Etkin tuş birleşimini Hızlı Erişim’deki **Hızlı ara** düğmesinde görebilirsiniz.

## Toplu veritabanı yedeği

1. **Yedekler → + → Veritabanı yedeği** yolunu izleyin. Kayıtlı bir MySQL veya MariaDB bağlantısı seçin. Sunucu listede yoksa **Bağlantı ekle** ile hesabı kaydedin. Görevler doğrudan bağlantı ve kaydedilmiş kimlik bilgileri kullanır.
2. Veritabanlarını işaretleyin. Arama yaptıktan sonra **Görünenleri seç** düğmesi filtreye uyan adları seçiminize ekler. Sistem veritabanları gösterilmez.
3. Bilgisayardaki bir klasörü seçin. ZIP seçiliyse örneğin `demo\2026-12-27-demo.zip` oluşur. Aynı gün alınan sonraki dosyalar numaralanır. ZIP ve SQL dosyaları şifresizdir. Klasör erişimini sınırlandırın.
4. Saklama sayısı her görevde veritabanı başına uygulanır. Yeni dosya başarılı olunca en eskiler silinir. Değiştirdiğiniz dosyalar ve diğer görevlerin dosyaları korunur. Bir görevi silmek arşivlerini silmez.
5. **Sunucuya kopyala** isteğe bağlıdır. Yazılabilir ikinci bir yerel veya uzak bağlantı seçerseniz her kopya hedefte yeni bir `np_` şemasına aktarılır. Canlı ve salt okunur hedefler kapalıdır. Mevcut şemalar korunur. Dosya sayısı sınırı sunucu kopyalarına uygulanmaz.
6. Çalışma sıklığını ve saati seçip **Ctrl+S** ile kaydedin. Anında yedek almak için **Şimdi çalıştır** düğmesine basın. Tek bir veritabanı için satırındaki **Yedekle** düğmesini kullanın.

**Hatalı** filtresi sorunları gösterir. **Son yedek** tarihi son başarılı dosyaya aittir. Hedefe aktarım başarısız olursa yerel dosya korunur. Hata nedenini okuyup **Tekrar dene** ile o veritabanına yeniden yedek alabilirsiniz. Yedek ve hedef istemcilerinin bilgisayarda kurulu olması gerekir.

## GitHub projeleri

Sağdaki **GIT** panelinde **＋** ile yeni proje açın. Yerel klasör dosyaların diskteki konumudur. **Klasör** alanı ise FTP ve SSH ile ortak olan proje grubunu seçer. Yeni projeler ve **Çoğalt** ile açılan kopyalar **Yalnızca elle** başlar. Kopya ayrı bir ad, yerel hedef ve işlem geçmişi alır. **Ctrl+S** ile kaydedin.

- Ortak klasör simgesiyle bir grup oluşturun. Klasöre sağ tıklayarak alt klasör veya doğrudan o grupta proje ekleyin.
- Projeyi klasöre sürükleyin. Kapalı klasörün üzerinde beklerseniz alt gruplar açılır. Gruba bağlı olmayan projeler doğrudan ana listede görünür. Bir projeyi gruptan çıkarmak için sürükleme sırasında arama kutusunun yerinde görünen **Ana listeye taşı** alanına bırakın. Düzenleme penceresinden **Klasör yok** seçeneğini de kullanabilirsiniz. Yerel dosyaların yeri değişmez.
- Ortak klasörleri taşımak, yeniden adlandırmak veya kaldırmak tüm bağlantı panellerini etkiler. Kaldırılan klasörün projeleri ve alt klasörleri üst düzeye geçer.
- **Görevler → Git** aynı klasördeki projeleri birlikte gösterir. Grup başlığına tıklayarak listeyi daraltın. Arama kapalı gruplardaki sonuçları da gösterir.

### Proje ekleme ve elle çalıştırma

1. **Görevler → Git → İçeri aktar** ile GitHub hesabınızı veya kuruluşunuzu yazın. Aşağıdaki biçimde birden fazla satır yapıştırabilirsiniz. BAT dosyasındaki diğer komutlar çalıştırılmaz. Listeden hedefleri kontrol edip kaydedin.

   ```bat
   call :GitIndir "D:\siteler\ornek" "ornek" "main"
   call :GitIndir "D:\siteler\ikinci" "ikinci" "master"
   ```

2. **İndir** seçili projeyi günceller. **Toplu indir** toplu indirmeye açık tüm projeleri günceller ve düğmede proje sayısını gösterir. Git for Windows gerekir. Özel depolar için bilgisayarda GitHub oturumunu önceden açın. İlk indirme için boş veya yeni bir klasör seçin. Mevcut depoda doğru dal açık olmalıdır.
3. Projeden **Görev ayarları** ile zamanı seçin. Notepad. açıkken görevler sırayla çalışır. Yerel değişiklik, bekleyen commit veya kilit varsa o proje atlanır. **Hatalı** filtresinden ayrıntılara bakın. Aynı klasörü başka bir zamanlayıcıyla eşzamanlı güncellemeyin.
4. **Gönder** ile dosya listesini ve bekleyen commit’leri inceleyin. Onayınızla değişiklikler commit edilir ve normal push yapılır. GitHub’da yeni değişiklik varsa önce uzlaştırmanız gerekir. Sunucunuzdaki webhook bağımsız çalışır.

### Proje başına görevler

Yeni proje penceresinde **Görevlere ekle** seçeneğini açın. Mevcut proje için **Görevler → Git → Görev ekle** üzerinden projeyi seçin veya proje satırındaki zaman bilgisini tıklayın. Her proje için bir indirme ve bir gönderme planı tanımlayabilirsiniz. Kaydetmeden önce yerel yolu, dalı ve işlem yönünü kontrol edin.

| Seçim | Notepad. açıkken yapılacak işlem |
| --- | --- |
| **↓ İndir** | Yeni görevde varsayılandır. Kayıtlı dalı GitHub’dan yerel klasöre indirir. |
| **↑ Gönder** | Yerel değişiklikleri, yeni dosyaları ve silmeleri otomatik commit eder. Bekleyen commit’leri normal push ile gönderir. İlk gönderimi elle onaylayın. |
| **İkisi** | Her yönün saati ve tekrarı ayrıdır. Çakışan zamanları kaydetmeden önce düzeltin. |
| **Yalnızca elle** | Otomatik işlemleri ve toplu indirmeyi kapatır. Projeye sağ panelden ya da **Yalnızca elle** ve **Tümü** filtrelerinden ulaşabilirsiniz. |

**Gönder** seçmeden önce hangi dosyaların izleneceğini ve depodaki webhook işlemlerini kontrol edin. Uzak dal ilerlemişse önce değişiklikleri uzlaştırın. **Geçmiş** işlem yönünü ve sonucu gösterir. Yalnızca gönderme görevi olan projeler toplu indirmeye girmez. Önceki sürümdeki ortak indirme saati mevcut projelerde korunur.

### İlk gönderim

- Git bulunamazsa kurulum bağlantısını açın. Kurulum tamamlanınca **Tekrar kontrol et** ile devam edin.
- Klasörünüzde Git deposu yoksa **Yerel depoyu oluştur** seçeneği kayıtlı dalı ve GitHub adresini hazırlar. Bu adım dosya göndermez.
- GitHub deposuna erişilemiyorsa adresi, hesabı ve ağ bağlantısını kontrol edin. Depo henüz yoksa **GitHub’da depo oluştur** bağlantısından doğru hesap ve görünürlüğü seçin. README, lisans veya .gitignore eklemeden boş depo oluşturun ve Notepad. içinde **Tekrar kontrol et** seçeneğini kullanın.
- **İlk commit’i oluştur ve gönder** öncesinde dosyaları inceleyin. Hazırlandıktan sonra değişen dosyalarda diskteki son hâli kullanmak ayrıca onay gerektirir. Diskten silinmiş dosyalar ilk commit’e girmez. Önceki hazırlık yerel Git deposunda `refs/notepaddot/first-index/<ağaç kimliği>` altında saklanır. Mevcut yerel commit’ler varsa boş depoya dalın geçmişi de gider.
- GitHub’da içerik varsa boş yerel dal bunun üzerine yazmaz. Mevcut depoyu ayrı ve boş bir klasöre indirin. Gönderimden önce proje dosyalarını geçirin ve değişiklikleri inceleyin.

Sağdaki **GIT** panelinde çift tıklama yerel klasörü açar. **F2** proje adını değiştirir. Listeden kaldırma dosyaları korur. Program yedeğinde proje ayarları saklanır. Geri yüklemeden sonra hedefleri kontrol edip zamanlamayı yeniden açın.

## CMD komutlarını doğrudan çalıştırın

Sağdaki **+** menüsünden **Yeni CMD** seçin. Örneğin şu üç satırı yazın.

~~~bat
set "MESAJ=Merhaba"
echo %MESAJ%
dir /b
~~~

**F5** bütün listeyi tek bir CMD oturumunda çalıştırır. **F9** imlecin bulunduğu satırı yeni bir oturumda tek başına çalıştırır. Önceki satırların ayarladığı değişkenler F9’a aktarılmaz. Denemek için kaydetmeniz gerekmez. Kalıcı olması için **Ctrl+S** kullanın. Zamanlayıcı yalnızca kaydedilmiş sürümü çalıştırır.

**Çalışma klasörü** komutların başlayacağı dizini belirler. Başlangıçta Belgeler kullanılır. Boş satırlar ve başında # olan satırlar atlanır. Etkileşimli giriş bekleyen komutlar desteklenmez. CMD sonucu, komut dosyasının çıkış koduna bağlıdır. Bir işlem hata verince durmak için o satırın sonuna `|| exit /b 1` ekleyebilirsiniz.

CMD çıktısının ilk 64 KB’ı ekranda gösterilir. Çıktı geçmişe yazılmaz. Çalışma sırasında geçici bir CMD dosyası oluşturulur ve işlem sonunda kaldırılır. Komutlara parola yazmayın. Yedekleme için **Yedekler** sekmesini kullanın.

Tek liste varsa doğrudan düzenleyici açılır. Birden fazla liste oluşturduğunuzda **CMD** yanındaki açılır menüden geçiş yapabilirsiniz. Açık listenin adını değiştirmek veya listeyi silmek için **CMD** sekmesine sağ tıklayın. Silme işlemi listenin satırlarını ve zamanlamasını onayınızla kaldırır. Komutların çalıştırdığı dosyalar korunur.

**Satırı çalıştır** düğmesine sağ tıklayarak seçili satırı çoğaltın, kapatın veya yeniden açın. **Ctrl+D** geçerli satırı çoğaltır. Çalışma klasörünün yolunu görmek için düğmenin üzerine gelin.

## Her gün aynı saatte çalıştırın

Elle çalıştırma, 15 veya 30 dakika, 1, 2, 4, 6 veya 12 saat, her gün, hafta içi ve haftada bir seçenekleri vardır. Aralıklı çalışma seçilen saati referans alır ve 24 saat boyunca tekrarlanır. Uygulama açıkken Windows yerel saatine göre çalışır. Aynı zamana denk gelen görevler sıraya girer. Uygulama kapalıyken kaçırılan işler sonradan çalıştırılmaz.

## Programı başka bilgisayara taşıyın

1. Eski bilgisayarda **Ayarlar → Yedekleme ve geri yükleme → Yedek al** bölümüne girin. En az 12 karakterli bir parola belirleyin. **Şifreli yedek oluştur** düğmesine tıklayın. Dosyayı ve parolayı ayrı yerlerde saklayın.
2. Yeni bilgisayarda programı kurun. **Ayarlar → Yedekleme ve geri yükleme → Geri yükle** bölümünde parolayı girin, **Yedek dosyasını seç** düğmesine tıklayın.
3. Dosyanın içeriğini kontrol edin. Onaylarsanız bilgisayardaki mevcut ayarlar ve hesaplar değişir. Tüm belgelerinizi kaydedin, uygulamadan tamamen çıkıp yeniden açın.
4. Yükleme önizlemesinde zamanlamaları yedekteki gibi etkinleştirmeyi ve Windows CMD tercihini uygulamayı ayrı ayrı seçebilirsiniz. Zamanlamalar seçilmezse komutlar ve çalışma saatleri korunur, otomatik çalıştırma duraklatılır. Eksik diskleri ve klasörleri kontrol edin. Gerekirse **Geri yükle → Yükleme öncesine dön** ile önceki ayarları geri alın.

**Kapsam** Kalıcı tercihler, Hızlı Erişim grupları ve yolları, kısayollar, notlar, taslaklar, ana penceredeki açık metinler, FTP/SFTP, SSH, RDP, VNC, tarayıcı ve veritabanı profilleri, hatırlanan parolalar, Git projelerinin ayarları, görevler, görev ve CMD geçmişi, kişisel sözlük, FTP kurtarma dosyaları, aktarım kopyaları ve ağ envanteri taşınır. Paket içeriği en fazla 128 MiB, hesap kasası en fazla 4 MiB olabilir. Bu sınırlar aşılırsa yedek oluşturulmaz.

**Site parolaları** Tarayıcı sekmesinde siteyi açın. Adres çubuğundaki anahtara veya dar pencerede **⋯ → Site parolaları** seçeneğine basın. Kullanıcı adını ve parolayı girip **Kaydet** seçeneğini kullanın. Aynı site için başka bir giriş eklemek üzere **+ Hesap** seçin. Bu girişler şifreli uygulama yedeğine otomatik eklenir. Geri yükleyince aynı siteyi açıp anahtara basın. Doğrulanmış HTTPS sayfasındaki tek parola alanlı giriş formunda **Doldur** kullanabilirsiniz. Formu siz gönderirsiniz. Adres, bağlantı türü ve port eşleşmelidir.

**Daha önce kaydedilen parolalar** Yedek almadan önce **Tarayıcı hesaplarını kontrol et** düğmesiyle giriş bilgilerinizi kontrol edin. **Parolayı hatırla** açıkken Notepad. bağlantısına kaydettiğiniz parola pakete girer. Yalnızca WebView2 içinde kaydedilen parolalar otomatik taşınmaz. Bu hesapları anahtar simgesinden kaydedebilir veya kendi dışa aktardığınız UTF-8 dosyasını **Parola CSV’si ekle** ile seçebilirsiniz. CSV başlıkları `url,username,password` olmalıdır. `name` sütunu isteğe bağlıdır. Bu hesaplar geri yüklemede Tarayıcı altında CSV grubuna eklenir. Mevcut bir parolayı değiştirmez. CSV açık metindir, güvenli saklayın.

**Açık metinler** Yedek oluşturulurken önizleme sekmeleri atlanır. Kaynak dosya hedefte bulunamazsa veya aynı yoldaki içerik farklıysa metin bağımsız bir sekmede açılır. Sunucudan açılmış metinler sunucuya yazılmaz. Büyük dosya okuyucusu açıkken yalnızca dosya yoluna başvurulur. Yedek içeriği okunduktan sonra açık belgeleri kaydedip uygulamadan tamamen çıkın. Bildirim alanında çalışıyorsa simgesine sağ tıklayıp **Çıkış** seçin.

**Notlar** Taslaklar’ın altındaki **NOTLAR → +** ile yazmaya başlayın. Notlar, otomatik kayıt ayarından bağımsız olarak Markdown dosyalarına kaydedilir. Arama kutusu başlıkta ve ilk satır önizlemesinde arar. Sağ tıklayarak adı değiştirebilir, dosyayı klasörde gösterebilir veya silmeyi onaylayabilirsiniz. Yerel dosyalar düz metindir. Kurulu sürümde `%LOCALAPPDATA%\notepaddot\Notes`, taşınabilir sürümde `data\Notes` altında bulunurlar.

Şifreli yedek oluşturulurken açık notlar kaydedilir, kapalı notlar da dahil edilir. Geri yükleme mevcut notları korur. Aynı adlı notun içeriği farklıysa yeni kopya numaralandırılır. Aynı adlı ve aynı içerikli notlar tekrar eklenmez. **Yükleme öncesine dön** sonradan eklediğiniz notları silmez.

**Ayrıca taşınacaklar** Çerezler, açık oturumlar, geçici pano verileri, Git kimlik yöneticisi, harici SSH anahtarları ve sertifikalar, medya, harici SQL arşivleri ve proje dizinleri pakete girmez. Harici klasörlerin yolları korunur. Programları ve ilişkili dosyaları ayrıca taşıyın. Yerel eklenen not, taslak ve kurtarma kopyaları geri alma sırasında silinmez.
