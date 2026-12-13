# v0.1 sürüm kontrol listesi

## 1. Derleme
```sh
export CARGO_BUILD_JOBS=2
export RUSTFLAGS="-C link-arg=-fuse-ld=mold"
export PKG_CONFIG_PATH=/tmp/opencode/deps/usr/lib64/pkgconfig:/tmp/opencode/deps/usr/share/pkgconfig
cargo build --release -p rastium-app
```
Beklenen çıktı: `target/release/rastium` ve `target/release/rastium_helper`.

## 2. Duman testi (zorunlu)
```sh
export LD_LIBRARY_PATH=$(find target/release -name libcef.so -printf '%h\n' | head -1)
./target/release/rastium --url=https://example.org
```
Kontrol:
- [ ] Sayfa render ediliyor (siyah ekran değil)
- [ ] Sekme başlığı ve adres güncelleniyor
- [ ] `Ctrl+T` yeni sekme, `Ctrl+W` kapat
- [ ] Menü (⋮) açılıyor, "Geçmiş" paneli geliyor
- [ ] `Ctrl+D` yer imi ekliyor, panelde görünüyor
- [ ] `Ctrl+L` adres çubuğuna odaklanıyor
- [ ] 4+ sekme açıp 5 dk bekleyince boştaki sekmeler askıya alınıyor (PSS düşüyor)
- [ ] Oturum: kapat/aç → sekmeler geri geliyor
- [ ] İndirme: bir dosya bağlantısı → `~/Downloads`

## 3. Paketleme
```sh
packaging/linux/build-appimage.sh            # dist/Rastium-<sürüm>-x86_64.AppImage
```
- [ ] AppImage çalıştırıldı, sayfa açıldı
- [ ] `--appimage-extract` ile `usr/lib/rastium` içinde libcef.so + resources var
- [ ] `LICENSES/` (CEF BSD + MIT) pakette

## 4. Bilinen sınırlar (README'ye yazılmalı)
- DRM/Widevine yok (Netflix, Exxen çalışmaz)
- Eklenti desteği yok
- OSR nedeniyle GPU hızlandırma yok; ağır 3D sayfalar yavaş
- Linux'ta X11/XWayland gerekir (`--ozone-platform=x11` otomatik)
- İlk açılışta EasyList indirilir (ağ gerekir)

## 5. Sürüm notu taslağı
> Rastium 0.1 — Chromium (CEF 158) motoru üzerinde Rust/GTK kabuk.
> Sekmeler, oturum geri yükleme, reklam engelleme, sekme askıya alma.
> Linux AppImage. Deneysel; hassas işler için kullanmayın.
