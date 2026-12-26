# Notepad. ile yerel ağ envanteri

Alt çubukta **HIZLI ERİŞİM** yanındaki **AĞ** düğmesini veya **Görünüm → AĞ** menüsünü açın. Yalnızca yönetmeye yetkili olduğunuz yerel ağları kullanın.

1. **Kurum ekle** ile bir kayıt oluşturun. **Ağımı bul** ile bağlı olduğunuz ağı seçin ve **Kurumu kaydet** ile onaylayın. Kurum seçimi bilgisayarın ağ bağlantısını değiştirmez.
2. Elinizde bir liste varsa **Yönet → CSV raporu al** ile UTF-8 bir dosyayı içe aktarın. İlk satırda başlıklar ve en azından `ip` sütunu gerekir. [Örnek CSV](ag-envanter-ornegi.csv) kurgusal kayıtlar içerir.
3. **Ctrl+F** ile cihaz adı, adres veya etiket arayın. Örneğin yazıcıları süzüp bir kayda tıklayın. Türü ve konumu kontrol ettikten sonra bir etiket veya bakım notu ekleyin.
4. **Son hareketler** ile kurum genelindeki değişikliklere, **Geçmiş** ile tek cihazın geçmişine bakın. “24 saattir görülmedi” ifadesi son gün içinde erişilebilirliğin doğrulanamadığını belirtir. Cihaz açık olsa da bu listede görünebilir.
5. İsterseniz her kurum için **Arka plan** ayarını açın. Boşta yenileme önce Windows ağ profilini kontrol eder ve yerel kayıtları kullanır. Yakın zamanda erişilmeyen cihazları kaçırabilir.

## Bilgiler nerede kalır?

Normal kurulumda `%LOCALAPPDATA%\notepaddot\network.sqlite3`, taşınabilir sürümde `data\network.sqlite3` kullanılır. Kurumlar aynı dosyada ayrı tutulur. Dosya şifrelenmez. Notlara parola eklemeyin. Yedek alırken bildirim alanındaki Notepad. simgesinden de çıkın ve uygulama kapandıktan sonra dosyayı kopyalayın.
