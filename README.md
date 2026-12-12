# Perde

Rust ile yazılmış, Chromium motorunu kullanan hafif bir masaüstü tarayıcı.
Amaç: **Chrome'un açabildiği her siteyi açmak, ama Chrome kadar RAM yememek.**

> Durum: **Faz 0 (iskelet)**. Henüz tarayıcı penceresi yok; çekirdek mantık,
> sekme yaşam döngüsü, bellek ölçümü ve yol haritası hazır.

## Neden

Fedora 44'te ölçüldü (Chrome 159, headless, PSS):

| Durum | Süreç | RAM |
|---|---|---|
| Boş sekme | 14 | 427 MB |
| Tek Wikipedia sayfası | 14 | 498 MB |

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
