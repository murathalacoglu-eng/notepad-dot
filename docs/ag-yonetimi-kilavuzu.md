# Notepad. Ağ yönetimi

Durum çubuğunda **HIZLI ERİŞİM** yanındaki **AĞ** düğmesini kullanın. Durum çubuğu kapalıysa **Görünüm → AĞ** yolunu izleyin.

## İlk kullanım

1. **Kurum ekle** ile bir ad girin. **Ağımı bul** düğmesine basın, bağlı olduğunuz ağı seçin ve **Kurumu kaydet** ile onaylayın. Ağ bloklarını elle de girebilirsiniz. Birden çok blok için `192.168.1.0/24, 10.12.0.0/16` biçimini kullanın. Açıklama, ağ geçidi ve DNS isteğe bağlıdır.
2. **Tara** düğmesine basın. Uygun cihazlar seçili kuruma otomatik kaydedilir. **Durdur** ile işlemi iptal edebilirsiniz.
3. Cihaz adına tıklayıp **Genel**, **Ağ**, **Portlar**, **Geçmiş** ve **Notlar** bölümlerini açın. **Düzenle** ile açıklama, not, etiket, tür, durum ve Wake-on-LAN ayarını değiştirin.
4. **Ctrl+F** ile listede aramaya geçin. İsim, IP, MAC, etiket, üretici ya da işletim sistemi yazın. Sayaçlara tıklayarak filtreleyin. Sütun başlığına tıklayarak sıralamayı değiştirin. Listenin sağındaki sütunlara yatay kaydırarak ulaşın.
5. Yeni kayıtların yanında nokta bulunur. **Yeni** filtresini seçip **Okundu işaretle** ile bu işareti kaldırabilirsiniz. **Yönet → Envanteri yenile** diskteki envanteri tekrar okur.

## Günlük kontrol

- **Aralıklar** menüsü seçili kurumun son sekiz farklı IP aralığını saklar. Başarılı bir taramadan sonra son değer otomatik dolar. Eski bir aralığı seçip **Tara** düğmesine basabilirsiniz. Programı yeniden açtığınızda ilk listede tüm kurum görünür. **×** geçerli aralık filtresini kaldırır.
- **Bilgisayarlar**, **Sunucular**, **Yazıcılar**, **Kameralar** ve **Ağ cihazları** simgeleri listeyi filtreler. Aynı filtreye yeniden tıklayınca tüm cihazlar görünür. Herhangi bir cihaz adına tıklayıp **Genel** sekmesinde türün dayanağını ve önerilen kontrolü inceleyin.
- **Tahmin** adı, işletim sistemi, bu bilgisayardaki yazıcı bağlantıları ve mevcut hizmet kayıtlarıyla oluşturulur. Aynı adres farklı kurumlarda kullanılabilir. Kimliği doğruladığınızda **Türü onayla** düğmesine basın. Yanlış bir tahmini **Düzenle** üzerinden değiştirebilirsiniz. Doğrulanmış türler otomatik olarak değiştirilmez.
- **MAC kontrolü** ile kimliği belirsiz adresleri inceleyin. MAC çakışmasında kayıtlı bilgisayar adı ve yazıcı bilgisi korunur. Bir MAC için birden fazla adres varsa güncel çevrimiçi adres ana satırda görünür. Diğer adresleri satırı genişleterek görebilirsiniz.
- **24 saattir görülmedi** son gün içinde erişilebilirliği doğrulanmamış cihazları, hiç doğrulanmamış olanlar dahil, listeler. Son doğrulamadan 24 saat sonra yeşil simge turuncu olur. Sayaçlar ve filtreler ekran açıkken güncellenir. Bu durum tek başına kesinti anlamına gelmez.
- **Son hareketler** seçili kurumun son 100 envanter olayını açar. Cihaz adına tıklayıp ayrıntılara, ardından **Geçmiş** sekmesine geçebilirsiniz. Olay listesi uygulamanın kaydettiği değişiklikleri kapsar.

## Boşta yenileme

**Arka plan · Kapalı** düğmesini açın. 15, 30 veya 60 dakika seçin. İlgili ağ bağdaştırıcısını doğrulayıp **Ayarları kaydet** düğmesine basın. Kapatmak için aynı ekranda **Kapalı** seçeneğini kaydedin. Ayar her kurum için ayrıdır. Kurumun ağ blokları değiştirilince yeniden seçim gerekir.

Ağ sekmesi açık ve envanter listesinde kaldığı sürece diğer sekmelerdeyken de zamanlayıcı çalışır. Listede cihaz seçiliyken, form açıkken veya başka envanter işi sürerken bekler. Windows oturumunda en az iki dakika giriş olmaması ve ölçüm sırasında işlemcinin en az yarısının boşta olması gerekir. Yoğunlukta bir dakika sonra tekrar değerlendirir.

Yenileme, kayıtlı Windows ağ profili ve alt ağ eşleşirse son tarama aralığı içinde çalışır. Aralık boşsa bağdaştırıcının kurum kapsamındaki adresleri kullanılır. Windows komşu tablosunda erişilebilir görünen adresleri, varsa önbellekteki ters DNS adlarını ve yerel yazıcı kayıtlarını değerlendirir. Ağ cihazlarına istek göndermez. Bu bilgisayarın yakın zamanda iletişim kurmadığı cihazları kaçırabilir. Gerektiğinde **Tara** ile elle yenileyin. Açık bir dosya veya cihaz yazılımı değiştirilmez.

**Arka plan beklemede** uyarısı görürseniz **Aralıklar** menüsündeki son aralığı ve bağlı olduğunuz ağı karşılaştırın. Son aralığın tamamı seçili ağda değilse yenileme durur ve son başarılı yenilemenin tarihi korunur. Doğru kurumda ve ağda olduğunuzu doğruladıktan sonra uygun aralığı seçip **Tara** düğmesine basın.

## Tara hangi cihazları bulur?

**IP aralığı** alanına `192.168.1.0-192.168.1.255` veya `192.168.1.0/24` yazıp **Tara** düğmesine basın. Seçilen kurumun doğrudan bağlı özel IPv4 ağında en fazla üç ardışık blok seçebilirsiniz. Örneğin **192.168.1.1-192.168.3.255** için her blokta .1–.255 arası, toplam en fazla 765 adres kontrol edilir. .0 ile biten adresler atlanır. Aralıktaki cihaz adresleri birer ping ile kontrol edilir ve Windows komşu tablosundaki kayıtlarla eşleştirilir. Ağ ve yayın adreslerini gerçek bağlantı ve kurum maskesi belirler. **×** tüm envantere döner. Diğer IP’lerdeki kayıtlar korunur.

Alan boşsa **Tara**, seçilen kurumun yerel bağlantılarından WS-Discovery, SSDP ve mDNS keşif istekleri gönderir. Beş saniye boyunca yanıt veren IP adreslerini toplar. Ardından Windows komşu tablosundan IP ve MAC kayıtlarını alıp eşleştirir. Modem veya DHCP sunucusu için marka seçmeniz ya da oturum açmanız gerekmez.

**Yanıt verenler** düğmesi son keşfe doğrudan yanıt veren IP’leri gösterir. Tekrar tıklayınca tüm envantere dönersiniz. Mesajı kapatırsanız aynı seçeneği **Tüm cihazlar** açılır listesinde bulabilirsiniz. **Bu taramadaki IP**, Windows kayıtlarıyla birlikte bu sefer görülen benzersiz adres sayısıdır. **Tüm cihazlar** ayrıca önceki taramalarda kaydedilen cihazları içerir.

Birden fazla bağdaştırıcıda aynı IP ve MAC görülürse tek satır oluşur. Bir MAC birden fazla IP’de görünürse veya aynı IP için farklı MAC adresleri bildirilirse ilgili adresler **MAC kontrolü** sayacına girer. Bu IP’ler listede kalır. Gözlemlenen MAC bilgisini cihaz ayrıntılarında ve **Geçmiş** bölümünde inceleyebilirsiniz. Kayıtlı MAC ve notlar korunur. Belirsiz MAC ile Wake-on-LAN kullanılmaz.

Doğrudan yanıt veren veya Windows'un yakın zamanda eriştiği cihazlar, kimlik çakışması bulunmadığında yeşil gösterilir. Önbellekteki eski adresler için yeni kayıtlar turuncu görünür. Cihazın erişilebilirliğini ayrıca **Ping** ile kontrol edebilirsiniz. MAC adresi alınamasa da doğrudan yanıt veren IP’ler listelenir.

**Hostname** ilk sütundur. Windows’un çözümleyebildiği adlar tarama sırasında yenilenir. Ad bulunamazsa kayıt adı, o da yoksa **Ad çözülemedi** görünür. Elle girilen ad ve notlar ayrı saklanır. Aynı MAC’e bağlı adresler tek satırda toplanır. IP yanındaki **+** düğmesi diğer adresleri gösterir. **Yanıt verenler** görünümünde her yanıtı inceleyebilmeniz için adresler açıktır.

Keşif hizmetleri kapalı makineler, ping yanıtı vermeyen cihazlar ve farklı VLAN’lardaki sistemler eksik kalabilir. Seçilen bloğa ait bağlantı bulunmuyorsa **Yönet → Kurumu düzenle → Ağımı bul** yolundan doğru adaptörü kontrol edin. Özellik Windows PowerShell ve NetTCPIP modülünden yararlanır.

## BT Çantası

**BT Çantası** içinden yerel bağdaştırıcıyı seçin. IP, MAC, bağlantı hızı, ağ geçidi ve DNS bilgilerini görebilirsiniz. **Alt ağ hesaplayıcı** bölümüne IP ve ön ek yazdığınızda ağ adresi, maske, kullanılabilir adresler ve yayın adresi hesaplanır. Alttaki düğmeler Windows’un kendi yönetim araçlarını açar.

## Portları kontrol etme

- **Ağ → Yerel portları kontrol et** bu bilgisayarın TCP dinleyicilerini ve bağlı UDP uçlarını yerleşik hizmet listesiyle tek seferde karşılaştırır. Dosya seçmeniz gerekmez. 137 port numarasının 17 tanesi her iki protokolde de yer aldığından listede 116 TCP ve 38 UDP kaydı bulunur.
- **Listede etkin** ilk açılışta yalnızca eşleşmeleri gösterir. **Listenin tamamı** 154 kaydın hepsini içerir. Aynı numara için TCP ve UDP ayrı değerlendirilir. Port numarası, hizmet adı, açıklama veya işlem adıyla arayabilirsiniz. Hizmet adının üzerine gelerek açıklamasını okuyun. **Yenile** seçili görünümü ve aramayı korur.
- **Tüm etkinler** listede olmayan yerel portları da gösterir. **Bilinen portlar** Windows’un hizmet kayıtlarını da içerir. 1–65535 arasında bir sayı yazarak bu iki görünümde TCP ve UDP durumlarını birlikte görebilirsiniz. Hizmeti doğrulamak için işlem adına ve PID’ye bakın. Yerel dinleme bilgisi başka bir bilgisayardan erişimi doğrulamaz.
- Cihaz ayrıntılarındaki **Portlar** sekmesi, hizmet listesiyle eşleşen mevcut sonuçları özetler. Aynı port ve protokol için en yeni kayıt esas alınır. Kaydedilmiş açık sonuçlar yeşil görünür. Üzerine geldiğinizde sonuç tarihini görebilirsiniz.
- **Bilindik portları tara** (cihaz ayrıntılarında **Portlar** sekmesinden, satırın **•••** menüsünden, çoklu seçim çubuğundan veya ana ekrandaki **Port tara ▾** menüsünden) seçili kurumun IP bloğu içinde yerleşik listedeki 116 bilindik TCP portunu paralel olarak hızlıca tarar. Yalnızca açık bulunan portlar cihaz kaydında ve yerel veritabanında hafızada tutulur; önceki taramada açık olup kapanan portlar temizlenir.
- **Port tara ▾** menüsüyle **IP aralığı** kutusuna yazdığınız tek bir IP veya bloğu (örneğin `192.168.1.20` veya `192.168.1.0/24`), kurumun varsayılan alt ağını, çevrimiçi cihazları veya tüm kayıtlı cihazları tek tıkla tarayabilirsiniz. Geniş aralıklarda (>16 IP) önce yaygın portlarla etkin IP’ler hızlıca saptanır, ardından bu adreslerde 116 bilindik TCP portu taranır. Açık port bulunan yeni IP’ler kuruma otomatik kaydedilir. **Durdur** ile tarama anında iptal edilebilir.
- **••• → Bağlantı testi** veya **Portlar** sütunundan cihazı açın. Sınamak istediğiniz tek bağlantının düğmesine tıklayın. Uzak masaüstü, SSH, VNC ve ağ klasörü için uygulama seçili IP’ye doğrudan TCP bağlantısı dener. Windows yönetim oturumu, parola veya CSV gerekmez.
- **Açık** TCP bağlantısının o anda kabul edildiğini gösterir. Hizmet kimliği veya oturum açma yetkisi doğrulanmaz. **Reddedildi** bağlantının açıkça reddedildiğini gösterir. Üç saniye içinde yanıt gelmezse **Yanıt yok** görünür. **Denenmedi** için bir sonuç yoktur.
- Sonuçlar cihaz kaydına otomatik yazılır. **Portlar** sütunu her port ve protokol için son kaydı esas alır. Örneğin 53/TCP için yeni bir sonuç, 53/UDP kaydını etkilemez. **Geçmiş** bölümünde IP, zaman ve önceki sonuçlar korunur. IP değişince eski adresin bağlantı testleri yeni adrese taşınmaz. İçe aktarılan sonuçlar ve önceki Windows kayıtları ayrı gösterilir.

## CSV ile aktarım

**Yönet → CSV raporu al** ile mevcut bir rapor yükleyebilirsiniz. **Yönet → CSV şablonunu kopyala** başlıkları panoya kopyalar. [Örnek CSV](ag-envanter-ornegi.csv) kurgusal veriler içerir. Kendi adreslerinizi kullanın. Dosyayı UTF-8, virgülle ayrılmış olarak kaydedin. Başlık satırı ve `ip` alanı zorunludur. Kullanmadığınız sütunları kaldırabilirsiniz.

| Sütun | İçerik |
| --- | --- |
| ip | Kurumun ağlarından geçerli bir cihaz adresi |
| mac | Örneğin 02:00:00:00:00:0A. IP değişikliklerini eşleştirmede kullanılır |
| name, vendor, os | Cihaz adı, üretici, işletim sistemi |
| kind | desktop, laptop, server, printer, camera, recorder, switch, router, firewall, phone veya other |
| status | online, offline veya review |
| protocol, port | Servis sonucu için TCP veya UDP ve 1–65535 arasında bir sayı |
| service | Mevcut raporda geçen servis adı |
| result | open, closed, filtered, unknown veya no reply |

Birden fazla servis için aynı IP ile ek satırlar kullanın. Cihaz bilgilerini ilk satıra, diğer satırlara IP ve servis alanlarını yazın. Aynı protokol ve portu tek raporda tekrarlamayın. Yanıtsız bir UDP sonucu belirsiz kalır. Belirtilmeyen servisler önceki durumunu korur. Geçmişte servis geçişleri ve eski adresler görünür. Tarihler yerel kayıt veya aktarım zamanıdır. Eski raporları güncel gözlem olarak aktarmayın.

- **Normal aktarım** mevcut kayıtları günceller ve yeni cihazları ekler. Eksik cihazlara dokunmaz.
- **Yalnızca yeni cihazları ekle** mevcut kayıtları korur.
- **Tam kurum listesi** yalnız tüm kurumun güncel listesini yüklerken kullanılmalıdır. Raporda eksik olan kayıtları silmeden çevrimdışı işaretler. Kısmi servis raporlarında bu seçeneği kullanmayın.

Aynı kurum içinde farklı MAC adresleri aynı IP'yi kullanıyorsa çakışmayı önce doğrulayın. Bir satır hatalıysa aktarım kaydedilmez. MAC yoksa eşleştirmede IP kullanılır. IP farklı bir cihaza tahsis edilmişse bilgilerini kontrol edin.

## Kayıtlı cihazlarla çalışmak

- Yeşil onay çevrimiçi, kırmızı eksi çevrimdışı, turuncu ünlem kontrol gerekli anlamına gelir. Fareyi simgenin üzerine getirerek durum, son kontrol ve varsa ping süresini görebilirsiniz.
- **Ping** tek adrese bir kontrol gönderir. Yanıt yoksa cihaz turuncu görünür ve son görülme tarihi korunur. **Sürekli ping** son sonucu gösterir. Durdurulduğunda son gözlem kaydedilir.
- **Ping ▾** menüsü tüm kayıtları, çevrimdışı cihazları veya kontrol gerektirenleri kapsayabilir. Yalnız filtrelenmiş kayıtları işlemek için tablo başlığındaki kutuyu ve **Seçililere ping** düğmesini kullanın.
- **••• → Ağ klasörü** ile cihazın `\\IP` paylaşım kökünü Windows Gezgini’nde açın. Tek bir cihaz için ayrıca onay istenmez. Windows erişim izni veya oturum bilgisi isteyebilir.
- **••• → Uzak masaüstü** ve **••• → VNC** işlemleri, programın kendi bağlantı sekmelerini kullanır. Hızlı bağlantı seçilen IP’yi otomatik doldurur. Aynı IP başka kurumlarda da kullanılabildiğinden program bu adrese göre kayıtlı parola seçmez. Oturum bilgileri gerekirse giriş penceresi açılır. **BT Çantası → Sekmede bağlan** ile bir adres de girebilirsiniz.
- **••• → SSH** veya cihaz ayrıntılarındaki **SSH** ile dahili SSH bağlantı formunu açın. Kurum adı, IP ve düzenlenebilir 22 numaralı port hazır gelir. Kullanıcı adını ve kimlik doğrulama bilgilerini girip **Kaydet ve bağlan** düğmesine basın. Parolayı hatırlama başlangıçta kapalıdır. **BT Çantası → Sekmede bağlan → SSH** üzerinden IP, bilgisayar adı veya `sunucu:2222` biçiminde özel port da girebilirsiniz.
- **Uyandır** ile seçilen cihazı ve MAC adresini doğrulayın. Tek cihaz için önceden kutu işaretlemeniz gerekmez. Birden fazla cihaz için **Düzenle → Toplu uyandırmaya dahil et** seçeneğini kullanın. Bilgisayarın Wake-on-LAN desteği açık olmalıdır. Her gönderimin ardından 20 saniye beklenir ve ping denenir. Ping yanıtı gelmemesi tek başına uyandırmanın başarısız olduğunu göstermez.
- Birden fazla cihazı seçince **İşlemler** menüsü açılır. Etiket ve not ekleme eski metni korur. Tür değişikliği seçili kayıtlara uygulanır. Filtre değişiminde görünmeyen cihazlar seçimden çıkar.

Kurum seçimi ağ bağlantısını veya VPN'i değiştirmez. Özellikle farklı kurumlar aynı adresleri kullanıyorsa işlemi başlatmadan önce doğru ağa bağlı olduğunuzu kontrol edin. **Durdur** sonraki işlemleri keser. Başlatılmış Windows pencerelerini kapatmaz.

## Yerel saklama

Kayıtlar normal kurulumda `%LOCALAPPDATA%\notepaddot\network.sqlite3`, taşınabilir kurulumda `data\network.sqlite3` içinde saklanır. Son kurum hatırlanır. Kurumlar aynı yerel dosyada ayrı kimliklerle tutulur. Bu dosya şifreli değildir. Notlara parola yazmayın. Yedek için uygulamayı tamamen kapattıktan sonra dosyayı kopyalayın.

**Tara** cihazları keşfeder. **Bağlantı testi** yalnızca seçtiğiniz cihaz ve kısayol için çalışır.
