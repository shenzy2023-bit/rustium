# Chromium'un hangi parçaları Rust'a çevrilebilir?

> Karar notu (ADR-004) · 13 Aralık 2026

## Soru
"Chromium'da RAM yiyen parçaları seçip Rust ile yeniden yazalım" ne kadar mantıklı?

## Kısa cevap
**CEF ile mümkün değil; Chromium'u kaynaktan derlemek gerekir.** Ve RAM
tüketiminin büyük kısmı tek tek bileşenlerde değil, mimaride (site izolasyonu,
V8 heap'leri, önbellekler, ön yükleme) olduğu için bileşen değiştirmek beklenen
kazancı vermez.

## Aday bileşenler ve gerçek durum

| Bileşen | Rust alternatifi | RAM etkisi | Risk / emek |
|---|---|---|---|
| V8 (JS) | Boa, Nova | Belki %10-20 daha az heap; uyumluluk çöker | Çok yüksek; test262'nın tamamı |
| Skia (2D) | Vello, tiny-skia | GPU belleğinde bir miktar | Yüksek; tüm raster yolları |
| PartitionAlloc | mimalloc/jemalloc | Parçalanma azalabilir | Orta; Chromium'a yama |
| Mojo IPC | — | Küçük | Çok yüksek; tüm süreç iletişimi |
| Ağ yığını | hyper/rustls | Belki %5 | Orta; sertifika/HTTP2/QUIC uyumu |
| ICU/font | rustybuzz | Font önbelleği | Düşük-orta |
| Sekme yaşam döngüsü | **Rastium'de zaten Rust** | **%30-50** | Düşük — doğru yer burası |

## Neden CEF ile olmaz
CEF, Chromium'u **hazır ikili** olarak dağıtır (`libcef.so` ~200 MB). İçindeki
V8/Skia/PartitionAlloc değiştirilemez. Değiştirmek için Chromium'u
`depot_tools` + GN/Ninja ile derlemek gerekir:
- ~100 GB kaynak + derleme çıktısı,
- 16+ GB RAM (bağlama aşamasında tepe), saatler süren derleme,
- her Chromium sürümünde yamayı yeniden uyarlama.

Bu makinede (15 GB RAM, 12 çekirdek) tek seferlik deneme mümkün ama sürdürülebilir
değil.

## Doğru sıra
1. **Politika katmanı (Rust):** sekme askıya alma, bellek bütçesi, adblock — en
   yüksek kazanç, sıfır motor riski. (Rastium'nin yaptığı.)
2. **Çalışma zamanı ayarları:** BFCache, ön yükleme, GPU önbelleği, eklenti yok.
3. **Motor içi değişiklik:** ancak kendi Chromium derleme hattı ve en az 1 tam
   zamanlı bakımcı varsa.

## Karar
v1.0'a kadar Chromium içi Rust değişikliği **yok**. Kazanç politika katmanından
gelecek; ölçümle doğrulanacak.
