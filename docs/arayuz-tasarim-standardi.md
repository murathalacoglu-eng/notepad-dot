# Notepad. arayüz bileşenleri ve kontrol listesi

Renk değerleri ve genel ölçüler için [Windows arayüz standardına](windows-tasarim-standardi.md), örnek bir tablo tasarımı için [DB kılavuzuna](db-gorsel-yonetim-kilavuzu.md) bakın.

## Her arayüz işi için başlangıç promptu

> Notepad. içinde [ekran veya işlem] üzerinde çalış. Önce kullanıcının en sık yaptığı üç işi ve bunlara ulaşmak için gereken adımları çıkar. Aynı işi yapan mevcut ekranları karşılaştır. Ortak denetimleri kullan, yeni bir desen gerekiyorsa önce ortak bileşene ekle. Bir bakışta seçimi, bir sonraki eylemi ve riskli işlemi anlaşılır kıl. Arama, klavye ve sağ tık aynı işlemleri aynı ad ve simgeyle sunsun. Uzun açıklamaları araç ipucuna taşı. İşlem sırasında yerleşim sıçramasın. Veri kaybına karşı iptal ve doğrulama sağla. Dar ve geniş pencerede, açık ve koyu temada, ölçeklendirmede ve uzun çevirilerde dene. Hangi davranışları test ettiğini ve kalan istisnaları bildir.

## Bileşen sözleşmesi

| Denetim | Kural |
| --- | --- |
| Düğme | Normal form satırı 28 pt, yoğun araç satırı 24 pt. Aynı satırda aynı yükseklik ve 6–8 pt ara kullan. Genişlik etikete uyar. Birincil eylem için dolu mavi, ikincil için nötr zemin, kaldırma için kırmızı simge kullan. Sadece simge içeren düğmelere açıklama ekle. |
| Onay kutusu | `ui_style::controls::Controls` ile `ui.check` veya `Check::new` kullan. Etikete tıklamak yeterli olmalı. Boş durumda görünür sınır, seçilide dolu zemin ve beyaz tik, kısmi seçimde çizgi, klavye odağında çevre çizgisi göster. |
| Açılır liste | `ui_style::controls::Choice` kullan. Kapalı düğme dar olabilir. Açık liste için ekrana göre alan ayır, taşınca kaydırma çubuğunu fare beklemeden göster. Uzun seçeneği okuyabilmek ve son öğeyi seçebilmek için yeterli yer bırak. |
| Ayarlar | Sık kullanılanları doğrudan erişilebilir tut. İlgili seçenekleri simgeli gruplara ayır. Aramayı geçici tut ve sonuç bulunamadığında temizleme yolu sun. İlgisiz ayarları değiştirme. |
| Sağ tık | `menu::context_menu`, `Symbol::row`, `Symbol::key` ve `menu::separator` kullan. 30 pt satır, 15 pt simge ve sağda gerçek kısayol. Önce aç veya çalıştır, sonra düzenleme ve kopyalama, en sonda ayrı grupta kaldır. Boş gruplara ayırıcı koyma. F2 ad değiştirsin. Proje ve bağlantı adları değiştirilirken kaynak yolları korunsun. |
| Renk | Açık tema değerleri için Windows standardındaki tabloyu kullan. Koyu ve özel temalarda metin, odak ve yüzey renklerini etkin temadan al. Durumu yalnız renkle anlatma. |

Yoğun veri hücreleri, editör içindeki işaretler ve Windows'un kendi menüleri doğal ölçülerini korur. Yeni ekranın testinde aynı işlemi en az bir başka bölümle karşılaştır. Kontrol sırası ayarlar, editör, dosyalar, hızlı erişim, Git ve görevler, aktarım, uzak bağlantılar ve DB şeklindedir.

## Not ve bağlantı grupları

Notlar, SSH ve FTP/SFTP için `groups::Panel` kullanın. Satırlar RDP, VNC, Tarayıcı ve DB ile aynı `remote::work::tree` çizimini, 20 pt yüksekliği, 1 pt satır aralığını ve dallanma çizgilerini kullanır. Kapalı klasörde sağa, açık klasörde aşağı bakan ok gösterin. Ağacın başına ek bir kök satırı koymayın. Başlıktaki düğme ana klasör, klasörün sağ tık menüsü alt klasör oluşturur. Ana listeye taşıma komutunu sağ tık menüsünde sunun. Arama sırasında eşleşen dalları geçici olarak açın. Klasör kaldırma onayında kayıtların ana listeye döneceğini belirtin.

Notlar başlığında tüm eylemler aynı `icon_button` bileşenini kullanır. Düğmeler 24 × 24 pt boyutundadır. Simgeler düğmenin ortasına çizilir. Vurgu renkli artı düğmesinde Yeni not ve Yeni tablo seçeneklerini göster. Panel daraldığında simgeler aynı boyutta kalır ve aralarındaki boşluk azalır. Not ve tablo satırları aynı derinlikte aynı dal, simge merkezi ve metin başlangıcını kullanır.

Yeni klasör ve Yeni alt klasör için `Symbol::NewFolder`, Yeni dosya için `Symbol::NewFile`, tablo için `Symbol::Table` kullan. Klasör aç işlemini açık klasör simgesiyle göster. Klasörler panelinin başlığı sabit kalır. Gezinme yolu alttaki satırda gösterilir. Yerel klasörlerin sağ tık menüsünün ilk grubunda sırasıyla Yeni dosya, Yeni klasör ve Yeni tablo yer alır.

Ortak iletişim kutusunda form genişliğini görünür alana uyarla. Kısa işlemleri 28 pt yüksekliğinde, sağa hizalı düğmelerle sun. Silme işlemlerinde varsayılan klavye odağını İptal üzerinde tut. Açıkça seçim gerektiren komutlara otomatik onay verme.

## Örnek uygulama ve doğrulama

Git projesi için `remote/jobs/projects/panel.rs` içindeki `more` işlevi kenar çubuğunda, proje başlığında ve üç nokta düğmesinde aynı menüyü kurar. Yeni komutları tek yerde tanımlayın.

| Grup | Kullanıcıya sunulan işlemler | Simge kimlikleri |
| --- | --- | --- |
| Çalıştır | İndir, karşılaştır ve gönder, klasörü aç | `Download`, `Upload`, `Folder` |
| Yönet | Adını değiştir (F2), düzenle, çoğalt | `Rename`, `Edit`, `Duplicate` |
| Kopyala | Depo adresi, klasör yolu | `Copy`, `Path` |
| Kaldır | Listeden kaldır ve onay bekle | `Delete` |

Her değişiklikte `ui_style/controls.rs` ve `menu.rs` içindeki etkileşim testlerini çalıştırın. Açılır listenin son öğesine kaydırmayı, kutuyu etiketinden değiştirmeyi ve pasif denetimi sınayın. Araç çubuğu ikinci satıra geçtiğinde açılır menünün arkasındaki düğmeler fare hareketiyle tetiklenmemeli. Ayarlar aramasını kapatıp yeniden açınca tüm seçenekler geri gelmeli.

## Yeni ekran eklerken

Ortak tema `crates/rustdown-gui/src/ui_style.rs` içinde kurulur. Renk, kenarlık, yarıçap ve etkileşimler için `ui_style/fluent.rs` kullanılır. Panel içinde yeni bir tema başlatmayın. Windows ölçeklendirmesi için boyutları egui noktalarıyla verin.

| Bölüm | Uygulama |
| --- | --- |
| Çalışma alanı | Beyaz belge yüzeyi, açık gri çevre, ince ayırıcı. Kod ve önizleme, belgenin yazı tipi tercihine uyar. |
| Başlık ve gezinme | Sistem yazı tipi, koyu metin, seçili sekmede mavi işaret. Kısa başlıklar uzun başlıklara yer bırakır. Simgeye geçildiğinde tam adı araç ipucunda koruyun. |
| Eylemler | Ekranın ana eylemi için `fluent::primary` kullanın. İkincil eylemlerde tema düğmeleri, menülerde `menu::Symbol` ve `menu::separator` kullanın. Kırmızıyı silme ve hata için ayırın. |
| Listeler | `fluent::row_fill` seçimi, fareyle vurgulamayı ve dönüşümlü satır rengini bu öncelikle uygular. Seçimi sol kenardaki işaretle de belirtin. |
| Veri | Sütun adını türün üzerine yerleştirin. Sayıları sağa, metni sola hizalayın. SQL, kaynak kod ve dosya yollarını gerektiğinde kopyalanabilir tutun. |
| Özet | Kartları karşılaştırılabilir az sayıda değer için kullanın. Aynı satırdaki simgelerin, başlıkların ve değerlerin başlangıcını hizalayın. |
| Boş durum | `fluent::empty_state` ile hiçbir kayıt eklenmemiş olması, aramada sonuç bulunmaması ve yükleme hatalarını ayrı gösterin. İlk kullanımda doğrudan eylem sunun. |
| Formlar | Kısa etiketleri aynı hizada tutun. İçerik kayarken ana işlem görünür kalsın. Uzun metinler diğer eylemleri pencere dışına itmesin. |
| Klasör ağacında gezinme | Yerel ve uzak ağaçlarda `explorer_ui::tree_keys` ile → ilk alt öğeyi, ← üst klasörü seçer. Yükleme bitince odağı yalnızca isteği başlatan satır hâlâ odaklıysa taşı. |
| Listede harfle seçim | Yerel ve uzak dosya listelerinde ortak `explorer_ui::typeahead` davranışını kullan. Yalnızca odaklı listede, geçerli sıralama ve filtreye göre satırı seçip görünür kıl. Açma işlemini Enter’a bırak. |
| Klasör seçimi | Seçiciyi alanın o anki tam yolunda açın. Klasör henüz yoksa en yakın mevcut üst klasörü kullanın. Geçerli başlangıç yolu yoksa seçimi Windows'a bırakın. İptal edildiğinde alanı değiştirmeyin. Görevler içinde `remote/jobs/ui.rs` dosyasındaki `pick_folder` işlevini kullanın. |
| Boyutlandırılabilir panel | `split::remember` ile panel kimliğini oluşturun ve dönen nesneyi panel çizimi sonuna kadar saklayın. Yalnızca kullanıcı ayırıcıyı sürüklediğinde tercih değişsin. Küçültme, geçici alan darlığı ve tam ekrandan dönüşte önceki boyutu kontrol edin. |

## Görsel kontrol

Arama başlığı sabit olan menülerde `ui.set_max_height` çağrısını ilk satır çizilmeden önce yapın. Bu çağrı dikey yerleşim imlecini başa taşır. Yalnızca sonuç listesini kaydırın. %100, %125 ve %150 ekran ölçeğinde arama kutusunun alt kenarı ilk komutun tıklama alanının üstünde kalmalı. Arama kutusuna tıklamak komut çalıştırmamalı.

1. Yeni ekranı 980 × 650 ve 1280 × 800 boyutlarında deneyin. Windows ekran ölçeği ve uzun çevirilerle de kontrol edin.
2. Seçili, üzerine gelinmiş, odaklanmış, devre dışı ve hatalı durumları karşılaştırın. Klavyeyle işlem yaparken odağın görünür kaldığını doğrulayın.
3. Boş liste, dolu liste ve arama sonucu görünümlerini açın. Seçim yapınca satırların konumu değişmemeli.
4. Veritabanında uzun bir nesne adı, Türkçe metin, NULL, sayısal alan ve çok satırlı bir tanım deneyin. Gösterim için yapılan biçimlendirme özgün SQL'i değiştirmemeli.
5. Testlerde örnek veriler kullanın. Ekran görüntülerini paylaşmadan önce kişisel dosya adlarını ve bağlantı bilgilerini kontrol edin.

## Diyaloglar ve form alanları

Yeni bir diyalog eklerken aşağıdaki kuralları uygulayın. Örnek olarak Notlar → Yeni klasör penceresini açın.

- Standart onay ve ad girişleri için `dialog::show` veya `dialog::show_wide` kullanın. Bağlantı ve veritabanı formlarında `remote::ui::dialog::sheet` düzenini koruyun. Özel yerleşimler için `dialog::modal` veya `dialog::movable` kullanın. Bağımsız `egui::Window` penceresinin içeriğine `crate::dialog::form(ui)` ile başlayın. Stili yalnızca pencere içinde değiştirin.
- Başlık işlemi anlatsın. Hedef klasörü `dialog::location` ile ayrı bir satırda gösterin. Uzun yolları kısaltın ve üzerine gelince tamamını gösterin. Alanın üstüne `dialog::field_label` ile kalıcı bir ad yazın. İpucunu örnek değer için kullanın.
- Tek satırlı bağımsız alanlarda `dialog::input` kullanın. En az 32 pt yükseklik, yatay 9 pt ve dikey 6 pt iç boşluk bırakın. Boş alanın dört kenarı da görünsün. Normalde 1 pt nötr çizgi, üzerine gelince 1,25 pt vurgu, odakta 1,75 pt belirgin vurgu kullanın. Odak değişirken alanın boyutu sabit kalsın.
- Standart pencerede 16 pt kenar boşluğu ve alanlar arasında 8 pt aralık bırakın. Eylem satırını ince bir çizgiyle gövdeden ayırın. Düğmeleri eşit boyutta ve sağda hizalayın. Dar pencerede alt alta sıralayın. Hata metnini ilgili alana yakın gösterin ve kullanıcının yazdıklarını koruyun.
- Açık, koyu, Paper ve Neon temalarında %100, %125, %150 ve %200 ölçeklerde boş, odaklı ve dolu alanları kontrol edin. Tab, Enter, Escape ve kapatma düğmesini deneyin. Ortak stili değiştirirken `folder_input_is_outlined_with_and_without_focus` testini çalıştırın. Windows'un yönettiği dosya seçicileri sistem görünümünü korur.

## Metin girişi

Formlarda yapıştırılan parçanın dışındaki boşluklar ortak `ui_style::paste` katmanında temizlenir. Elle girilen metne ve iç boşluklara dokunmayın. Kod, komut ve ham veri editörlerinde boşluklar anlamlıdır. Bu alanların yanıtını her karede `ui_style::paste::literal` ile işaretleyin. Belge üzerinde sağ tıklamak mevcut seçimi korumalıdır.

## Çift panelli dosya görünümü

VNC dosyalarında etkin paneli ince vurgu kenarlığıyla gösterin. Diğer taraftaki seçimi açık tonla koruyun. Yönlü ana düğmenin boyutu seçimle değişmesin. Adres, tam yol düzenleme ve filtreleme aynı satırı kullansın. Dosya adı solda, boyut sağda ve tarih yerel saatte görünsün. Sütun başlıkları içerikle aynı ölçüleri kullansın. Dar alanda önce tür, sonra tarih gizlensin. Daha dar alanda tek liste ve yerel / uzak geçişi kullanın.

Gezinme, sıralama, seçim ve filtreleme ağ isteği gerektirmediğinde mevcut listeyi kullanın. Liste yenilenince hâlâ var olan seçimleri isimle geri yükleyin. Kullanıcı açmadıkça bildirim için ek satır oluşturmayın. Kopyalama, yeniden adlandırma, silme ve yenileme kısayollarını etkin görünümün komutlarından okuyun. Dosya aktarım panelinde değiştirilen kısayol ana editörün veya masaüstü oturumunun tuşlarını değiştirmemeli.

## Yan sekmelerin liste ölçüleri

Klasörler görünümündeki `explorer_ui::tree_font(ui)` ve `explorer_ui::row_height(&font)` değerlerini kullanın. Tek satırlı listelere ek dikey boşluk vermeyin. Geçmiş ve Taslaklar gibi yol gösteren satırlarda ana yazı boyutunu koruyun, konumu ikinci satırda soluk renkle gösterin. Bağlantı klasörlerini `remote::work::directory::folder` ile çizin. Sağ tık, seçim, renk, sayaç ve sürükleme işlemlerini her protokol için ayrı ayrı yazmayın.

## Klavyeyle onay ve iptal

Yeni ekranlar için [klavye kullanım standardını](klavye-kullanimi-promptu.md) izleyin. Ortak pencerelerde `dialog::show` veya `show_wide` kullanın. Birincil işlem varsa Enter onu, yalnızca silme ve iptal seçenekleri varsa silmeyi seçer. Komut çalıştırma ve ayarları sıfırlama gibi işlemleri `Role::Explicit` olarak işaretleyin. Açık bir seçim olmadan bu işlemlere odak vermeyin.

Özel onay pencerelerinin ana düğmesi için `dialog::activate` veya `ui_style::fluent::default_primary`, sayfa içindeki onay kartları için `dialog::inline_confirm` kullanın. Aynı ekranda tek bir varsayılan işlem olsun. Seçim ve düzenleme alanlarına öncelik verin. Listelerde silme kısayolunu `explorer_ui::delete_key` ile odaklanmış satıra bağlayın. Kısayol mevcut onay akışını açmalı ve menüyle aynı doğrulamalardan geçmelidir.

## Ağaç görünümü ve bırakma hedefi

[Klasör ağacı standardını](klasor-agaci-promptu.md) izleyin. Ağaç düğmeleri için `explorer_ui::tree_controls`, dal menüleri için `explorer_ui::branch_controls` kullanın. Bırakma hedefini `remote::drag::feedback` ile işaretleyin. Hedef, öğe sayısı ve işlem birlikte gösterilmeli. Listeleri yeniden düzenlemeden, geçerli hedef üzerinde bekleyince alt dalları açın. Hesap grupları ve uzak dosya ağaçları ayrı kapsamda kalmalı.
