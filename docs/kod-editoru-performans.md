# Notepad. kod editörü performans ölçümleri

19 Aralık 2026 tarihinde Windows’ta `5b987f5` ile yerel geliştirme sürümünü aynı makinede Rust’ın `ci` profiliyle karşılaştırdım. Testler üretilmiş belgeler ve geçici klasörler kullanır. Gerçek kullanıcı dosyalarından içerik veya dosya yolu toplamaz.

## Yazma ve öneriler

Her ölçüm ısınmış düzenleyicide art arda 200 egui metin olayını kapsar. p95, ölçümlerin yüzde 95’inin tamamlandığı süredir. Ölçülen aralık girdi olayından editörün çizim komutlarını üretmesine kadardır. Windows giriş kuyruğu, ekran kartı, ekran yenilemesi, tüm uygulama panelleri ve uzak bağlantı süresi buna dahil değildir. Örnekler çok satırlıdır. Tek uzun satır, katlanmış bloklar ve parçalı büyük dosyalar farklı davranabilir.

| Belge | Önce p95 | Sonra p95 | Hedef |
| --- | ---: | ---: | ---: |
| PHP 100 KiB | 49,38 ms | 2,95 ms | 16 ms |
| JavaScript 100 KiB | 24,71 ms | 3,30 ms | 16 ms |
| PHP 1 MiB | 147,02 ms | 10,99 ms | 33 ms |
| JavaScript 1 MiB | 119,38 ms | 8,15 ms | 33 ms |

Her belgede eklenen 200 karakterin tamamı korundu. PHP’de 12.000 simgeli hazır bir proje diziniyle `file` sonuna `_` yazma ve öneri listesini çizme p95 süresi 0,276 ms oldu. Test ilk kaydın `file_get_contents` olduğunu her seferinde denetler. Eski sürümde ilgili öneri gelmediğinden bu senaryo için hız oranı verilmedi. İlk katalog yüklemesi bu ölçüme dahil değildir.

### Süre nerede harcanıyor?

100 KiB belgede tek ara ölçüm, milisaniye cinsinden. Satırlar birbirinden bağımsız ölçülmüştür. Arka plan raporu fark hesabı gibi diğer bazı işleri de içerir.

| İşlem | PHP | JavaScript |
| --- | ---: | ---: |
| Metni kopyalama ve ortasına karakter ekleme | 0,033 | 0,022 |
| Düzenleme aralığı ve LSP konumları | 0,196 | 0,078 |
| Karakter ve bayt konumu dönüşümü | 0,007 | 0,007 |
| Kaydedilmiş sürümden fark | 0,831 | 0,422 |
| Mevcut renk aralıklarını kaydırma | 0,286 | 0,282 |
| Arka plan çözümlemesi | 24,93 | 34,39 |
| 100. tuşta blok yerleşimi ve renklendirme | 1,20 | 1,47 |

16 KiB üzerindeki katlanmamış ham kod görünümünde değişmeyen satır gruplarının yerleşimi yeniden kullanılır. Metin değişirken eski renk aralıkları uyarlanır. Ayrıntılı çözümleme kısa bir duraklamanın ardından arka planda çalışır. Proje dizini arama istendiğinde hazırlanır.

## Biçimlendirme

İlk çalıştırma her dil için yeni bir editör örneğindeki ilk istektir. Sonraki iki sütun 20’şer denemedeki p95 süreleridir. Aynı girdi sütununda önceki düzenleme geri alınır ve önbellek kullanılabilir. Değişen girdide her turda yeni değer kullanılır. Tüm süreler milisaniye cinsindendir.

| Yaklaşık 10 KiB örnek | Önce ilk | Sonra ilk | Sonra aynı girdi | Sonra değişen girdi |
| --- | ---: | ---: | ---: | ---: |
| PHP atamaları | 1.220 | 66,21 | 5,46 | 74,31 |
| JavaScript atamaları | 1.486 | 46,56 | 2,43 | 56,05 |
| JSON sayı dizisi | 22,27 | 21,07 | 2,10 | 18,37 |
| CSS kuralları | 912,75 | 19,33 | 2,49 | 14,59 |
| SQL SELECT sorguları | 3.357 | 37,98 | 2,31 | 38,74 |

**100 ms hedefi karmaşık PHP örneğinde karşılanmadı.** 140 işlev içeren 9.416 baytlık bir PHP belgesinde ilk istek 466,49 ms, ardından iki farklı girdi 415,44 ve 417,08 ms sürdü. İlk istekte QuickJS başlatma 0,56 ms, eklentileri açma 1,46 ms, JavaScript yükleme 47,85 ms, Prettier ayrıştırması ve biçimlendirmesi birlikte 402,33 ms, sözdizimi doğrulama 8,72 ms, belgeye uygulama 0,49 ms sürdü. Kalan süre iş kuyruğu, metin dönüşümleri ve çizimi içerir. Bu örnekte ana maliyet Prettier işlemi. İşçi arka planda çalışır. Sonuç hazır olmadan yazmaya devam edilirse yeni metin korunur.

## Yeniden ölçme

Windows’ta depo kökünden çalıştır. Diğer derlemelerin bitmesini bekle. Aşama dökümü için ortam değişkeni isteğe bağlıdır.

```powershell
$env:NOTEPAD_BENCH_STAGES = "1"
cargo test --profile ci --bin NotepadDot --locked latency_suite -- --ignored --nocapture
```

Kullanım ve dil sınırları [editör kılavuzunda](editor-kilavuzu.md) bulunur.
