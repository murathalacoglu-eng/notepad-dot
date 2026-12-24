# Notepad. ile uzak bağlantılar

## İlk bağlantı

Sağ kenardaki **RDP**, **VNC** veya **Tarayıcı** sekmesini açın. Sekmeyi başka bir kenara taşıdıysanız **Görünüm → Bağlantılar** menüsünden de erişebilirsiniz.

| İşlem | Nasıl yapılır |
| --- | --- |
| Hızlı RDP | Üst kutuya `kullanıcı@sunucu:3389` yazın, Enter’a basın ve oturum bilgilerini girin. Etki alanı için `ALAN\kullanıcı` biçimini kullanabilirsiniz. |
| Hızlı VNC | IP adresini girip Enter’a basın. Varsayılan port 5900’dür. Farklı port için `192.0.2.8:5901` yazın. VNC sunucusunun bildirdiği masaüstü adı bağlantıdan sonra sekmede görünür. |
| Web paneli | `https://192.0.2.8:44390` gibi bir adres girin. Protokol yazmazsanız HTTPS kullanılır. |
| Sık kullanılan bağlantı | **+** düğmesiyle ad, grup, adres ve notları girin. **Favori** seçeneği kaydı listenin üstüne alır. |
| Açık oturumlar | İki veya daha fazla oturumda üstteki yerleşim düğmeleriyle yan yana, alt alta veya dört bölmede çalışın. **1** tek görünüme döner. |

## Bağlantıları düzenleme

- Kayda bir kere tıklayınca adres ve notlar görünür. Çift tıklama bağlantıyı açar. Kayıt zaten açıksa o sekmeye geçersiniz. İkinci bir oturum için sağ tıklayıp **Yeni sekmede aç** seçeneğini kullanın.
- **F2** kaydı düzenler. **Delete** ile seçilen kaydı kaldırabilirsiniz. Geçmiş bölümünden silme işlemi kayıtlı hesabı korur.
- Grup alanına `Firma/Ofis/Sunucular` yazın. Kaydı başka gruba sürükleyerek taşıyın. Ctrl tuşunu basılı tutarak sürüklerseniz kopyası oluşturulur. Bir grubu sildiğinizde içindeki hesaplar ana listeye taşınır.
- Arama kutusu ad, adres, kullanıcı, grup ve notları tarar. Her bağlantı türü için son 50 başarılı bağlantı saklanır. Geçmişten bir kaydı seçebilir veya bağlantı menüsünden geçmişi temizleyebilirsiniz.
- Kayıtlı bağlantıya girmek için listeden o kaydı seçin. Aynı IP adresini elle yazarak hızlı bağlantı başlatmak kayıtlı hesabın parolasını kullanmaz.

## Parolalar ve aktarım

RDP, VNC ve tarayıcı bağlantı kayıtları FTP hesaplarıyla aynı Windows korumalı yerel dosyada tutulur. **Parolayı hatırla** seçeneğini kapatabilirsiniz. Tarayıcıdaki web formlarının kayıtlı parolalarını ve çerezleri WebView2 kendi profilinde yönetir.

**Görünüm → Bağlantılar → RDP → mRemoteNG · XML / CSV** yolundan dosyanızı seçin. RDP, VNC, HTTP ve HTTPS kayıtlarının gruplarını, adreslerini ve kullanıcı adlarını kontrol edip içe aktarın. Ekran, içe alınacak ve atlanacak kayıtların sayısını gösterir. mRemoteNG parolaları aktarılmaz. Tamamı şifrelenmiş bir dosya kullanıyorsanız önce mRemoteNG üzerinden okunabilir, parolasız bir dışa aktarım oluşturun.

**Dışa aktar** bu üç panelin kayıtlarını parolasız TOML dosyasına yazar. Notlar ve adresler dosyaya dahil edilir. **Metin olarak düzenle** ile toplu ekleme yapabilirsiniz. **Parolaları dahil et** seçilirse parolalar ekranda ve kopyaladığınız metinde açıkça görünür.

## Pano ve dosyalar

- RDP için **Panoyu paylaş** seçeneğini açın. Uzak bilgisayarın ilkeleri ve istemci destekliyorsa metin ve dosyaları iki yönde kopyalayabilirsiniz. Yerel sürücüler otomatik paylaşılmaz.
- VNC görüntüsüne tıklayarak klavyeyi uzak masaüstüne yönlendirin. **Ctrl+Alt+Del** düğmesi tuşları uzak makineye gönderir. Metin panosu için iki tarafta da paylaşım açık olmalıdır. Gömülü VNC üzerinden dosya kopyalama desteklenmez. **FTP/SFTP** düğmesi ayrı aktarım panelini açar. Doğru hesabı ve hedefi seçin.
- Bu VNC istemcisi şifrelenmemiş bağlantı kullanır. Güvendiğiniz ağda veya VPN üzerinden kullanın.

## Tarayıcı

Kaydın açılış seçeneğini Notepad., sistem tarayıcısı veya listede yer alan kurulu bir tarayıcı olarak ayarlayın. Gömülü sayfa için Windows WebView2 Runtime gerekir. **Ctrl+L** adresi seçer. **Ctrl+T** hızlı adres kutusuna geçer. **Ctrl+D** sayfayı favorilere eklemek için kayıt ekranını açar.

Bağlantılar varsayılan olarak ayrı tarayıcı profillerinde açılır. Aynı grupta oturum bilgilerini ortak kullanmak için ilgili kayıtlarda **Bu grupta çerezleri paylaş** seçeneğini etkinleştirin.

Sertifika uyarısında sunucu adresini ve SHA-256 parmak izini yöneticinizin verdiği değerle karşılaştırın. Doğrulayabiliyorsanız yalnızca bu oturumda devam edebilir veya o sertifikayı kaydedebilirsiniz. Kayıt ekranında **Sertifikayı unut** ile kalıcı izni kaldırabilirsiniz.
