# Perde

Rust ile yazılmış, Chromium motorunu kullanan hafif bir masaüstü tarayıcı.
Amaç: **Chrome'un açabildiği her siteyi açmak, ama Chrome kadar RAM yememek.**

> Durum: **Faz 1 (ilk pencere)**. CEF/Chromium gömüldü, gerçek site açılıyor.
> Sekmeler, askıya alma ve adblock sırada.

## Neden

Fedora 44'te ölçüldü (PSS, aynı sayfa, aynı makine, 13 Aralık 2026):

| Tarayıcı | Sayfa | Süreç | RAM |
|---|---|---|---|
| Chrome 159 | `example.org` | 20 | **478,6 MB** |
| **Perde (CEF 158)** | `example.org` | 12 | **404,3 MB** |
| Chrome 159 (headless) | boş | 14 | 427 MB |
| Chrome 159 (headless) | Wikipedia | 14 | 498 MB |

İlk pencere %15 daha az RAM ve %40 daha az süreç. Asıl kazanç sekme askıya
alma + adblock ile gelecek; bu tablo her fazda güncellenecek.

Rust'un kazandırdığı şey bellek **güvenliği**; RAM tasarrufu mimariden gelir.
Perde'nin RAM stratejisi üç ayaklı:

1. **Sekme askıya alma** — pasif sekmelerin webview'ını yok et, geri gelince kur.
2. **Reklam/tracker engelleme** — sayfa başına %20-40 bellek ve CPU tasarrufu.
3. **Şişkinlik yok** — Google servisleri, senkronizasyon, mağaza, ön yükleme yok.

## Mimari (kısa)

```
perde-core   → motor bağımsız çekirdek: Engine trait, sekmeler, bellek, ayarlar
perde-cli    → perde-mem: bir süreç ağacının gerçek RAM'ini (PSS) ölçer
perde-app    → (Faz 1) pencere + webview + sekme çubuğu
```

Motor değiştirilebilir: `CefEngine` (Chromium) ana hedef, `WryEngine` hızlı
geliştirme için. Ayrıntı: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
Yol haritası: [docs/PLAN.md](docs/PLAN.md).

## Hızlı başlangıç

```sh
cargo test
cargo run -p perde-cli --bin perde-mem -- --self
cargo run -p perde-cli --bin perde-mem -- <pid>
```

Chromium motoru (CEF) ve webview için ek sistem paketleri gerekir; Faz 1'de
kurulacak. Ayrıntı `docs/PLAN.md` içinde.

## Lisans

MIT.
