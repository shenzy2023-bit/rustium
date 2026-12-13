# Rastium

![Rastium — Vikipedi](docs/screenshots/wikipedia.png)

Rust ile yazılmış, Chromium motorunu kullanan hafif bir masaüstü tarayıcı.
Amaç: **Chrome'un açabildiği her siteyi açmak, ama Chrome kadar RAM yememek.**

> Durum: **Faz 1 (ilk pencere)**. CEF/Chromium gömüldü, gerçek site açılıyor.
> Sekmeler, askıya alma ve adblock sırada.

## Neden

Fedora 44'te ölçüldü (PSS, aynı sayfa, aynı makine, 13 Aralık 2026):

| Tarayıcı | Sayfa | Süreç | RAM |
|---|---|---|---|
| Chrome 159 | `example.org` | 20 | **478,6 MB** |
| **Rastium (CEF 158)** | `example.org` | 12 | **404,3 MB** |
| Chrome 159 | 4 sekme (2×Wikipedia, example, Rust) | 23 | **614,6 MB** |
| **Rastium, 4 sekme canlı** | aynı sayfalar | 13 | 801,6 MB |
| **Rastium, askıya alma sonrası** | aynı sekmeler | **7** | **485,3 MB** |

Askıya alma (boşta kalan sekmenin tarayıcısını kapatma) 4 sekmede
**%39 RAM ve %70 süreç** kazancı sağlıyor; Chrome'un altına iniyor.
| Chrome 159 (headless) | boş | 14 | 427 MB |
| Chrome 159 (headless) | Wikipedia | 14 | 498 MB |

İlk pencere %15 daha az RAM ve %40 daha az süreç. Asıl kazanç sekme askıya
alma + adblock ile gelecek; bu tablo her fazda güncellenecek.

Rust'un kazandırdığı şey bellek **güvenliği**; RAM tasarrufu mimariden gelir.
Rastium'nin RAM stratejisi üç ayaklı:

1. **Sekme askıya alma** — pasif sekmelerin webview'ını yok et, geri gelince kur.
2. **Reklam/tracker engelleme** — sayfa başına %20-40 bellek ve CPU tasarrufu.
3. **Şişkinlik yok** — Google servisleri, senkronizasyon, mağaza, ön yükleme yok.

## Mimari (kısa)

```
rastium-core   → motor bağımsız çekirdek: Engine trait, sekmeler, bellek, ayarlar
rastium-cli    → rastium-mem: bir süreç ağacının gerçek RAM'ini (PSS) ölçer
rastium-app    → (Faz 1) pencere + webview + sekme çubuğu
```

Motor değiştirilebilir: `CefEngine` (Chromium) ana hedef, `WryEngine` hızlı
geliştirme için. Ayrıntı: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
Yol haritası: [docs/PLAN.md](docs/PLAN.md).

## Özellikler (v0.1)

- Chrome'a benzeyen sekme şeridi, adres çubuğu, geri/ileri/yenile
- **Sekme askıya alma**: boşta kalan sekmelerin motoru kapatılır (varsayılan:
  5 dk boşta, en fazla 4 canlı sekme) — RAM kazancının kaynağı
- **Reklam/tracker engelleme**: EasyList otomatik indirilir, kozmetik filtreler
  sayfaya enjekte edilir
- **Oturum geri yükleme**: kapanıp açılınca sekmeler geri gelir
- Geçmiş kaydı (SQLite), yer imi API'si, indirme yöneticisi (`~/Downloads`)
- Yeni sekme sayfası: arama kutusu + kısayollar
- Menü (⋮): yeni sekme, yer imine ekle, geçmiş, yer imleri, hakkında
- Sağdan açılan geçmiş/yer imleri paneli, arama, orta tıkla yeni sekmede aç
- AppImage + Flatpak paketleme ve GitHub release hattı (`packaging/`)
- `target=_blank` bağlantılar yeni sekmede açılır
- Arka plan sekmeleri 2 fps çizer (CPU/bellek dalgalanması azalır)

### Kısayollar

| Tuş | İşlev |
|---|---|
| `Ctrl+T` | Yeni sekme |
| `Ctrl+W` | Sekmeyi kapat |
| `Ctrl+Shift+T` | Son kapatılan sekmeyi aç |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Sekme değiştir |
| `Ctrl+L` | Adres çubuğuna git |
| `Ctrl+R` / `F5` | Yenile |
| `Alt+Sol` / `Alt+Sağ` | Geri / ileri |
| `Ctrl+D` | Yer imlerine ekle |

## Kurulum (AppImage)

```sh
chmod +x Rastium-0.0.1-x86_64.AppImage
./Rastium-0.0.1-x86_64.AppImage
```
FUSE yoksa: `--appimage-extract-and-run`.

## Hızlı başlangıç

```sh
cargo test
cargo run -p rastium-cli --bin rastium-mem -- --self
cargo run -p rastium-cli --bin rastium-mem -- <pid>
```

Chromium motoru (CEF) ve webview için ek sistem paketleri gerekir; Faz 1'de
kurulacak. Ayrıntı `docs/PLAN.md` içinde.

## Lisans

MIT.
