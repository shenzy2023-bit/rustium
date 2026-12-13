# Rustium — Linux paketleme

Rustium şu an Linux'ta iki biçimde dağıtılır:

| Biçim | Dosya | Ne zaman |
|---|---|---|
| **AppImage** | `dist/Rustium-<sürüm>-x86_64.AppImage` | Tek dosya, kurulumsuz çalıştırma, GitHub release |
| **Flatpak** | `packaging/flatpak/org.rastium.Browser.yml` | GNOME 48 çalışma zamanı, Flathub'a uygun iskelet |
| Release hattı | `.github/workflows/release.yml` | Tag push veya elle tetikleme |

Bu belge sırayla: ön koşullar → derleme → AppImage → Flatpak → release hattı →
lisanslar → sorun giderme.

---

## 1. Ön koşullar

Derleme için CEF (Chromium 158) ikili dağıtımı, GTK3 başlıkları ve C++
araç zinciri gerekir.

**Ubuntu / Debian (24.04):**

```sh
sudo apt-get install -y --no-install-recommends \
  build-essential cmake ninja-build pkg-config file curl ca-certificates \
  libgtk-3-dev libnss3-dev libasound2-dev libx11-dev libxcb1-dev \
  libxkbcommon-dev libgbm-dev libgl1-mesa-dev libdrm-dev \
  libdbus-1-dev libexpat1-dev
```

**Fedora:**

```sh
sudo dnf install gcc-c++ cmake ninja-build pkgconf-pkg-config which \
  gtk3-devel nss-devel alsa-lib-devel libX11-devel libxcb-devel \
  libxkbcommon-devel mesa-libgbm-devel mesa-libGL-devel libdrm-devel
```

Ek gereksinimler:

- **Disk:** CEF açılmış hâlde ~1,6 GB; `target/` + AppDir + çıktı için en az
  **10 GB** boş yer önerilir.
- **RAM:** `Cargo.toml` içinde `codegen-units = 1` ve `lto = "thin"` var. Global
  kural gereği `~/.cargo/config.toml` içindeki `jobs = 4` sınırı korunmalı;
  belleği dar makinelerde `CARGO_BUILD_JOBS=2` kullanın (aksi hâlde OOM).
- **appimagetool:** elle kurmak gerekmez; betik indirir (bkz. §3).

---

## 2. CEF: neden bu kadar büyük, nereden geliyor

Rustium motoru kendisi yazmıyor: **CEF** (Chromium Embedded Framework)
kullanıyor. Bu, paketin boyutunu belirleyen tek etken.

**Sürüm zinciri:** `rastium-app` → `cef 158.1.1` → `cef-dll-sys 158.1.1+158.0.7`
→ CEF **158.0.7** / Chromium **158.0.8127.108** (`linux64`, *minimal* dağıtım).

**İndirmeyi kim yapıyor:** `cef-dll-sys`'in derleme betiği, `download-cef`
crate'i ile `https://cef-builds.spotifycdn.com` üzerinden arşivi indirir:

```
cef_binary_158.0.7+g8900448+chromium-158.0.8127.108_linux64_minimal.tar.bz2
```

**Nereye açıyor** (iki olasılık):

1. `CEF_PATH` **verilmezse**: derleme dizininin içine, yani
   `target/<profil>/build/cef-dll-sys/<hash>/out/cef_linux_x86_64`. Her yeni
   derleme hash'i CEF'i **yeniden indirir**.
2. `CEF_PATH` **verilirse**: `$CEF_PATH/<cef-sürümü>/cef_linux_x86_64`. Aynı
   sürüm tekrar derlenirse indirme atlanır.

Bu yüzden hem yerelde hem CI'da kalıcı bir dizin veriyoruz:

```sh
export CEF_PATH="${XDG_CACHE_HOME:-$HOME/.cache}/rastium-cef"
```

Dizin yapısı (bu depoda ölçülen, minimal dağıtım, 13 Aralık 2026):

| Dosya / dizin | Boyut | Not |
|---|---|---|
| `libcef.so` | **1,4 GB** | Chromium'un tamamı tek paylaşımlı kütüphanede |
| `locales/` (220 `.pak`) | 51 MB | Arayüz dizeleri; `RASTIUM_LOCALES` ile budanabilir |
| `resources.pak` | 26 MB | Chromium kaynakları |
| `icudtl.dat` | 11 MB | ICU verisi (tarih/sayı/metin) |
| `libvk_swiftshader.so` | 15 MB | GPU'suz ortamlarda yazılımsal Vulkan |
| `chrome_100/200_percent.pak` | 1,5 MB | Ölçeklenmiş görseller |
| `v8_context_snapshot.bin` | 0,7 MB | V8 başlangıç anlık görüntüsü |
| `libvulkan.so.1`, `chrome-sandbox` | ~1,6 MB | Vulkan yükleyici, (kullanılmayan) sandbox |
| **Toplam** | **~1,6 GB** | `du -sh` |

**İndirilen arşiv ~300–600 MB** (sıkıştırılmış), **açılmış hâli ~1,6 GB**. Bu
depoda `libcef.so` strip edilmemiş hâlde 1,4 GB; `strip --strip-unneeded`
(veya `build-appimage.sh --strip-cef`) tipik olarak %60–80 küçültme yapar, yani
AppImage içeriği ~300–500 MB aralığına iner. `--comp zstd` de gzip'e göre
%20–30 kazanç sağlar.

**Neden kaçınılmaz:** Chromium'un tamamı (Blink, V8, GPU/Compositor, ICU,
SwiftShader, Vulkan yükleyici, 220 dil) paket içinde. Kırpma seçenekleri
sınırlı:

- `locales/` budanabilir: `RASTIUM_LOCALES="tr,en-US" ./build-appimage.sh` → ~50 MB kazanç.
- SwiftShader/Vulkan dosyaları GPU'lu sistemlerde gerekmez ama GPU'suz VM'lerde
  gerekir; bu yüzden varsayılan olarak paketleniyor.
- `libcef.so` küçültmenin tek yolu strip; kaynak koddan Chromium derlemek bu
  projenin kapsamı dışında.

> Codec notu: CEF'in resmî dağıtımı **H.264/AAC/Widevine içermez**. H.264
> videolar ve Netflix/Exxen gibi DRM'li servisler çalışmaz; ticari lisans
> gerekir (bkz. `docs/PLAN.md` §7).

---

## 3. AppImage

### 3.1 Derleme

```sh
export CEF_PATH="${XDG_CACHE_HOME:-$HOME/.cache}/rastium-cef"
cargo build --release --locked -p rastium-app
```

İlk derleme CEF'i indirir (dakikalar sürer); sonrakiler önbellekten okur.

### 3.2 Paketleme

```sh
packaging/linux/build-appimage.sh
# çıktı: dist/Rustium-<sürüm>-x86_64.AppImage
```

Betik **derleme yapmaz**; `target/release/rastium` ve `target/release/rastium_helper`
yoksa ne yapılacağını söyleyip çıkar.

| Seçenek | Ne yapar |
|---|---|
| `--download-only` | Yalnızca `appimagetool`'u indirir ve çıkarır, sonra çıkar (CI'da önbellek ısıtma) |
| `--strip-cef` | `libcef.so` + yardımcı `.so`'ları `strip --strip-unneeded` ile küçültür |
| `--appdir <dizin>` | AppDir hedefi (varsayılan `target/rastium-appimage/Rustium.AppDir`) |
| `--output <dosya>` | AppImage çıktı yolu |
| `--help` | Seçenekleri yazar |

Ortam değişkenleri: `CARGO_TARGET_DIR`, `RASTIUM_DIST_DIR`, `RASTIUM_VERSION`,
`RASTIUM_LOCALES`, `APPIMAGETOOL_URL`.

### 3.3 AppDir düzeni

```
Rustium.AppDir/
├── AppRun                     # giriş noktası (LD_LIBRARY_PATH burada)
├── rastium.desktop
├── rastium.svg
├── rastium.png                  # rsvg-convert/ImageMagick varsa üretilir
├── .DirIcon -> rastium.png      # dönüştürücü yoksa rastium.svg'ye bağlanır
└── usr/
    ├── bin/
    │   ├── rastium -> ../lib/rastium/rastium
    │   └── rastium_helper -> ../lib/rastium/rastium_helper
    ├── lib/rastium/
    │   ├── rastium  rastium_helper
    │   ├── libcef.so  resources.pak  chrome_*_percent.pak
    │   ├── icudtl.dat  v8_context_snapshot.bin
    │   ├── libvk_swiftshader.so  libvulkan.so.1  vk_swiftshader_icd.json
    │   ├── chrome-sandbox
    │   └── locales/*.pak
    └── share/
        ├── applications/rastium.desktop
        ├── icons/hicolor/scalable/apps/rastium.svg
        ├── icons/hicolor/256x256/apps/rastium.png
        └── licenses/rastium/{LICENSE,CREDITS.html,...}
```

**İkililer neden `usr/lib/rastium` içinde?** CEF, `resources.pak`, `icudtl.dat` ve
`locales/` dosyalarını çalıştırılabilir dosyanın yanında arar. `usr/bin` altında
ikili tutup kaynakları başka dizine koymak CEF'in "resource bundle yüklenemedi"
hatasına yol açar. Bu yüzden gerçek ikililer CEF dosyalarıyla birlikte durur;
`usr/bin` yalnızca FHS uyumu için sembolik bağ taşır.

`AppRun` şunu yapar:

1. `$APPDIR`'i (yoksa kendi kökünü) bulur,
2. `LD_LIBRARY_PATH="$APPDIR/usr/lib/rastium"` atar (mevcut değeri koruyarak),
3. `exec "$APPDIR/usr/lib/rastium/rastium" "$@"`.

`--ozone-platform=x11 --no-zygote --use-alloy-style` switch'lerini **uygulama
kendisi ekler** (`crates/rastium-app/src/main.rs`, kendini yeniden başlatma);
`AppRun` veya `.desktop` içinde tekrarlanmaz.

### 3.4 appimagetool

Betik sırayla şu adresleri dener, bulduğunu
`${XDG_CACHE_HOME:-$HOME/.cache}/rastium-tools` içine indirir:

1. `$APPIMAGETOOL_URL` (verilmişse),
2. `github.com/AppImage/appimagetool` (continuous),
3. `github.com/AppImage/AppImageKit` (continuous).

İndirdikten sonra `--appimage-extract` ile açar ve **çıkarılmış `AppRun`'ı**
kullanır. Böylece `/dev/fuse` bulunmayan CI/konteyner ortamlarında da çalışır.
`--download-only` indirir **ama AppImage üretmez**.

`.DirIcon`: appimagetool SVG'yi "hard to parse" diye **hata** olarak işaretliyor
(sonraki sürümlerde paketlemeyi reddedecek). Bu yüzden script `rsvg-convert`,
ImageMagick (`magick`/`convert`) varsa 256x256 `rastium.png` üretir ve
`.DirIcon` olarak onu kullanır. Hiçbiri yoksa SVG'ye düşer ve uyarı bırakır;
CI imajında `librsvg2-bin` kuruludur.

AppImage `--no-appstream` ile üretilir: henüz AppStream metainfo dosyası yok
(bkz. §7). Flathub'a çıkmadan önce `org.rastium.Browser.metainfo.xml` eklenmeli.

appimagetool ilk çalıştırmasında `type2-runtime`'ı (~1 MB) GitHub'dan indirir;
çevrimdışı derlemede bu indirme başarısız olur, bir kez çevrimiçi çalıştırıp
`${XDG_CACHE_HOME:-$HOME/.cache}/rastium-tools` önbelleğini taşıyın.

### 3.5 Doğrulama

```sh
./dist/Rustium-0.0.1-x86_64.AppImage            # açılmalı
sha256sum dist/Rustium-0.0.1-x86_64.AppImage    # betik zaten yazar
```

RAM ölçümü için hazır betik:

```sh
scripts/bench-ram.sh --label rastium --marker rastium --wait 20 -- \
  ./dist/Rustium-0.0.1-x86_64.AppImage
```

---

## 4. Flatpak

Manifest: `packaging/flatpak/org.rastium.Browser.yml` — `org.gnome.Platform//48`
tabanlı, `--share=network`, `--socket=wayland`, `--socket=x11`, `--device=dri`
(ayrıca `--socket=pulseaudio`, `--share=ipc`, `--filesystem=xdg-download`).

Kurulum ve derleme:

```sh
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user flathub org.gnome.Platform//48 org.gnome.Sdk//48
cd packaging/flatpak
flatpak-builder --user --install --force-clean build-dir org.rastium.Browser.yml
flatpak run org.rastium.Browser
```

Paket üretmek (tek dosya `.flatpak`):

```sh
flatpak-builder --force-clean --repo=repo build-dir packaging/flatpak/org.rastium.Browser.yml
flatpak build-bundle repo Rustium.flatpak org.rastium.Browser
```

Notlar:

- CEF manifest içinde **derleme sırasında indirilir** (`CEF_PATH=/run/build/rastium/.cef`),
  bu yüzden modüle `--share=network` verilir. Arşiv ~300–600 MB.
- `FLATPAK=1` ortam değişkenini **vermeyin**: `cef-dll-sys` o durumda `/usr/lib`
  içinde hazır bir CEF arar (dağıtım paketi senaryosu). Bizim modelimizde CEF
  uygulamayla birlikte gelir.
- Tekrarlanabilir/ağsız derleme için cargo bağımlılıklarını dondurun ve
  manifestteki `cargo-sources.json` kaynağını açıp `cargo build`'e `--offline`
  ekleyin:

  ```sh
  flatpak-cargo-generator.py Cargo.lock -o packaging/flatpak/cargo-sources.json
  ```

- Flatpak kimliği `org.rastium.Browser`; masaüstü dosyası ve simge bu adla
  kurulur (`Icon=org.rastium.Browser`).
- Dosya sistemi erişimi varsayılan olarak yalnızca portal üzerinden; indirilen
  dosyalar `xdg-download` ile dışarı alınabilir.

---

## 5. GitHub release hattı

`.github/workflows/release.yml`

**Tetikleyiciler**

- `push` — `v*` etiketi (ör. `git tag v0.1.0 && git push origin v0.1.0`),
- `workflow_dispatch` — elle; `version` girdisi opsiyonel (boşsa sırayla
  `git describe --tags` → `Cargo.toml` sürümü).

**Adımlar**

1. `actions/checkout` (`fetch-depth: 0`, tag'ler için),
2. CEF sürümünü `Cargo.lock`'tan okur (`cef-dll-sys` = `158.1.1+158.0.7`),
3. Rust toolchain + `Swatinem/rust-cache`,
4. **CEF önbelleği**: `actions/cache` → `.cef-cache`, anahtar
   `cef-<os>-<arch>-<cef-sürüm>-v1`. CEF sürümü değişince anahtar da değişir,
   yani otomatik olarak yeniden indirilir,
5. `appimagetool` önbelleği (`~/.cache/rastium-tools`),
6. Sistem bağımlılıkları (GTK3, NSS, ALSA, X11, GBM, GL, dbus, cmake, ninja),
7. `cargo build --release --locked -p rastium-app`,
8. `packaging/linux/build-appimage.sh --download-only` (araç hazırlığı),
9. `packaging/linux/build-appimage.sh --strip-cef` (AppImage üretimi),
10. `dist/SHA256SUMS`,
11. `actions/upload-artifact` → `rastium-appimage-x86_64` (14 gün),
12. tag push'ta `softprops/action-gh-release` ile release'e ekleme + otomatik
    sürüm notları.

> **Switch notu:** `--ozone-platform=x11 --no-zygote --use-alloy-style`
> switch'lerini **uygulama kendisi ekler** (`crates/rastium-app/src/main.rs`
> içinde kendini bu argümanlarla yeniden başlatır). Workflow'da, `AppRun`'da
> veya `.desktop`'ta bu switch'leri eklemek gereksizdir; eklenirse iki kez
> geçer ve CEF komut satırı kirlenir.

Önbellek sıcakken hat ~15–25 dakika, soğukken (CEF indirmesi + ilk CEF/C++
derlemesi) 45–90 dakika sürer. `timeout-minutes: 120` bu yüzden geniş.

---

## 6. Lisanslar (yayın öncesi zorunlu)

Rustium MIT lisanslı ama **paket, Chromium/CEF taşıdığı için BSD-3 metinlerini ve
üçüncü taraf bildirimlerini de içermek zorundadır.** AppImage scripti bunları
şuraya koyar: `usr/share/licenses/rastium/`.

| Dosya | Kaynak | Zorunlu? |
|---|---|---|
| `LICENSE` | depo kökü (MIT) | Evet — script otomatik kopyalar |
| `LICENSES/CEF-BSD-3-Clause.txt` | CEF'in BSD-3 metni + `Copyright (c) 2008-2014 Marshall A. Greenblatt` | Evet |
| `LICENSES/Chromium-BSD-3-Clause.txt` | Chromium `LICENSE` (BSD-3 + üçüncü taraf) | Evet |
| `CREDITS.html` | CEF dağıtımındaki dosya (~5,3 MB), Chromium'un tüm üçüncü taraf bildirimleri | Evet — script `cef_linux_x86_64/CREDITS.html`'den kopyalar |
| `LICENSES/MIT.txt` | proje MIT metni (arşiv bütünlüğü için) | Önerilir |

Yani depoda şu dizin bulunmalı (v0.0.4 itibarıyla **mevcut**):

```
LICENSES/
├── CEF-BSD-3-Clause.txt
├── Chromium-BSD-3-Clause.txt
└── MIT.txt
```

`LICENSES/` yoksa script uyarır ve paket **eksik lisansla** üretilir — release
öncesi bunu kontrol edin (`unzip`/`AppImage --appimage-extract` ile bakın).

Ek yasal notlar:

- **Codec/DRM:** H.264/AAC ve Widevine paketle gelmez; DRM'li servisler
  çalışmaz. Ticari lisans olmadan eklenmemeli.
- **Marka:** "Chromium" ve "Chrome" adları ürün adı olarak kullanılmaz; Rustium
  bağımsız bir projedir.
- **chrome-sandbox:** Uygulama `no_sandbox: 1` ile çalışıyor
  (`crates/rastium-app/src/app/mod.rs`). AppImage squashfs'i salt-okunur olduğu için
  setuid bit zaten işlevsizdir; dosya yalnızca CEF dağıtımının bütünlüğü için
  kopyalanır. Flatpak'ta CEF sandbox'ı yerine Flatpak'ın kendi sandbox'ı
  kullanılır.
- **MIT + BSD uyumu:** BSD-3, telif bildiriminin korunmasını şart koşar; bu
  yüzden `CREDITS.html` ve BSD metinleri paketten **çıkarılmamalı**.

---

## 7. Bilinen eksikler / yapılacaklar

- **AppStream metainfo yok:** `packaging/linux/org.rastium.Browser.metainfo.xml`
  eklenince `build-appimage.sh` içindeki `--no-appstream` kaldırılmalı; Flathub
  bunu zorunlu tutar.
- **aarch64:** Betik mimariyi algılar (`uname -m`) ve `aarch64` için de
  appimagetool indirir; CEF'in aarch64 dağıtımı ve CI runner'ı henüz matriste
  değil.
- **İmzalama:** AppImage için GPG imzası / zsync güncelleme bilgisi (`-u`)
  eklenmedi.
- **DEB/RPM:** `cargo-deb`/`fpm` ile üretim planlanmadı; AppImage + Flatpak
  birinci hedef.
- **`cargo-sources.json`:** Flatpak için üretilip commit'lenmedi; §4'teki komutla
  üretilmeli.
- **İmza anahtarı:** Release hattı henüz GPG imzası üretmiyor; `SHA256SUMS`
  yeterli görülüyor.

---

## 8. Sorun giderme

| Belirti | Neden / çözüm |
|---|---|
| `CEF dağıtımı bulunamadı: ...build/cef-dll-sys` | Release derlemesi yapılmamış ya da `CEF_PATH` her derlemede değişiyor. `CEF_PATH` sabit bir dizine verilip `cargo build --release -p rastium-app` tekrarlanmalı. |
| `derleme çıktısı yok: target/release/rastium` | Önce `cargo build --release -p rastium-app` (bkz. §3.1). |
| `appimagetool indirilemedi` | Ağ/proxy ya da GitHub rate limit. `APPIMAGETOOL_URL=...` ile ayna verin veya dosyayı `${XDG_CACHE_HOME:-$HOME/.cache}/rastium-tools` içine elle koyun. |
| AppImage açılmıyor, "fuse" hatası | Sistemde `fuse2`/`libfuse.so.2` yok (Ubuntu 22.04+). Betik aracı zaten çıkarıp çalıştırır; uygulamayı da `APPIMAGE_EXTRACT_AND_RUN=1 ./dist/Rustium-*.AppImage` ile deneyin. |
| Uygulama açılıyor ama sayfa siyah | X11/XWayland yok ya da GPU süreci çöktü. `RASTIUM_*` günlükleri `${XDG_CACHE_HOME:-$HOME/.cache}/rastium/cef.log` altında; ayrıca `--no-sandbox` zaten açık, `--disable-gpu` ile deneyin. |
| `GTK başlatılamadı` | `libgtk-3-0` kurulu değil veya `DISPLAY`/`WAYLAND_DISPLAY` boş. |
| Flatpak derlemesi CEF indirirken takılıyor | Modüle `--share=network` verilmemiş ya da CEF CDN erişilemiyor (§4). |
| Flatpak derlemesi `/usr/lib` içinde CEF arıyor | `FLATPAK=1` sızmış; kaldırın (§4). |
| Disk doldu | Açılmış CEF ~1,6 GB, AppDir kopyası ~1,6 GB, AppImage ~0,3–0,5 GB. `target/rastium-appimage` ve `dist/` temizlenebilir. |