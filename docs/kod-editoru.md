# Notepad. · Kod editörü kılavuzu

[Örnek dosyalar](kod-ornekleri/) · [Yazım denemesi](Yazim.txt) · [Düzenleme araçları](editor-kilavuzu.md)

## İlk beş dakika

1. **Ctrl+O** ile `index.php` ve `fiyatlar.js` dosyalarını birlikte aç. Açma penceresi tüm dosyalarla başlar. PHP dosyasındaki HTML, CSS ve JavaScript parçalarının renklerini incele.
2. Tüm dillerde değişken veya fonksiyon adına bir kez tıklayınca imleç yerleşir. Çift tıklayınca adın tamamı seçilir. PHP’de `$tutar` için dolar işareti de seçime dahildir. `toplam` çağrısına Ctrl ile tıkla veya F12 kullan. Alt+Sol ile önceki konuma dön.
3. **Ctrl+Alt+O** ile dosyadaki, **Ctrl+Alt+T** ile projedeki simgeleri ara. **Ctrl+P** kutusuna `@toplam` yazarak dosyada, `#toplam` yazarak proje klasöründe tanım arayabilirsin.
4. `hata.py` dosyasında bir kapanış parantezi bilerek eksik bırakıldı. Alttaki sorun sayısına tıkla. F8 ile hataya git. `oran` sonrasına `)` ekle ve çizginin kalktığını kontrol et. Ctrl+. yalnızca düzenleyicinin veya dil sunucusunun önerebildiği düzeltmeleri sunar.
5. Python dosyasında boş satıra `de` yaz. İlk öneri olan `def` şablonunu Tab ile kabul et. İsim ve parametre alanları arasında Tab ve Shift+Tab ile dolaş. Öneri listesi kapalıyken Tab girinti uygular.
6. `etiketler.html` dosyasında `section` adına tıkla, F2’ye bas, `article` yaz. Önizlemede iki etiketi kontrol et ve uygula. `renkler.css` içinde renk altındaki şeride tıkla veya komut paletinden **Renk seç** komutunu çalıştır.
7. Birkaç satır seçip üstteki **</>** menüsünden **Kod taslağı** komutunu çalıştır. Yeni sekmede değişiklik yapıp **Taslağı uygula** düğmesine tıkla. Önizlemeyi kabul edince asıl belge güncellenir. Bu sırada asıl belge değiştiyse uygulama engellenir.

## Günlük kullanım

| Kısayol veya denetim | İşlev |
| --- | --- |
| Ctrl+Shift+P | Komut paleti. Yeni komutlar Klavye kısayolları penceresinden atanabilir. |
| Ctrl+Shift+Boşluk | Önerileri aç. Oklarla seç, Tab veya Enter ile uygula, Esc ile kapat. |
| Alt+F6, Shift+Alt+F veya Ctrl+Alt+F | Seçili bloğu veya belgenin tamamını biçimlendir. Ctrl+Z ile geri al. |
| Ctrl+Alt+O / Ctrl+Alt+T | Dosyadaki veya projedeki simgeleri ara. |
| F12 veya Ctrl+tıklama | Yerel tanıma git. Belirsizlik varsa proje sembollerini ara. |
| F2 | Kod odağında sembolü, dosya ağacında dosyayı yeniden adlandır. |
| Ctrl+. | Uygun öneri varsa hızlı düzeltmeyi önizle. |
| F8 / Shift+F8 | Sonraki / önceki soruna geç. |
| Ctrl+F2 / Ctrl+Shift+L | Tüm metin eşleşmelerini birlikte düzenle. Kapsam ayrımı yapmaz. |
| Ctrl+Alt+B | İmlecin bulunduğu bloğu katla veya aç. Soldaki ok aynı işi yapar. |
| ± | Kaydedilmiş sürümle farkları göster. Bir değişikliği geri almak için yanındaki ↶ simgesini kullan. Yeni satırlar bu listede görünür, editör kenarında işaretlenmez. |
| Alt çubuktaki dil adı | Belgeye özel dil seç, aynı uzantıdaki dosyalar için varsayılanı belirle veya otomatik algılamaya dön. |

Alt çubuktaki dil menüsünden otomatik önerileri, satır numaralarını ve üst konum çubuğunu yönetebilirsin.

### Dosya türü ve dil seçimi

Notlar'da **+** ile oluşturulan not uzantısız başlar. **F2** ile tam adını yaz. Örneğin `TatilUygula.gs` Google Apps Script, `sayfa.html` HTML, `Toplantı.md` Markdown olarak açılır. Uzantıyı silersen uygulama kendiliğinden `.md` eklemez. Eski `TatilUygula.gs.md` gibi kod notları diskteki gerçek adlarıyla görünür. Editör bu notları renklendirirken içteki tanınan kod uzantısını kullanır. Bu kural Notlar klasörü dışındaki Markdown dosyalarını etkilemez.

Klasörler ve FTP/SFTP'de uzun dosya adları kısaltılırken uzantı görünür tutulur. Uzantılar gizliyse görünüm seçeneklerinden **Dosya uzantıları** kutusunu işaretle.

Dosya açıldığında editör uzantıyı tanır. Örneğin `.html` ve `.htm` HTML olarak, `.md` Markdown olarak açılır. Yeni, isimsiz bir belgede `<!doctype html>` veya `<html>` ile başlayan içerik de HTML olarak tanınır.

- **Belgeye özel seçim** için alt çubukta dil adına tıkla ve dili seç. Örneğin yalnızca `şablon.txt` için HTML seçebilirsin. Aynı dosyayı yeniden açtığında seçim hatırlanır. İsimsiz sekmeler de oturumla veya Ctrl+Shift+T ile geri geldiğinde dilini korur.
- **Otomatik algıla** seçeneği o dosyaya özel tercihi kaldırır. Varsa uzantı için belirlediğin varsayılan kullanılır.
- **Hatırla** geçerli dili aynı uzantıya sahip diğer dosyalar için de varsayılan yapar. **Sıfırla** bu uzantı ayarını kaldırır.

### Google Apps Script

`.gs` dosyaları otomatik renklendirilir. Boş bir sekmeye `SpreadsheetApp.getActiveSheet()` gibi tanınan bir servis çağrısı yapıştırırsan editör dili algılayabilir. Gerekirse alt çubuktan **Google Apps Script** seç. Elle seçtiğin dil yapıştırma sırasında korunur.

`SpreadsheetApp.` veya `GmailApp.` yazıp önerilerden birini **Tab** ile tamamlayabilirsin. Öneriler sık kullanılan servis çağrılarını kapsar. Kodu biçimlendirmek için **Alt+F6** kullan. Markdown içinde kod bloğunun dilini `gs` olarak belirt.

## Dil destek tablosu

56 profilin ikisi metin ve Markdown içindir. Aşağıdaki 54 kod ve yapılandırma profilinde renkler, yerel sözcük önerileri ve genel editör araçları yerleşiktir. Sembol bulma kuralları dile göre değişir. Bir isim eşleşmesi, iki değişkenin aynı kapsama ait olduğunu kanıtlamaz.

| Dil veya profil | Yerleşik sözdizimi denetimi | Ek özellikler |
| --- | --- | --- |
| PHP | Tree-sitter | Çevrimdışı PHP 8.4 kataloğu, parametre ipuçları, dolar işaretli adlar ve karma HTML görünümü |
| JavaScript ve JSX, TypeScript, TSX | Tree-sitter | Fonksiyonlar, sınıflar ve kod şablonları |
| Python | Tree-sitter | Tanımlar, sınıflar, girintili şablonlar |
| SQL | Tree-sitter, genel SQL | MySQL, PostgreSQL, SQLite ve T-SQL seçimi öneri sözlüğünü değiştirir. Veritabanı bağlantısı kurulmaz. |
| HTML ve XML | Tree-sitter | Etiket kapatma, F2 ile eşlenmiş basit etiket adını değiştirme. XML biçimlendirme yerleşiktir. |
| CSS | Tree-sitter | Renk şeritleri, HEX, RGB ve HSL seçici |
| JSON | Tree-sitter | Girintileme ve sıkıştırma |
| Vue, Svelte, Less, SCSS, JSONC | Temel renklendirme | Vue ve Svelte içindeki tanınan script ve style parçalarında ek denetim |
| C, C++, C#, Java, Kotlin, Rust, Go, Ruby, Swift, Dart, Lua, R, Perl, Scala, Clojure, Elixir, Haskell, Julia, Visual Basic, Pascal, Groovy, Zig | Temel renklendirme | Yaygın tanım kalıpları ve sözcük önerileri |
| Bash, PowerShell, Batch, YAML, TOML, INI, dotenv, Registry, Dockerfile, Makefile, Nginx, Apache, GraphQL, Diff, CMake, LaTeX, Kubernetes | Temel renklendirme | Genel metin araçları ve dile göre sözcük önerileri |

Karma PHP belgelerinde HTML ve gömülü script/style sınırları yaklaşık algılanır. İç içe şablonlarda ve dile özgü bazı SQL ifadelerinde yanlış renkler veya uyarılar görülebilir. Kod içindeki SQL metnini seçip **SQL önizlemesi** komutunu kullanabilirsin. Önizleme ilk 2.000 karakteri gösterir.

## Dil sunucusu ve çalıştırma

- **</> → Dil sunucusu** ile güvendiğin, stdio destekli bir Windows EXE’si seç. Gerekiyorsa önce bağımsız değişkenleri yaz. Örneğin sunucu istiyorsa `--stdio` kullanılabilir. Bu sürüm basit, boşlukla ayrılmış bağımsız değişkenleri destekler.
- Sunucu, kullanıcı yetkilerinle ayrı işlem olarak çalışır ve dosyaları okuyabilir. Notepad. sunucu kurmaz. Etkin sekme veya dil değişince oturum biter. Uzak dosyalarda ve .env dosyalarında sunucu devre dışıdır.
- Tür ve kapsam bilgisine dayalı tamamlama, tanıma gitme, hızlı düzeltme, yeniden adlandırma ve diğer dillerin biçimlendirmesi sunucunun sağladığı işlevlere bağlıdır. Sunucu olmadan F2, eşlenmiş HTML/XML etiketleri dışında seçili adı değiştirir.
- Çok dosyalı LSP işlemlerinde yalnızca desteklenen metin değişiklikleri önizlenir. Diğer dosyalar yerelde açık ve temiz olmalıdır. Dosya oluşturma, taşıma, silme ve sunucudan gelen çalıştırma komutları uygulanmaz. Değişiklikler sekmelere uygulanır. Kaydetme ve geri alma belge bazındadır.
- **Çalıştırma profili** ekranında çalışma klasörünü ve komutu kontrol et. Örneğin Python kuruluysa örnek klasöründe `python hesap.py` kullanılabilir. **Kaydet** komutu saklar, **Çalıştır** ayrı CMD oturumuna gönderir. **Durdur** o oturumu kapatır. Özel anahtar veya parola içeren komutları profile kaydetme.

## Boyut ve hız sınırları

1 MiB üzerindeki belgelerde, 65.536 bayttan uzun satırlarda veya 100.000 satır aşıldığında yerleşik kod analizi kısıtlanır. İlk 65.536 renk aralığı işlenir. 8 MiB ve üzerindeki dosyalar mevcut parçalı büyük dosya düzenleyicisinde açılır. Proje sembol araması .gitignore kurallarını dikkate alır ve klasör başına en fazla 20.000 giriş, toplam 64 MiB içerik ve 12.000 sembol tarar. Bu sınırlar arayüzün yanıt vermesini korumak içindir.

## Kod katlama

Kod analizi tamamlandığında birden çok satıra yayılan `{ }`, `[ ]` ve `( )` bloklarının solunda bir ok görünür. Satır numaraları kapalıyken de oka tıklayabilirsiniz. Aşağı bakan ok bloğu kapatır, sağa bakan ok yeniden açar. Bir işlevin içindeki diziyi katlayıp sonra işlevi kapatırsanız işlevi yeniden açtığınızda dizi katlı kalır.

**Ctrl+Alt+B** imlecin bulunduğu bloğu açıp kapatır. **Ctrl+Shift+P → Tümünü genişlet** etkin sekmedeki tüm blokları açar. Arama sonucuna gittiğinizde o satırı gizleyen bloklar açılır. Katlama metni değiştirmez. Kaydettiğinizde görünmeyen satırlar da dosyaya yazılır.

Büyük dosya modunda ve kod analizi sınırını aşan belgelerde katlama okları gösterilmez. Geri alma, yineleme ve toplu değiştirme işlemleri blokların konumlarını değiştirebildiğinden katlamalar açılır.
