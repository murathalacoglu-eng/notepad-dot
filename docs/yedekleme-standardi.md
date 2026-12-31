# Notepad. yedekleme standardı

## Her geliştirme için tamamlanma koşulları

1. Özelliğin hangi kalıcı verileri ürettiğini belirle. Tercihler için UserPreferences, bağlantılar için Book veya Account, görevler için Plan kullan. Yeni dosya veya saklama noktası ekleniyorsa aşağıdaki envantere işle. Geçici, dış veya özellikle taşınmayan verinin nedenini belirt.
2. Aynı değişiklikte şifreli dışa aktarma, içe aktarma, doğrulama, yükleme öncesi anlık kopya ve geri alma davranışını uygula. Her yeni alan için varsayılandan farklı örnek değerle kaydetme ve geri yükleme testi yaz. Yeni zorunlu alanlarda biçim sürümünü artır. Eski yedeklerin eksik bölümünü boş veri kabul ederek yerel veriyi silme.
3. Yalnız uygulamanın hatırlaması istenen parolaları taşı. Windows hesabına bağlı yerel veriyi desteklenen uygulama API’siyle oku ve yeni hesapta yeniden koru. Parola, geçmiş, geçici anahtar ve belge içeriğini günlüğe veya hata mesajlarına yazma. Tarayıcı profilini, çerezleri ve erişim belirteçlerini toplama.
4. Sadece açıkça tanımlanmış hedeflere yaz. Dizin dışına çıkış, aygıt adı, bağlantılı klasör, yinelenen giriş ve boyut sınırı denetimlerini ekle. Metinleri UTF-8 ile koru. Yerel not, taslak ve kurtarma kopyasını sessizce ezme. Dış dosyalara, kayıt defterine veya çalışan görevlere yedekten keyfî komut uygulama.
5. Kullanıcıya önizlemede kapsamı ve taşınmayan verileri bildir. Yeni makinede komut zamanlamaları ve Windows CMD bütünleştirmesi için açık seçim al. Hesap, izin, sunucu veya dizin değiştiğinde yeniden doğrulama gereksinimini belirt.
6. Kaynağı erişim dışı bırakarak hem boş hem dolu hedefte dene. Yanlış parola, değiştirilmiş arşiv, eski sürüm, iptal, çakışma, yarım kalan işlem ve geri dönüş senaryolarını güncelle. Gerçek kullanıcı kayıtlarını test verisi olarak kullanma. Uygulama kılavuzunu güncelle. Bu koşullar yerine gelmeden değişikliği tamamlanmış sayma.

Windows test grubundaki `new_profile_storage_requires_a_backup_decision` bilinen profil, Windows koruması ve kayıt defteri çağrılarını kullanan yeni Rust modüllerinin burada sınıflandırılmasını zorunlu tutar. Mevcut modüle eklenen yeni alanları veya başka depolama API’lerini tek başına saptayamaz. Bu nedenle kod incelemesi ve özelliğe özel gidiş dönüş testi de zorunludur.

## Saklama envanteri

| Kaynak modül | Kapsam ve karar |
| --- | --- |
| app_identity.rs | Kurulu ve taşınabilir profil kökü hedefte yeniden bulunur. |
| preferences.rs | Tercihler, dil, görünüm, kısayollar, Hızlı Erişim, geçmiş, pano ayarları ve panel düzeni tam serileştirilir. |
| code.rs | Dosya bazında elle seçilen sözdizimi dili `code_settings.file_languages` altında şifreli tercih yedeğine girer. Yerel dosyanın yolu veya uzak hesabın kimliği ve dosya yolu aynıysa seçim yeniden kullanılır. Bu alanı içermeyen eski yedekler hedefteki seçimleri korur. |
| explorer_ui/navigation.rs | `explorer.places` altında yerel favoriler, sıraları, adları, grupları, sabitleme, görünüm ve arama seçenekleri ile son klasörler şifreli tercih yedeğine girer. Görünüm kaydı olmayan eski yedeklerde hedefteki favoriler ve görünüm korunur. Oturumdaki geri ve ileri adımları, geçici dizin listeleri, kaydırma belleği ve erişim denetimleri taşınmaz. |
| remote/desktop.rs | FTP, FTPS ve SFTP favori yolları ve sıraları `explorer.places.remote` alanında, adları, grupları ve sabitleme bilgisi `remote_tags` alanında hesap kimliği ve tam uzak yola göre şifreli tercih yedeğine girer. Etiket bölümü olmayan eski arşivlerde mevcut hedef bilgileri korunur. Favori düzenleyicisinde kaydedilmemiş değişiklikler, arama ve sunucu dizin listeleri geçicidir. |
| about.rs | Yalnız ayar konumunu gösterir. |
| remote.rs | FTP, SFTP ve SSH kayıtları ile bağlantı eşleşmeleri kasada taşınır. |
| remote/vault.rs | Hatırlanan hesap parolaları, RDP, VNC, Tarayıcı, DB, gruplar ve kayıtlı geçmiş yeni hesapta korunur. |
| remote/api.rs ve remote/api/ | Book.api içinde kayıtlı istekler, klasörler, testler, ölçüm ayarları, maskeli son 50 istek ve kullanıcının sakladığı en fazla 50 özet şifreli kasayla taşınır. Kimlik, özel başlık ve ortam değerlerini saklamak açık seçim gerektirir. Adres ve gövde kayda dahildir. Yanıtlar, geçici dosya yolları, özel CA, hedef izni, doğrulama kodu ve ham ölçümler taşınmaz. Geri yükleme ağ isteği başlatmaz. Eski yedi kapsamlı sıralamada Tümü 6 olarak kalır, API kapsamı 7 eklenir. |
| remote/work.rs | RDP, VNC ve dahili tarayıcı profillerinin görev çubuğu tercihi şifreli yedekte taşınır. `browser_taskbar` alanı yoksa dahili tarayıcı sekmede açılır. `taskbar` alanı yoksa RDP ve VNC ayrı pencerede açılır. Harici tarayıcı seçimi korunur. Canlı pencere tanıtıcıları ve oturuma özel geçici seçimler taşınmaz. |
| remote/work/viewer/tools.rs | VNC bağlantı kaydındaki pano paylaşımı hesapla taşınır. Oturumdaki ekran seçimi, geçici paylaşım değişikliği, zoom, duraklatma, basılı tuşlar, ekran görüntüsü ve bekleyen dosya listesi kalıcı değildir. Bunlar oturum kapanınca bırakılır. |
| remote/work/viewer/files.rs | VNC dosya görünümü ve uzak açılış klasörü profille taşınır. Bridge izni, kesilen öğeler, geçici kopyalar, çakışma kararları, devam eden işler, aktarılan dosyalar ve oturum günlüğü yedeklenmez. |
| remote/work/vnc_options.rs | Genel VNC ayarları (`vnc_defaults`) ve önceki bağlantı tercihlerinin kodlama, renk, JPEG, sıkıştırma, CopyRect, başlangıç ölçeği, ekranı kaplama, zil, fare tuşları, imleçler, pano kısıtlaması, salt okunur ve paylaşımlı oturum tercihleri şifreli yedekte taşınır. Eski yedeklerde eksik tercihler varsayılanları kullanır. Fare konumu ve imleç resmi kaydedilmez. |
| remote/work/sites.rs | Anahtar simgesiyle kaydedilen site girişleri adres, kullanıcı adı ve parolayla şifreli kasada durur. Yedek biçimi 3 bu girişleri taşır. 1 ve 2 sürümleri yüklenirken hedefin site girişleri korunur. Düz metin bağlantı listesine eklenmez. |
| remote/jobs.rs | Görevler, Git projeleri, ortak klasör kimlikleri, bağımsız indirme ve gönderme zamanları, CMD komutları, DB yedek planları ve çalışma geçmişi taşınır. Zamanlamaların geri açılması seçilmedikçe iki Git yönü de kapalı kalır. Harici SQL arşivlerinin silme listesi yeni makinede sıfırlanır. |
| remote/jobs/transfer.rs | Şifreli taşıma, bekleyen işlem ve önceki profil. İç içe yedek oluşturulmaz. |
| remote/recovery.rs | FTP kayıt kurtarma metinleri ve karakter kodlaması taşınır. |
| remote/server/conflict.rs | Uygulamanın sakladığı aktarım kopyaları taşınır. |
| remote/ui.rs | Aktarım kopyaları klasörünü açar. |
| network.rs | Ağ envanteri, tercihler ve geçmiş SQLite anlık kopyasıyla taşınır. |
| network/insight.rs | Windows bağlantı noktalarını okur. Sistem kaydı taşınmaz. |
| notes.rs | Uzantısız notlar, Markdown, desteklenen metin ve kod notları (örneğin `.gs`, `.html`) tam dosya adlarıyla şifreli yedeğe alınır. Önceki `.md` dosyaları korunur. Geri yüklemede notlar birleştirilir ve aynı adlı farklı içerikler ayrı tutulur. |
| sheets/model.rs | Sütun başlığı, türü, genişliği ve hücre formülleri tablo verisiyle saklanır. Hücre biçimi için eklenen isteğe bağlı `style` alanı eksikse varsayılan biçim uygulanır. Eski tablo dosyaları açılabilir. |
| sheets.rs, sheets/store.rs, sheets/access.rs, sheets/protection.rs | `Notes/*.nptab` sürüm 1 ve `Notes/*.table` sürüm 2 SQLite tabloları okuma kilidi altında şifreli notlar bölümüne kopyalanır. Sürüm 2 varsayılanında dosyanın kendi anahtarı vardır. İsteğe bağlı parola modunda anahtar Argon2 ile türetilir ve dosyaya yazılmaz. Sütunlar, satırlar ve sınırlı önceki düzenleme XChaCha20-Poly1305 ile saklanır. Parola değişikliği önceki düzenleme kaydını temizler. Parola profil yedeğine girmez. Kurtarmada kilitli tabloların biçimi ve kayıt yapısı doğrulanır, hücre doğrulaması parolayla açılışta yapılır. Eski tablolar korunur, yeni sürüme ayrı adla kaydedilir. Çakışan içerikler numaralı kopya olur. Dış dizinler profil yedeği dışında kalır. Kasa ve bağlantı alanları yalnızca profil kimliğini içerir. |
| groups.rs, explorer.rs, remote/work.rs | Notların sanal klasörleri, kapalı dallar ve dosya adı eşleştirmeleri ayarlardaki `explorer.note_groups` içinde saklanır. İçe aktarımda aynı adlı notun yeni dosya adı kullanılır. SSH ve FTP/SFTP klasörleri, kapalı dallar ve hesap kimlikleri kasada `Book.ssh_groups` ve `Book.ftp_groups` alanlarında ayrı tutulur. Üç yapı da şifreli profil yedeğine dahildir. Grup içermeyen eski veriler ana listede açılır. Arama, seçili grup, iletişim kutusu ve sürükleme durumu geçicidir. |
| tab.rs | Adlandırılmış geçici taslaklar notlar gibi birleştirilir. |
| session.rs | Ana pencerenin metin sekmeleri, elle seçilen dilleri ve kaydedilmemiş metinleri taşınır. Eski oturumlarda dil alanı bulunmadığında otomatik algılama kullanılır. Medya, geçici önizleme ve büyük dosya gövdeleri dışarıda kalır. |
| spell/dictionaries.rs | Kişisel sözlük taşınır. Sistem dil paketleri ayrıca kurulur. |
| terminal/history.rs | Uygulamanın kalıcı CMD geçmişi yeni hesapta tekrar korunur. |
| terminal/integration.rs | CMD tercihi isteğe bağlı olarak hedefte yeniden uygulanır. Başka başlangıç komutlarının üzerine yazılmaz. |
| terminal/profile.rs | Ayrı Windows Terminal başlatıcısı yerel kurulum yoluna bağlıdır. |
| win_ffi.rs | Kullanıcının Windows koruma anahtarı makinede kalır. |
| win_ffi/workspace.rs | WebView2 kasası, çerezler ve yerel site güven istisnaları taşınmaz. Kullanıcı tarafından seçilen CSV hesapları şifreli pakete eklenebilir. |
| win_file_assoc.rs | Dosya ilişkilendirmeleri hedef Windows kurulumuna aittir. |
| windows_integration.rs | Sistem renkleri ve yerel pencere durumu Windows tarafından sağlanır. |
| print.rs | Kurulu tarayıcıları okur, program dosyalarını taşımaz. |
| crash_report.rs | Yerel tanılama günlüğü kapsam dışıdır. |
| startup_timing.rs | Yerel performans günlüğü kapsam dışıdır. |

### VNC dosya görünümü

Bağlantı kaydının `file_view` alanı yerel ve uzak klasör geçmişini, uzak açılış klasörünü (`remote.startup`), son aktarım hedeflerini, favorileri, sütun genişliklerini, sıralamayı, gizli öğe tercihini, panel oranını, satır boyunu, kısayolları ve aktarım çekmecesinin açık durumunu saklar. Hesap metni paylaşılırken klasör yollarının da dahil olduğunu dikkate alın. Pano izinleriyle yardımcı etkinliği, geçici kopyalar, bekleyen işler ve oturum günlüğü bu alana yazılmaz. Geri yüklemede dosya aktarımı başlatılmaz. Eski kayıtlarda bu alan isteğe bağlıdır.

### Ortak bağlantı klasörleri

`remote/work/directory.rs` içindeki `Book.directory` klasör kimliklerini, yollarını, üyelikleri, rengi, favoriyi, sıralamayı ve görünüm tercihlerini saklar. Tam yedekte bağlantı kasasıyla birlikte aktarılır. Tüm hesapların metin çıktısında klasörler ve üyelik yolları saklanır. İçe aktarırken yerel hesap kimlikleriyle bağlantılar yeniden kurulur. Eski kasanın ilk ortak klasör kaydından önceki şifreli içeriği bir kez `pre-groups.npvault` uzantılı yerel kopyada korunur. Geçici filtreler, seçim, sürükleme ve geri alma geçmişi yeni bilgisayara taşınmaz.
