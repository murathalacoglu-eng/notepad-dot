# Notepad. ile uzak bağlantılar

## Ortak klasörler

**FTP/SFTP, SSH, RDP, VNC, Tarayıcı ve DB** aynı klasörleri gösterir. Klasör simgesiyle ana listeye yeni klasör ekleyin. Örneğin RDP'de oluşturduğunuz **Merkez** klasörünü DB'de de seçebilirsiniz. Her sekmede o türe ait hesaplar listelenir. **Tümü** düğmesiyle bağlantıları tek ağaçta görebilirsiniz.

| İşlem | Nasıl yapılır |
| --- | --- |
| Alt klasör | Klasöre sağ tıklayın veya Ctrl+Shift+N kullanın. |
| Ad değiştir | F2 ile yeni adı yazın. Değişiklik tüm sekmelere yansır. |
| Taşı | Sürükleyip hedef klasöre bırakın veya sağ tık menüsünden hedefi seçin. |
| Birden fazla hesabı taşı | **Tümü** görünümünde Ctrl veya Shift ile seçip bir klasöre sürükleyin. |
| Yapıyı çoğalt | Ctrl+C ve Ctrl+V ile boş bir klasör ağacı kopyalayın. Hesaplar çoğaltılmaz. |
| Klasörü kaldır | Delete ile onay penceresini açın. İçindeki hesaplar ve alt klasörler bir üst düzeye geçer. Adı çakışan alt klasöre sıra numarası eklenir. |
| Geri al | **⋯ → Klasör işlemini geri al** veya odak klasördeyken Ctrl+Z kullanın. |
| Görünümü düzenle | Sağ tık menüsünde renk, favori ve sıra seçeneklerini kullanın. **⋯** menüsünden boş klasörleri, sayıları ve sekmeler arasında klasör takibini ayarlayın. |

Bu işlemler kayıtlı bağlantıların düzenini değiştirir. Sunucudaki dosya ve dizinlere işlem yapılmaz. İlk geçişte aynı yoldaki klasörler birleştirilir. Açık ve kapalı dallar her sekme için ayrı tutulur.

## İlk bağlantı

Sağ kenardaki **RDP**, **VNC** veya **TARAYICI** sekmesini açın. Sekmeyi başka bir kenara taşıdıysanız **Görünüm → Bağlantılar** menüsünden de erişebilirsiniz.

| İşlem | Nasıl yapılır |
| --- | --- |
| Hızlı RDP | Üst kutuya `kullanıcı@sunucu:3389` yazın, Enter’a basın ve oturum bilgilerini girin. Etki alanı için `ALAN\kullanıcı` biçimini kullanabilirsiniz. |
| Hızlı VNC | Kayıtlı bağlantıya tek tıklayınca üst alana adres ve port gelir. Ok düğmesiyle veya kayda çift tıklayarak bağlanın. Elle adres yazıp Enter’a basarsanız yeni bir hızlı bağlantı açılır. Varsayılan port 5900’dür. Farklı port için `192.0.2.8:5901` yazın. |
| Web paneli | `https://192.0.2.8:44390` gibi bir adres girin. Protokol yazmazsanız HTTPS kullanılır. |
| Sık kullanılan bağlantı | **+** düğmesiyle ad, grup, adres ve notları girin. **Favori** seçeneği kaydı listenin üstüne alır. |
| Açık oturumlar | İki veya daha fazla oturumda üstteki yerleşim düğmeleriyle yan yana, alt alta veya dört bölmede çalışın. **1** tek görünüme döner. |

## SSH ve FTP/SFTP bağlantılarını gruplama

**SSH** veya **FTP/SFTP** panelinin üstündeki klasör düğmesiyle grup oluşturun. Alt grup için klasöre sağ tıklayıp **Yeni klasör** seçin. Bağlantı formunda **SSH klasörü** veya **FTP/SFTP klasörü** alanını kullanın. Var olan bağlantıyı sürükleyin veya sağ tıklayıp **Klasöre taşı** seçin. Hesabı klasör dışına çıkarmak için **Klasöre taşı → Ana liste** seçin. Alt klasörlerde, RDP, VNC ve Tarayıcı kayıtlarında sağ tıklayıp **Ana listeye taşı** seçebilirsiniz.

Klasörleri F2 ile yeniden adlandırabilir, sürükleyerek başka bir grubun altına taşıyabilirsiniz. Arama klasör adını, bağlantı adını ve adresini tarar. **Klasörü kaldır** alt grupları da kaldırır. İçlerindeki hesaplar ana listede kalır. Aynı SFTP hesabı dosya panelinde ve SSH panelinde farklı gruplarda yer alabilir. Hesabı gruplamak sunucudaki dosyaları taşımaz ve açık oturumları kapatmaz.

Oklar dalları açıp kapatır. Adresi görmek için bağlantının üzerine gelin. SSH’de çift tıklayarak oturumu açın. FTP/SFTP panelinde tek tıklamayla uzak klasörlere geçin. Hesap menüsündeki klasör yolu aynı adlı bağlantıları ayırt etmenizi sağlar.

## RDP, VNC ve dahili tarayıcı pencereleri

Dahili tarayıcı varsayılan olarak ana pencerede bir sekme açar. Belirli bir siteyi kendi penceresinde açmak için bağlantı ayarlarında **Görev çubuğunda ayrı göster** seçeneğini işaretleyin. RDP ve VNC için bu seçenek varsayılan olarak açıktır.

Ayrı pencere ekranın ortasında açılır ve boyutunu değiştirebilirsiniz. Klasörler, aktarımlar ve bağlantı listeleri ana pencerede kalır. Aynı oturum iki yerde birden görünmez.

- Mavi simge RDP’yi, mor simge VNC’yi, turkuaz simge tarayıcıyı gösterir. IPv4 adresinin son bölümü simgede görünür. Örneğin `192.168.1.114` için **114** yazılır. Diğer adreslerde **R**, **V** veya dünya simgesi kullanılır.
- Dahili tarayıcıda **Ctrl+L** adres çubuğunu seçer. **Sekmeye al** ile sayfayı yeniden yüklemeden ana pencereye taşıyabilirsiniz. Chrome veya sistem tarayıcısıyla açılacak şekilde kaydettiğiniz adresler seçtiğiniz uygulamada açılır.
- İnce başlık çubuğu her zaman görünür. Sağ üstteki **Ekranı kapla** düğmesiyle büyüttüğünüzde Windows görev çubuğu da görünür kalır. **F11** veya **Ctrl+Alt+Enter** ile iki boyut arasında geçiş yapabilirsiniz. **Esc** ile normal pencereye dönersiniz.
- **Sekmeye al** bağlantıyı ana pencereye taşır. Tekrar ayırmak için sekmeye sağ tıklayıp **Görev çubuğunda ayrı göster** seçin. Oturumu kapatmak için **×** düğmesini kullanın.
- Her zaman sekmede açmak için bağlantıyı düzenleyip **Görev çubuğunda ayrı göster** işaretini kaldırın ve kaydedin. Açık oturumu geçici olarak taşımak bu tercihi değiştirmez.

## Bağlantıları düzenleme

- FTP/SFTP, SSH, RDP, VNC ve TARAYICI panellerinde **+** düğmesinin sağındaki **Hesapları yönet** simgesine tıklayın. İlgili hesap listesi açılır. Üstteki sekmelerden diğer bağlantı türlerine geçebilirsiniz.
- Hesaba sağ tıklayarak bağlantı açabilir, adresi kopyalayabilir, kaydı düzenleyebilir veya kaldırabilirsiniz. **Çoğalt** ile açılan yeni formda parolayı yeniden girin.
- Kayıtlı VNC hesabına çift tıkladığınızda bağlantı doğrudan başlar. Parola yoksa veya sunucu parolayı reddederse giriş penceresi açılır. **Parolayı hatırla** işaretliyse düzeltilen parola başarılı bağlantıdan sonra saklanır.
- Ana sekmede **F11** etkin uzak masaüstünü büyütür ve diğer panelleri gizler. Başlık çubuğu görünür kalır. Önceki düzene dönmek için **F11** veya **Esc** tuşuna basın. Görüntü oranı korunduğu için kenarlarda boşluk kalabilir. Görüntünün tüm alanı doldurması için **Yay** seçeneğini kullanın.
- Kayda bir kere tıklayınca adres ve notlar görünür. Çift tıklama bağlantıyı açar. Aynı hedef ve kullanıcı için açık sekmeye geçersiniz. Bağlantı henüz kuruluyorsa o sekmede bekleyebilir veya **×** ile iptal edebilirsiniz. Başarısız bir bağlantıyı yeniden denediğinizde aynı sekme kullanılır.
- **F2** kaydı düzenler. **Delete** ile seçilen kaydı kaldırabilirsiniz. Geçmiş bölümünden silme işlemi kayıtlı hesabı korur.
- Grup alanına `Firma/Ofis/Sunucular` yazın veya yanındaki okla mevcut gruplardan birini seçin. Kaydı başka gruba sürükleyerek taşıyın. Ctrl tuşunu basılı tutarak sürüklerseniz kopyası oluşturulur. Bir grubu sildiğinizde içindeki hesaplar ana listeye taşınır.
- Arama kutusu ad, adres, kullanıcı, grup ve notları tarar. Her bağlantı türü için son 50 başarılı bağlantı saklanır. Geçmişten bir kaydı seçebilir veya bağlantı menüsünden geçmişi temizleyebilirsiniz.
- Kayıtlı bağlantıya girmek için listeden o kaydı seçin. Aynı IP adresini elle yazarak hızlı bağlantı başlatmak kayıtlı hesabın parolasını kullanmaz.

## Parolalar ve aktarım

RDP, VNC ve tarayıcı bağlantı kayıtları FTP hesaplarıyla aynı Windows korumalı yerel dosyada tutulur. **Parolayı hatırla** seçeneğini kapatabilirsiniz. Tarayıcıdaki web formlarının kayıtlı parolalarını ve çerezleri WebView2 kendi profilinde yönetir.

**Bir bilgiyi kopyalama** · FTP/SFTP, SSH, RDP, VNC, Tarayıcı veya DB panelinde kaydı seçin. Alt bölümde ihtiyacınız olan adresin, kullanıcı adının veya kayıtlı parolanın yanındaki kopyalama simgesini kullanın. SQLite için dosya yolu kullanılır. Parola ekranda maskelense de panoya kopyalandığında okunabilir.

**Windows kurulumunda kayıt yerleri** · Bağlantıya yazdığınız ve hatırlanmasını istediğiniz parola `%APPDATA%\notepaddot\accounts.npvault` içindedir. Gömülü web sayfasındaki kayıt istemini kabul ettiğinizde WebView2, `%LOCALAPPDATA%\notepaddot\web\` altındaki ilgili site veya grup profilini kullanır. Harici tarayıcıda açılan sayfalar o tarayıcının kayıt ayarlarını kullanır.

**Görünüm → Bağlantılar → RDP → mRemoteNG · XML / CSV** yolundan dosyanızı seçin. RDP, VNC, HTTP ve HTTPS kayıtlarının gruplarını, adreslerini ve kullanıcı adlarını kontrol edip içe aktarın. Ekran, içe alınacak ve atlanacak kayıtların sayısını gösterir. mRemoteNG parolaları aktarılmaz. Tamamı şifrelenmiş bir dosya kullanıyorsanız önce mRemoteNG üzerinden okunabilir, parolasız bir dışa aktarım oluşturun.

## Yeni bilgisayara tek metinle taşıma

1. Eski bilgisayarda **FTP/SFTP → Metin olarak düzenle → Tümü** yolunu açın. Yalnızca belirli bir türü taşımak için onun sekmesini seçin.
2. Parolaları taşımak istiyorsanız **Kayıtlı parolaları dahil et** kutusunu işaretleyin. **Yedeği kopyala** düğmesine basın. Bu düğme kayıtlı hesapları kopyalar. Kaydetmediğiniz düzenlemeleri kapsamaz.
3. Yeni bilgisayarda aynı **Tümü** ekranında **Yapıştır** düğmesine basın. **Değişiklikleri önizle** seçeneğiyle hesapları ve klasörleri kontrol edip **Kaydet** düğmesine basın.
4. FTP eşleşmeleri duraklatılmış başlar. Yerel klasör yollarını, sunucudaki hedefleri ve silme seçeneklerini kontrol ettikten sonra eşleştirmeyi sürdürün.

Yedek FTP, FTPS, SFTP, SSH, RDP, VNC ve tarayıcı kayıtlarını, bağlantı ayarlarını, notları, favorileri, boş grupları ve daraltılmış klasörleri kapsar. Hedefteki diğer kayıtlar korunur. Aynı yedeği yeniden uygulamak aynı kayıtları çoğaltmaz.

**Parolalı yedek açık metindir.** Yalnızca güvenli bir ortamda saklayın. Aktarım bitince panodaki ve pano geçmişindeki kopyaları temizleyin. SSH özel anahtarlarını ayrıca taşıyın. SSH sunucu kimliği ve TLS sertifikası için güven kararlarını yeni bilgisayarda tekrar doğrulayın. WebView2'nin sakladığı web formu parolaları, çerezler ve açık oturumlar bu metne dahil edilmez.

## VNC bağlantı ayarları

**VNC** panelinde IP alanının yanındaki dişliye tıklayın. **VNC · Genel ayarlar** ekranında tercihlerinizi seçip **Kaydet**’e basın. Bu ayarlar kayıtlı bağlantılara, geçmişe ve doğrudan IP ile açılan oturumlara uygulanır. Açık oturumlar kesilmez. Yeni ayarlar yeniden bağlandığınızda devreye girer.

| Tercih | Ne zaman kullanılır? |
| --- | --- |
| Dengeli | İlk bağlantıda Tight, JPEG kalitesi 6 ve CopyRect kullanılır. Sıkıştırmayı sunucu belirler. |
| Hızlı yerel ağ | Aynı ağdaki bilgisayarlarda sıkıştırma 1 ve JPEG kalitesi 8 ile başlayın. |
| Düşük bant | Yavaş bağlantılarda sıkıştırma 7 ve JPEG kalitesi 3 ile başlayın. |

Bu düğmeler yalnızca görüntü aktarımını ayarlar. Fare, erişim ve pano tercihlerinizi korur.

- **Kodlama** için Tight, ZRLE veya Raw seçin. Raw sıkıştırma kullanmaz. Tight ile JPEG ve sıkıştırma düzeylerini 0–9 arasında ayrı ayrı ayarlayabilirsiniz. Daha yüksek JPEG kalitesi daha fazla ayrıntıyı korur. Sunucu bu tercihleri desteklediği ölçüde uygular.
- **256 renk** açıldığında Tight yerine ZRLE istenir. Raw seçiliyse Raw korunur. Bu modda uzak imleci sunucu çizer. **CopyRect**, sunucunun ekranda zaten bulunan bölgeleri yeniden kullanmasına izin verir.
- **Fare** bölümünde varsayılan **Anlık · Windows** seçeneği yerel imleci ekran yenilemesinden bağımsız gösterir. **Uzak şekli izle** ile sunucunun gönderdiği imleci izleyebilir veya çizimi sunucuya bırakabilirsiniz. Yerel gösterge için ok, nokta, küçük nokta veya gizli seçilebilir. Sunucu imleç biçimi gönderirse yerelde izleme modunda ok yerine bu biçim kullanılır. Sağ ve orta tuşların işlevleri değiştirilebilir.
- **Görüntü** bölümünde pencereye sığdırabilir veya %25–250 arasında ölçek seçebilirsiniz. İsteğe bağlı olarak ekranı kaplayarak başlatabilir ya da sunucu zil gönderdiğinde küçültülmüş pencereyi geri getirebilirsiniz.
- **Salt okunur** ile fare, klavye ve pano girişini durdurun. **Panoyu kapat** tüm VNC bağlantılarında pano paylaşımını devre dışı bırakır. Tek bir bağlantı için ayrıca bağlantı formundaki **Panoyu paylaş** seçeneğini kullanın. **Paylaşımlı oturum** varsayılan olarak açıktır. Kapatmak aynı sunucudaki diğer izleyicilerin bağlantısını kesebilir.

## Ekran boyutu ve monitör seçimi

- RDP veya VNC araç çubuğunda **Sığdır → Akıllı boyut** ile görüntü pencere boyutunu izler ve en boy oranını korur. **Gerçek boyut (1:1)** seçeneği uzak ekranın bir pikselini yerel ekranda bir piksel olarak gösterir. Kaydırıcıyla %25 ile %250 arasında büyütüp küçültebilirsiniz. Görüntü pencereyi aştığında kaydırma çubuklarını kullanın.
- RDP hesabına sağ tıklayıp **Bağlantıyı düzenle** seçeneğini açın. **Panoyu paylaş** yanındaki listeden çözünürlük seçin. **Otomatik** seçildiğinde RDP oturumu, bağlantı anında Notepad. penceresinin bulunduğu monitörün fiziksel çözünürlüğünde açılır. Örneğin 2560 × 1440 monitörde, sekme küçük de olsa uzak masaüstü 2560 × 1440 olarak istenir. **Sığdır** ile görüntü sekmeye küçülür, **F11** ile tam boyutuna çıkar. Bağlantı sırasında pencereyi başka bir monitöre taşırsanız görüntü yeni alana sığar. Yeni monitörün çözünürlüğünü kullanmak için yeniden bağlanın. Elle seçtiğiniz çözünürlük değişmez.
- VNC üst çubuğundaki **A** ile görüntü pencereye sığar ve pencere boyutu değiştikçe ölçek güncellenir. Elle yakınlaştırdığınızda taşan alanları kaydırma çubuklarıyla görebilirsiniz. Görüntü dikey olarak taşıyorsa tekerlek görüntüyü yukarı ve aşağı kaydırır. Sığdığında tekerlek hareketi uzak bilgisayara iletilir.
- VNC üst çubuğunda **1**, **2** veya **3** ile monitörü seçin. **Tümü** birleşik görüntüye döner. Dar pencerelerde **Ekran** ya da **VNC → Ekran** menüsünü kullanın. Ekran değişince bağlantı açık kalır. Fare seçtiğiniz monitörün koordinatlarına göre çalışır.
- İki monitör tek geniş görüntü olarak geliyorsa **Ekran → Yan yana → 2** seçin. Üst üste duran iki ekran için **Alt alta → 2** seçin. Bu seçenekler görüntüyü eşit parçalara böler. Farklı boyuttaki ekranlarda sunucu destekliyorsa **Otomatik** düzeni kullanın.
- Sunucu tek bir geniş görüntü gönderiyorsa **Ekran → Yan yana → 3** ile eşit genişlikte üç bölüm tanımlayın. Ardından **Ekran 1**, **Ekran 2** veya **Ekran 3** seçin. Dikey düzen için **Alt alta** seçeneğini kullanın. **Otomatik** sunucunun bildirdiği düzene döner. Sunucunun paylaşmadığı monitörler bu yolla görüntülenemez.

## Pano ve dosyalar

- **KLASÖRLER** panelinde dosyaya tek tıklayarak seçin. Açmak için çift tıklayın veya **Enter** tuşuna basın. Tek tıklamayla önizlemeyi **Görünüm → Tek tıklamayla dosya önizleme** ile açabilirsiniz. Birden fazla öğe seçmek için Ctrl veya Shift tuşunu kullanın. **Ctrl+C** ile kopyalayın, hedef klasöre tıklayıp **Ctrl+V** ile yapıştırın. Ana klasöre yapıştırmak için panelin üstündeki klasör adına tıklayın.
- RDP'de uzak klasöre tıklayıp **Ctrl+V** kullanın. VNC masaüstünde **Ctrl+V** dosya panelini açmadan yapıştırır. Yerel bir dosyayı göndermek için **Dosyalar** bölümünü açıp uzak klasörde **Ctrl+V** kullanın veya aşağıda anlatılan Bridge özelliğini etkinleştirin. Dosya aktarımına başlamadan önce sunucu ve klasörü kontrol edin.

- RDP için **Panoyu paylaş** seçeneğini açın. Uzak bilgisayarın ilkeleri ve istemci destekliyorsa metin ve dosyaları iki yönde kopyalayabilirsiniz. Yerel sürücüler otomatik paylaşılmaz.
- **KLASÖRLER** panelinden bir veya daha fazla dosyayı ya da klasörü RDP oturumuna sürükleyin. Bırakınca dosyalar Windows panosuna alınır. Uzak bilgisayarda istediğiniz klasörü açıp **Ctrl+V** ile yapıştırın.
- VNC görüntüsüne tıklayarak klavyeyi uzak masaüstüne yönlendirin. Üst çubuktaki **Ctrl+Alt+Del** ve **Win** uzak bilgisayara gönderilir. **Ctrl** veya **Alt** düğmesini seçip bir tuşa basın ya da uzak ekrana tıklayın. Değiştirici tuş işlemden sonra bırakılır. **Duraklat** görüntüyü dondurur ve uzaktan denetimi durdurur. Devam ettiğinizde tüm görüntü yenilenir.
- **Uzak bilgisayardan kopyalamak** için orada metni seçin. **Ctrl+C** veya üst çubuktaki kopyalama simgesini kullanın. Yerel uygulamada **Ctrl+V** ile yapıştırın.
- **Uzak bilgisayara yapıştırmak** için yerelde metni kopyalayın. VNC ekranında hedef alana tıklayın ve **Ctrl+V** veya yapıştırma simgesini kullanın. İki tarafta da metin panosu paylaşımı açık olmalıdır. Üst çubukta **⋯ → Panoyu paylaş** seçeneğini kontrol edin. Metin başına sınır 1 MiB'dir. Arka plandaki oturumlar yerel panoya yazmaz.
- **VNC dosyaları** için TightVNC 2.x dosya aktarımı ve pano paylaşımı açık, salt okunur mod kapalı olmalıdır. Üst çubuktaki klasör simgesi dosya desteği algılandığında görünür. Dar pencerelerde VNC menüsüne bakın. FTP hesabı gerekmez.
- **Masaüstü** ve **Dosyalar** arasında geçiş yaparken oturum açık kalır. Etkin panelin kenarı vurgulanır. **Tab** diğer panele geçer. **F5** yalnızca bu görünümde seçimi karşı panele kopyalar. **Ctrl+R** klasörü yeniler. **⋯ → Dosya kısayolları** altında değiştireceğiniz komutu seçip yeni tuşa basın. Kullanılan bir tuş seçerseniz iki komut yer değiştirir.
- **Uzak başlangıç klasörü** için ilk açılışta kullanıcının Masaüstü aranır. Birden fazla olası hesap varsa son konum veya kullanıcı klasörleri gösterilir. Yıldız menüsündeki **Açılış klasörü yap** ile o bağlantıya özel konum seçebilir, **Masaüstü (otomatik)** ile yeniden arayabilirsiniz.
- **Ctrl+C** kopyalar, **Ctrl+X** keser. Hedef klasörü açıp **Ctrl+V** kullanın veya klasöre sağ tıklayıp **Klasöre yapıştır** seçin. **Esc** bekleyen kesmeyi iptal eder. Aynı panelde klasöre veya üst klasör satırına sürüklemek taşır, Ctrl ile sürüklemek kopyalar. Paneller arasında sürükleme kopyalar, Shift ile sürükleme taşır.
- **Uzakta kesme** aynı VNC oturumunun dosya panellerinde geçerlidir. Dışarıdaki Windows Gezgini’ne aktarmak için **Ctrl+C** kullanın. İki bilgisayar arasındaki taşımada her dosya kopyalandıktan sonra tekrar okunup karşılaştırılır. Bu işlem fazladan ağ trafiği oluşturur. Atlanan veya doğrulanamayan dosya kaynakta kalır. Daha önce başarıyla taşınanlar iptal edildiğinde geri alınmaz.
- **Ctrl+L** veya **Alt+D** ile tam yol yazın ya da adres çubuğundaki bir klasöre tıklayın. **Alt+↑** üst klasöre, **Alt+←** ve **Alt+→** geçmişe gider. Yıldız menüsü sürücüleri, favorileri ve son klasörleri gösterir. Yerel tarafta Masaüstü, İndirilenler ve Belgeler de bulunur.
- **Ctrl+F** ile açık klasörü filtreleyin. `*.pdf` veya `rapor?.xlsx` gibi ifadeler kullanabilirsiniz. **Esc** filtreyi temizler. Satır boyunu değiştirmek için Ctrl basılıyken fare tekerleğini çevirin. Sütun çizgilerini sürükleyin veya çift tıklayarak boyutlandırın.
- **Klasörleri karşılaştır** açık iki listedeki aynı adlı dosyaların boyutunu ve tarihini karşılaştırır. İki saniyeye kadar tarih farkları göz ardı edilir. **Farklar** yalnızca farklı görünen öğeleri listeler. İçerikler ve alt klasörler taranmaz. Bu işlem dosyalara yazmaz. Gizli öğeler kapalıyken uzak tarafta yalnız nokta ile başlayan adlar ayırt edilebilir.
- **F2** ile adı satırda değiştirin. **Ctrl+Shift+N** yeni klasör oluşturur. **Alt+Enter** seçimin ayrıntılarını gösterir. **Delete** kalıcı silme için onay ister.
- **Gönder →** soldaki seçimi sağdaki klasöre, **← İndir** sağdaki seçimi soldaki klasöre kopyalar. Klasöre çift tıklayarak girin. Ctrl veya Shift ile birden fazla öğe seçin. Sütun başlığına tıklayarak sıralayın. İki liste arasındaki çizgiyi sürükleyerek genişliklerini ayarlayın. Alan daralırsa **Yerel** ve **Uzak** arasında geçiş yapın.
- **Windows’a kopyalama** için sağdaki dosyaları seçip **Ctrl+C** yapın. **Hazır** yazınca Windows Gezgini'nde **Ctrl+V** ile yapıştırın veya **Windows’a sürükle** tutamacını kullanın. Geçici dosyalar Notepad. kapanıncaya kadar kullanılabilir. Büyük dosyalarda doğrudan **İndir** düğmesini tercih edin.
- **Gönderme** için yerel dosyaları VNC ekranına bırakın veya üst çubuktaki yapıştırma düğmesini kullanın. Hedefi seçin ve **Buraya gönder** düğmesine basın. Panodaki görseller PNG dosyası olarak gönderilebilir. İki liste arasında da sürükleyebilirsiniz.
- **Çakışmalarda** üzerine yazma, yalnızca yenileri alma, atlama veya iki kopyayı saklama kararınızı tüm dosyalara uygulayabilirsiniz. Klasörler birleştirilir. **Aktarımlar** bölümünde yönü ve hızı izleyin, bekleyenleri çıkarın veya çalışan işi iptal edin. Bir VNC oturumundaki işler sırayla çalışır. Tamamlanan kayıttaki klasör simgesi hedef klasörü açar. Sağ tık menüsündeki **Son hedefe kopyala** ile aynı hedefi yeniden kullanabilirsiniz. İptal, tamamlanmış dosyaları geri almaz. Bağlantı kesilirse uzak dizinde .part veya .bak kalabilir. **Tekrar dene** aktarımı yeniden başlatır.
- **Bridge ile uzak Windows Gezgini** için `NotepadDotBridge.exe` dosyasını uzak PC’ye kopyalayın ve orada açın. **Bu oturum için etkinleştir** düğmesine basın ve yardımcı pencereyi küçültün. Notepad. içindeki ilgili VNC bağlantısında **⋯ → Gezgin’de dosya kopyalama** seçeneğini açın. Bu izin yalnızca o bağlantı için geçerlidir. Uzak Gezgin'de **Ctrl+C** ile seçtiğiniz dosyalar indirildikten sonra kendi klasörünüzde **Ctrl+V** kullanın. Ters yönde, yerelde kopyaladığınız dosyaları uzak Gezgin'de açık klasöre **Ctrl+V** ile gönderin. Windows sürücü yolları desteklenir. Hedef belirlenemezse panelden seçin.
- Yardımcı, F23 ve F24 ile dosya yollarını metin panosunda paylaşır. Diğer bağlı izleyiciler de görür. Yalnızca güvenilir oturumda etkinleştirin. Kullanım bitince uzak yardımcıyı kapatın. Yardımcı ağ bağlantısı açmaz ve otomatik başlamaz.
- **−** ve **+** ile uzaklaştırın veya yakınlaştırın. **1:1** ile gerçek boyuta geçin. Tekrar tıklayarak pencereye sığdırın. **Yenile** sunucudan tüm görüntüyü yeniden ister. **⋯ → Salt okunur** ile uzak bilgisayara fare ve klavye girdisi göndermeden ekranı izleyebilirsiniz. Dar sekmelerde araçlara **VNC** menüsünden erişebilirsiniz. Ayrı penceredeki kalem simgesi bağlantı ayarlarını açar.
- Bu VNC istemcisi şifrelenmemiş bağlantı kullanır. Güvendiğiniz ağda veya VPN üzerinden kullanın.

### VNC dosyayı indiremiyorsa

**Uzak dosya kullanımda** uyarısı (Windows 32 veya 33) uzak bilgisayardaki bir uygulamanın dosyayı ya da dosyanın bir bölümünü kilitlediğini gösterir. Notepad. dosyayı ilk açışta kilitle karşılaşırsa kısa aralıklarla üç kez daha dener. Bu sırada **İptal** kullanılabilir.

Kilit sürerse uzak bilgisayarda belgeyi kaydedip kapatın. **Dosyalar → Yeniden dene** ile indirmeyi başlatın. Program dosyanın güncel boyutunu yeniden alır. Dosya açık kalacaksa uygulamadaki **Kopyasını kaydet** seçeneğiyle kapalı bir kopya oluşturup o dosyayı indirin.

Uyarı **Bu bilgisayardaki dosyayı kapatın** diyorsa yerel hedef dosyayı kullanan uygulamayı kapatın. Aktarım yarıda kesildiyse eksik dosya mevcut dosyanın üzerine yazılmaz.

## Tarayıcı

**TARAYICI** panelinde kayıtlı bir hesabı seçin. Alt bölümdeki kullanıcı adı ve maskeli parolanın yanındaki kopyalama simgelerini ayrı ayrı kullanın. İlgili kutuya **Ctrl+V** ile yapıştırın. Boş alanlarda kopyalama düğmesi devre dışıdır. Bu düğmeler Notepad. bağlantı kaydına aittir. Tarayıcının kendi parola yöneticisindeki bilgileri okumaz. Pano geçmişi ve bulut eşitlemesi için Windows dışlama işareti kullanılır. Kopyalanan değer siz değiştirene kadar etkin panoda kalabilir.

RDP, VNC ve tarayıcı sekmelerinde üst çubuktaki kalem simgesi bağlantıyı ve notları tek tıklamayla düzenlemeye açar. Mevcut notu okumak için fareyi kalemin üzerinde bekletin.

Kaydın açılış seçeneğini Notepad., sistem tarayıcısı veya listede yer alan kurulu bir tarayıcı olarak ayarlayın. Gömülü sayfa için Windows WebView2 Runtime gerekir. **Ctrl+L** adresi seçer. **Ctrl+T** hızlı adres kutusuna geçer. **Ctrl+D** sayfayı favorilere eklemek için kayıt ekranını açar.

Bağlantılar varsayılan olarak ayrı tarayıcı profillerinde açılır. Aynı grupta oturum bilgilerini ortak kullanmak için ilgili kayıtlarda **Bu grupta çerezleri paylaş** seçeneğini etkinleştirin.

Sertifika uyarısında sunucu adresini ve SHA-256 parmak izini yöneticinizin verdiği değerle karşılaştırın. Doğrulayabiliyorsanız yalnızca bu oturumda devam edebilir veya o sertifikayı kaydedebilirsiniz. Kayıt ekranında **Sertifikayı unut** ile kalıcı izni kaldırabilirsiniz.

**Bu adrese her zaman güven** ayarı seçilen HTTPS adresi ve portu için ad uyuşmazlığı, süre aşımı ve geçersiz sertifika uyarılarını atlar. Sertifika değiştiğinde de geçerlidir. Sunucu kimliğini doğrulamadan bağlanmak, aynı adresi kullanan başka bir sunucuya bilgi göndermenize yol açabilir. Bu ayarı yalnızca güvendiğiniz ağlarda kullanın. İzin bu bilgisayarda saklanır, hesap yedeğine girmez. Kaldırmak için ilgili sekmedeki **⚠ TLS** düğmesine basın. Daha önce ayrıca kaydettiğiniz sertifikalar için **Sertifikayı unut** seçeneğini de kullanabilirsiniz.
