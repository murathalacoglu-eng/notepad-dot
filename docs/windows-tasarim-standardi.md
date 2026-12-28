# Notepad. Windows arayüz standardı

## Ortak görünüm

Uygulamanın açık teması `ui_style::notepad_light_visuals` üzerinden yüklenir. Yeni bir çalışma alanı eklerken tema ayarlarını ve sistemin Segoe UI yazı tiplerini devralın. Paneli boyamak için `ui_style::fluent` renklerini kullanın. Bu sayede ortak bir renk değişikliği bütün çalışma alanlarına yansır. Kullanıcının kaydettiği diğer temaları ve belge biçimlendirmesini koruyun.

| Amaç | Kaynak | Açık tema |
| --- | --- | --- |
| Çalışma alanı | CANVAS | #F6F8FB |
| Form ve tablo yüzeyi | Color32::WHITE | #FFFFFF |
| Ana metin | INK | #1E2B3C |
| İkincil metin | MUTED | #526378 |
| İnce ayırıcılar | EDGE | #DDE4EC |
| Birincil işlem | BLUE | #0C60B5 |
| Üzerine gelinen satır | HOVER | #EDF4FD |
| Seçilen satır | SELECTED | #DEEDFF |

- Sistem vurgusunu metin seçimi ve pencere ayrıntılarında koruyun. Erişilebilirlik için her durumun renk dışında bir metni veya simgesi de olsun.
- Gövde metni 14, ikincil bilgiler 12–13, ana bölüm başlığı yaklaşık 20 mantıksal piksel olsun. Kod ve belge yazı tiplerini kendi ayarları yönetsin.
- Genel kontrollerde 5, özet kartlarında 8, form yüzeyinde 10 piksel köşe yarıçapı kullanın. İçerik yoğunluğuna göre 8 piksel aralık ve 12–16 piksel panel payı ayırın.

## Yerleşim ve etkileşim

Sol gezinme şeridi ve sağ bağlantı araçları mevcut sekme sırasını, yeniden konumlandırmayı ve daraltma davranışını korur. Sekmede simge ile kısa ad birlikte yer alır. Etkin seçim mavi bir işaretle vurgulanır. Araç çubuğunda tek bir ana işlem belirginleşir. Seyrek kullanılan işlemler kısa bir menüde toplanır.

- Ana işlem için `ui_style::fluent::primary`, bağlam menüleri için `menu::popup_menu` ve `menu::plain_row` kullanın.
- Formlarda aynı sütundaki alanların başlangıçlarını hizalayın. Klavye odağını görünür tutun. Dar pencerede gereken alanları kaydırılabilir bırakın.
- Tabloda başlıklar ve hücreler aynı genişlikleri paylaşmalı. Büyük listeler görünür satırları çizmelidir. Seçili ve üzerine gelinen satırlar ayrışmalıdır.
- Kartlar filtrelenebilir özetler içindir. Aynı veriyi hem başlıkta hem kartta hem de tabloda tekrar etmeyin.
- Uzun işlerde kullanıcıya işlemin kapsamını, ilerlemesini ve sonucunu gösterin. Önceki gözlemlerle güncel doğrulamaları ayırt edin.

## Görsel kontrol

Dar ve geniş pencerelerde, boş ve dolu listelerde kontrol edin. Türkçe uzun etiketler, seçili satır, klavye odağı, iletişim pencereleri ve zaman alan arka plan işlemlerini deneyin. Test verileri kişisel bağlantı, parola veya belge içermemeli. Renk ve ölçü değişikliklerinden sonra başlık, durum çubuğu, gezinme, form ve tablo testlerini birlikte çalıştırın.
