# Rastium — Yol Haritası

> Sürüm: 0.0.1 (Faz 0) · Tarih: 12 Aralık 2026

## 1. Hedef

Chromium motorunu kullanan, Rust ile yazılmış, **eski/zayıf cihazlarda Chrome'dan
belirgin biçimde az RAM yiyen** bir masaüstü tarayıcı. Her siteyi açabilmek
(motor Chromium olduğu için) korunur; kaybedilen şey Chrome'un şişkinliğidir.

**Başarı ölçütü (v1.0):** aynı 10 sitede, aynı anda, Chrome'un toplam PSS'inin
**%60'ından az**; 8 saatlik gezinmede çökme yok; Windows + Linux kurulum
dosyaları; MIT.

## 2. İlkeler

1. **Motor yazmıyoruz.** Motor CEF (Chromium). Biz kabuk, politika ve bellek
   yönetimiyiz. Bu, "her site açılsın" şartını tek hamlede karşılar.
2. **Rust kabuk, ölçülebilir kazanç.** Her özellik bir RAM/CPU metriğiyle
   gerekçelendirilir; ölçülmeyen özellik eklenmez.
3. **Güvenlik güncellemesi bizim işimiz değil, ama sorumluluğumuz.** CEF
   sürümünü takip eden otomatik güncelleme hattı olmadan sürüm çıkmaz.
4. **Dürüst kapsam.** v1.0'da eklenti mağazası, senkronizasyon, DRM yok.

## 3. Karar kayıtları

### ADR-001 — Motor: CEF (Chromium), sistem webview değil
- **Neden:** Linux'ta WebKitGTK, Windows'ta WebView2 kullanmak platforma göre
  farklı site uyumluluğu demek. "Herkes her siteyi açsın" isteği tek motor ister.
- **Bedel:** 300-600 MB paket, Chromium güvenlik yamalarını biz taşırız,
  sandbox kurulumu (Linux'ta `chrome-sandbox` setuid veya user namespace).
- **Alternatif:** wry (WebKitGTK/WebView2). Geliştirme hızı yüksek, uyumluluk
  platforma bağlı. Yine de `WryEngine` ikinci motor olarak tutulur: hızlı
  geliştirme ve yedek.

### ADR-002 — RAM kazancı motordan değil, politikadan
Ölçüm: Chrome boşta 427 MB, tek sayfada 498 MB (bu makine). Aynı siteyi aynı
motorda açmak zorunlu; kazanç şu üçünden gelir:
1. **Sekme askıya alma:** pasif sekmenin webview'ı yok edilir; geri gelince
   yeniden kurulur (Chrome'un Memory Saver'ından agresif).
2. **İstek engelleme:** reklam/tracker engelleme, sayfa başına %20-40.
3. **Şişkinlik yok:** Google servisleri, senkronizasyon, mağaza, arka plan
   güncelleyici, ön yükleme, telemetri yok.

### ADR-003 — Motor değiştirilebilir
`Engine` trait'i (bkz. `crates/rastium-core/src/engine.rs`) tek yüzey. Sekme ve
bellek mantığı motordan habersiz; CEF bugün, başka motor yarın.

## 4. Fazlar

| Faz | İş | Süre | Token | Çıktı |
|---|---|---|---|---|
| **M0** ✅ | Workspace, çekirdek (Engine trait, sekmeler, PSS, ayarlar), testler, plan | 1 gün | ~$0,5 | `cargo test` yeşil, 12 test |
| **M0b** ✅ | `rastium-store`: SQLite geçmiş/yer imi/oturum katmanı (subagent) | 1 gün | ~$0,5 | 28 test |
| **M1** ✅ | CEF 158 gömme: pencere, gerçek site, cache/log yolu | 1 gün | ~$1 | example.org açıldı, 404 MB / 12 süreç |
| **M2** ✅ | Chrome görünümlü GTK kabuğu + OSR render + sekmeler | 1 gün | ~$2 | Sekmeler, adres çubuğu, sayfa render |
| **M3** ✅ | Klavye, adblock, oturum, askıya alma | 1 gün | ~$1,5 | 618 MB → 534 MB |
| **M4** ✅ | Ölçüm + kare optimizasyonu + EasyList betiği | 1 gün | ~$1 | 801 MB → 485 MB (4 sekme) |
| **M5** ✅ | EasyList otomatik indirme, indirme yöneticisi | 1 gün | ~$1 | 1 MB dosya indirildi |
| **M6** ✅ | Kare hızı kısıtı, testler, karşılaştırma betiği | 1 gün | ~$0,5 | 683 MB → 492 MB |
| **M7** ✅ | Yeni sekme sayfası, kozmetik filtreler | 1 gün | ~$0,5 | Görsel doğrulandı |
| **M8** ✅ | Menü + geçmiş/yer imleri paneli (subagent) | 1 gün | ~$1 | Build/clippy temiz |
| **M9** ✅ | AppImage/Flatpak/release CI (subagent) | 1 gün | ~$1 | Uçtan uca duman testi |
| **M2** | Sekme yöneticisi UI: sekmeler, kapat/aç, oturum geri yükleme | 3 gün | $2-3 | 10 sekme, oturum kalıcı |
| **M3** | Askıya alma motoru: boşta/bütçe/eşzamanlılık + RAM ölçer paneli | 3 gün | $2 | Chrome'a karşı ölçüm raporu |
| **M4** | Adblock (`adblock-rust` + EasyList), izin listesi, site ayarları | 2-3 gün | $1,5-2 | Sayfa başına %20-40 kazanç |
| **M5** | Geçmiş, yer imleri, indirmeler, arama, kısayollar, TR/EN | 3 gün | $2 | Günlük kullanılabilir |
| **M6** | Paketleme (AppImage/Flatpak/MSI), CI matrisi, otomatik CEF güncelleme, README | 3 gün | $2 | v0.1 release |
| | **Toplam** | **~3 hafta** | **$10-14** | |

Bütçe $20; kalan ~$6 hata ayıklama payı.

## 5. Ölçülebilir hedefler

| Metrik | Chrome (ölçüm) | Rastium hedefi |
|---|---|---|
| Boş pencere (tek süreç ağacı) | 427 MB | **≤ 320 MB** |
| Tek sayfa (Wikipedia) | 498 MB | **≤ 400 MB** |
| 10 sekme, 1 saat | ~1,8-2,5 GB | **≤ %60'ı** |
| 8 saat çökme | — | **0** |
| Soğuk açılış | ~1,5 s | ≤ 2 s |

Ölçüm yöntemi: `rastium-mem <pid>` (PSS, süreç ağacı toplamı) — Chrome ve Rastium
için aynı araç. Ölçüm betiği M3'te `scripts/bench-ram.sh` olarak eklenecek.

## 6. Teknik riskler

| Risk | Olasılık | Etki | Azaltma |
|---|---|---|---|
| CEF/Rust interop kararsızlığı | Orta | Yüksek | `cef` 158.x sabit; önce tek webview PoC, sonra sekmeler |
| Linux sandbox kurulumu | Yüksek | Orta | User namespace + `--no-sandbox` uyarılı mod; dağıtımda setuid helper |
| Sekme askıya alma durum kaybı (form, video) | Orta | Orta | Yalnızca boşta + form dolu değilse; kullanıcı beyaz listesi |
| Güvenlik yaması gecikmesi | Orta | Yüksek | CEF sürüm kontrolü CI'da; gecikirse "güncelle" uyarısı |
| Paket boyutu | Yüksek | Düşük | Kabul: motor Chromium, boyut bedeli |
| DRM/codec yok | Yüksek | Orta | README'de açık; Widevine lisansı ayrı iş |

## 7. Yasal

- CEF/Chromium: BSD-3 ve üçüncü taraf lisansları; dağıtımda `LICENSES` ve
  bildirimler zorunlu.
- H.264/AAC ve Widevine: Rastium ile gelmez. Netflix/Exxen gibi servisler
  çalışmaz; bunun için ticari lisans gerekir.
- Marka: "Chromium" ve "Chrome" adları kullanılmaz; Rastium bağımsız projedir.

## 8. Gereksinimler (Faz 1)

```sh
# Linux (Fedora)
sudo dnf install gtk3-devel libnss3-devel libasound2-devel libX11-devel \
  libxcb-devel libgbm-devel mesa-libGL-devel pkgconf-pkg-config
# CEF ikili paketi (platform başına ~250 MB) scripts/fetch-cef.sh ile
```

Windows: MSVC Build Tools + Windows SDK + CEF binary.
macOS: Xcode CLI + CEF binary.

## 9. Yapmayacaklarımız

- Kendi HTML/CSS/JS motorumuzu yazmak (Ladybird 4 yıl / alpha; Servo 14 yıl).
- Chromium'u Rust'a çevirmek (40M satır, `$3.400` token tabanı, gerçek $50k+).
- Eklenti mağazası, senkronizasyon, Google hesabı entegrasyonu.
- "Chrome'un aynısı" iddiası.
