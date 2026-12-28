# Notepad. CMD

**Ctrl+"** seçili klasörde yerel bir CMD oturumu açar. Klasör seçili değilse etkin belgenin klasörünü kullanır. Paneli gizlemek oturumu sonlandırmaz. Pencereyi küçülttüğünüzde CMD ve SSH için seçtiğiniz yükseklik korunur.

## Ayrı pencerede kullanma

Kurulumdan sonra Başlat menüsünde **Notepad. CMD** kısayolunu kullanın. Taşınabilir sürümde PowerShell üzerinden `Start-Process -FilePath .\NotepadDot.exe -ArgumentList --cmd -Wait` ile başlatabilirsiniz.

## Win+R ile kullanma

Kurulumda **Windows CMD özelliklerini geliştir** seçeneğini işaretleyin veya Notepad. içinde **Ayarlar → Windows CMD özelliklerini geliştir** seçeneğini açın. **Win+R** tuşlarına basıp `cmd` yazın ve Enter'a basın. Editörün açık olması gerekmez. Değişiklik yeni oturumlarda geçerlidir.

Bu kullanıcıya özel seçenek Windows Komut İşlemcisi'nin başlangıç kaydını kullanır. Başka bir başlangıç komutu varsa mevcut komut korunur ve özellik açılmaz. Böyle bir durumda **Notepad. CMD** kısayolunu kullanabilirsiniz. Ayarı kapattığınızda veya Notepad. kaldırıldığında uygulama yalnızca kendi eklediği kaydı kaldırır.

Başlatıcı yalnızca parametresiz, etkileşimli CMD oturumlarını kabul eder. Ek parametre alan CMD çağrılarında (örneğin `/c` ve `/k`), BAT görevlerinde ve yönlendirilmiş girişlerde düzenleyici devreye girmez. Windows'un kendi komut satırını tek seferlik açmak için `cmd /d` kullanın.

## Tuşlar

| Tuş | İşlem |
| --- | --- |
| Tab veya Ctrl+Space | Yerleşik komut, Git alt komutu, dosya ve klasör önerileri arasında ilerle |
| Shift+Tab | Önceki öneri |
| Sağ ok | Satırın sonunda gri öneriyi kabul et |
| Yukarı, aşağı veya Ctrl+R | Yazılan metinle başlayan geçmiş kayıtlarında dolaş |
| Home ve End | Satır başına ve sonuna git |
| Ctrl+W | Önceki sözcüğü sil |
| Ctrl+U veya Ctrl+K | İmlecin solunu veya sağını temizle |
| Esc | Satırı temizle |

Komutları gerçek Windows CMD çalıştırır. Uygulama içindeki çok satırlı yapıştırmalar çalıştırılmadan önce gözden geçirilir. SSH, çalışan programlar ve parola istemleri için komut tamamlama uygulanmaz.

Geçmişe belirli sık kullanılan komutlar eklenir. En fazla 250 kayıt kullanıcı hesabına bağlı Windows DPAPI korumasıyla `cmd-history.bin` içinde tutulur. Hassas bir komutu geçmiş dışında tutmak için başına boşluk koyun. Filtreler her gizli değeri tanıyamaz. Geçmişi temizlemek için oturumları kapatıp yerel Notepad. veri dizinindeki bu dosyayı kaldırın.
