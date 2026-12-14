#!/usr/bin/env bash
# Rustium — Debian/Ubuntu .deb paketleyici.
#
# Girdi : target/release/{rastium,rastium_helper,rastium-mem} ve cef-dll-sys'in
#         indirdiği CEF dağıtımı (libcef.so, *.pak, icudtl.dat, locales/, ...).
# Çıktı : dist/rustium_<sürüm>_<mimari>.deb
#
# Bu betik DERLEME YAPMAZ. Sıra:
#   CEF_PATH="${XDG_CACHE_HOME:-$HOME/.cache}/rastium-cef" \
#     cargo build --release --locked -p rastium-app -p rastium-cli
#   packaging/linux/build-deb.sh
#
# Seçenekler:
#   --strip-cef        libcef.so ve yardımcı .so dosyalarını strip et.
#   --output <dosya>   .deb çıktı yolu.
#   -h, --help         Bu yardımı göster.
#
# Ortam değişkenleri:
#   CARGO_TARGET_DIR   Derleme dizini (varsayılan <repo>/target).
#   RASTIUM_DIST_DIR   Çıktı dizini (varsayılan <repo>/dist).
#   RASTIUM_VERSION    Sürüm etiketi (varsayılan: git describe -> Cargo.toml).
#   RASTIUM_LOCALES    Virgüllü locale listesi, tümü yerine (ör. "tr,en-US").
#
# Not: paket adı "rustium" (görünen ad), ikili adı "rastium" (kimlik) olarak
# kalır; /usr/bin/rustium, /usr/bin/rastium'a sembolik bağdır.

set -euo pipefail

log()  { printf '[deb] %s\n' "$*" >&2; }
warn() { printf '[deb] uyarı: %s\n' "$*" >&2; }
die()  { printf '[deb] hata: %s\n' "$*" >&2; exit 1; }

script_path="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd "$script_path/../.." && pwd)"

strip_cef=0
output=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --strip-cef) strip_cef=1; shift ;;
    --output)
      [[ $# -ge 2 ]] || die "--output bir dosya yolu ister"
      output="$2"; shift 2 ;;
    -h|--help)
      awk 'NR > 1 && /^set -euo pipefail/ { exit } NR > 1 { sub(/^# ?/, ""); print }' "${BASH_SOURCE[0]}"
      exit 0 ;;
    *) die "bilinmeyen seçenek: $1 (--help)" ;;
  esac
done

# dpkg mimarisi ile CEF/derleme mimarisi farklı adlar kullanır.
case "$(uname -m)" in
  x86_64|amd64)
    arch="x86_64"
    deb_arch="amd64"
    cef_dir_names=(cef_linux_x86_64)
    ;;
  aarch64|arm64)
    arch="aarch64"
    deb_arch="arm64"
    cef_dir_names=(cef_linux_arm64 cef_linux_aarch64)
    ;;
  *) die "desteklenmeyen mimari: $(uname -m) (x86_64/amd64, aarch64/arm64)" ;;
esac

target_dir="${CARGO_TARGET_DIR:-$repo_root/target}"
release_dir="$target_dir/release"
dist_dir="${RASTIUM_DIST_DIR:-$repo_root/dist}"
pkg_dir="$target_dir/rastium-deb/pkg"

# --- Sürüm çözümleme -------------------------------------------------------
# Sıra: RASTIUM_VERSION -> git describe -> Cargo.toml. Baştaki "v" atılır;
# dpkg sürüm sözdizimine uymayan karakterler "+" ile değiştirilir ve sürüm
# rakamla başlamıyorsa "0+" öneki eklenir (dpkg kuralı).
version="${RASTIUM_VERSION:-}"
if [[ -z "$version" ]]; then
  version="$(git -C "$repo_root" describe --tags --abbrev=0 2>/dev/null || true)"
fi
if [[ -z "$version" ]]; then
  version="$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\(.*\)"[[:space:]]*$/\1/p' "$repo_root/Cargo.toml" | head -n 1)"
fi
[[ -n "$version" ]] || die "sürüm bulunamadı; RASTIUM_VERSION verin"
version="${version#v}"
version="${version//[^A-Za-z0-9.+~-]/+}"
if [[ ! "$version" =~ ^[0-9] ]]; then
  version="0+$version"
fi

# --- Girdi denetimi --------------------------------------------------------
if [[ ! -x "$release_dir/rastium" || ! -x "$release_dir/rastium_helper" ]]; then
  die "derleme çıktısı yok: $release_dir/rastium ve $release_dir/rastium_helper gerekli.
  Önce şunu çalıştırın:
    CEF_PATH=\"\$HOME/.cache/rastium-cef\" cargo build --release --locked -p rastium-app -p rastium-cli"
fi

# CEF dağıtımını bul: önce varsa CEF_PATH (kendisi veya altındaki cef_linux_*
# dizini), yoksa target/release/build/cef-dll-sys/*/out/cef_linux_*.
cef_build_root="$release_dir/build/cef-dll-sys"
if [[ -z "${CEF_PATH:-}" && ! -d "$cef_build_root" ]]; then
  die "$cef_build_root yok ve CEF_PATH tanımlı değil: release derlemesi CEF dağıtımını indirmemiş görünüyor.
  CEF_PATH'i kalıcı bir dizine verip tekrar derleyin:
    CEF_PATH=\"\$HOME/.cache/rastium-cef\" cargo build --release -p rastium-app"
fi

required_cef=(
  libcef.so
  resources.pak
  chrome_100_percent.pak
  chrome_200_percent.pak
  icudtl.dat
  v8_context_snapshot.bin
)

# Birden fazla cef-dll-sys hash dizini olabilir; mimariye uyan, en yeni ve
# eksiksiz olanı seç.
cef_dir=""
while IFS= read -r candidate; do
  [[ -n "$candidate" && -d "$candidate" ]] || continue
  complete=1
  for f in "${required_cef[@]}"; do
    if [[ ! -f "$candidate/$f" ]]; then
      complete=0
      break
    fi
  done
  if [[ "$complete" -eq 1 && -d "$candidate/locales" ]]; then
    cef_dir="$candidate"
    break
  fi
done < <(
  if [[ -n "${CEF_PATH:-}" && -d "$CEF_PATH" ]]; then
    printf '%s\n' "$CEF_PATH"
    for name in "${cef_dir_names[@]}"; do
      find "$CEF_PATH" -maxdepth 2 -type d -name "$name" 2>/dev/null || true
    done
  fi
  if [[ -d "$cef_build_root" ]]; then
    find_args=()
    for name in "${cef_dir_names[@]}"; do
      if [[ ${#find_args[@]} -gt 0 ]]; then
        find_args+=(-o)
      fi
      find_args+=(-type d -name "$name")
    done
    find "$cef_build_root" "${find_args[@]}" -printf '%T@\t%p\n' 2>/dev/null \
      | sort -rn | cut -f2-
  fi
)

if [[ -z "$cef_dir" ]]; then
  die "CEF dağıtımı bulunamadı: CEF_PATH (${CEF_PATH:-yok}) veya $cef_build_root altında libcef.so, *.pak, icudtl.dat
  ve locales/ dizinini içeren geçerli CEF ağacı yok.
  CEF_PATH'i kalıcı bir dizine verip tekrar derleyin:
    CEF_PATH=\"\$HOME/.cache/rastium-cef\" cargo build --release -p rastium-app"
fi
log "CEF dizini: $cef_dir"

if [[ -f "$cef_dir/archive.json" ]]; then
  cef_archive="$(sed -n 's/.*"name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$cef_dir/archive.json" | head -n 1)"
  if [[ -n "$cef_archive" ]]; then
    log "CEF arşivi: $cef_archive"
  fi
fi

# --- Sahneleme -------------------------------------------------------------
lib_dir="$pkg_dir/usr/lib/rastium"
log "paket ağacı hazırlanıyor: $pkg_dir"
rm -rf "$pkg_dir"
install -d -m 0755 \
  "$pkg_dir/DEBIAN" \
  "$pkg_dir/usr/bin" \
  "$lib_dir" \
  "$pkg_dir/usr/share/applications" \
  "$pkg_dir/usr/share/icons/hicolor/scalable/apps" \
  "$pkg_dir/usr/share/icons/hicolor/256x256/apps" \
  "$pkg_dir/usr/share/icons/hicolor/128x128/apps" \
  "$pkg_dir/usr/share/doc/rastium" \
  "$pkg_dir/usr/share/licenses/rastium"

# İkililer CEF dosyalarıyla AYNI dizinde durur: libcef, resources.pak ve
# locales/ dosyalarını çalıştırılabilir dosyanın yanında arar. usr/bin
# altındaki girişler yalnızca FHS uyumu için sarmalayıcı/bağdır.
install -m 0755 "$release_dir/rastium" "$lib_dir/rastium"
install -m 0755 "$release_dir/rastium_helper" "$lib_dir/rastium_helper"

# Bellek ölçüm aracı isteğe bağlıdır (rastium-cli derlenmişse).
if [[ -x "$release_dir/rastium-mem" ]]; then
  install -m 0755 "$release_dir/rastium-mem" "$pkg_dir/usr/bin/rastium-mem"
else
  warn "rastium-mem yok, atlandı: $release_dir/rastium-mem"
fi

for f in "${required_cef[@]}"; do
  install -m 0644 "$cef_dir/$f" "$lib_dir/$f"
done

# GPU/yazılımsal çizim ve (kullanılmayan) sandbox yardımcısı: varsa kopyala.
for f in chrome-sandbox libvk_swiftshader.so libvulkan.so.1; do
  if [[ -f "$cef_dir/$f" ]]; then
    install -m 0755 "$cef_dir/$f" "$lib_dir/$f"
  else
    warn "CEF dizininde yok, atlandı: $f"
  fi
done

if [[ -f "$cef_dir/vk_swiftshader_icd.json" ]]; then
  install -m 0644 "$cef_dir/vk_swiftshader_icd.json" "$lib_dir/vk_swiftshader_icd.json"
fi

cp -a "$cef_dir/locales" "$lib_dir/locales"
log "locales: $(find "$lib_dir/locales" -maxdepth 1 -name '*.pak' | wc -l) dosya"

# Locale budama: 220 .pak ~51 MB. RASTIUM_LOCALES="tr,en-US" gibi daraltılabilir.
if [[ -n "${RASTIUM_LOCALES:-}" ]]; then
  log "locale listesi uygulanıyor: $RASTIUM_LOCALES"
  IFS=',' read -r -a keep_locales <<< "$RASTIUM_LOCALES"
  for pak in "$lib_dir/locales"/*.pak; do
    [[ -e "$pak" ]] || continue
    base="$(basename "$pak" .pak)"
    keep=0
    for k in "${keep_locales[@]}"; do
      case "$base" in
        "$k"|"$k"_*) keep=1 ;;
      esac
    done
    if [[ "$keep" -eq 0 ]]; then
      rm -f "$pak"
    fi
  done
  log "locales: $(find "$lib_dir/locales" -maxdepth 1 -name '*.pak' | wc -l) dosya kaldı"
fi

if [[ "$strip_cef" -eq 1 ]]; then
  if command -v strip >/dev/null 2>&1; then
    for so in libcef.so libvk_swiftshader.so libvulkan.so.1; do
      if [[ -f "$lib_dir/$so" ]]; then
        log "strip: $so"
        strip --strip-unneeded "$lib_dir/$so" || warn "strip başarısız: $so"
      fi
    done
  else
    warn "strip bulunamadı, --strip-cef atlandı"
  fi
fi

# --- /usr/bin sarmalayıcıları ----------------------------------------------
# POSIX sh sarmalayıcı: libcef.so ve yardımcı kütüphaneler /usr/lib/rastium
# içinde olduğundan LD_LIBRARY_PATH yalnızca bu süreç için genişletilir.
cat > "$pkg_dir/usr/bin/rastium" <<'WRAPPER'
#!/bin/sh
export LD_LIBRARY_PATH="/usr/lib/rastium${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec /usr/lib/rastium/rastium "$@"
WRAPPER
chmod 0755 "$pkg_dir/usr/bin/rastium"

# Görünen ad ile komut adı eşleşsin: /usr/bin/rustium -> rastium.
ln -sfn rastium "$pkg_dir/usr/bin/rustium"

# --- Masaüstü girişi, simgeler, lisanslar ----------------------------------
install -m 0644 "$script_path/rastium.desktop" "$pkg_dir/usr/share/applications/rastium.desktop"
install -m 0644 "$script_path/rastium.svg" "$pkg_dir/usr/share/icons/hicolor/scalable/apps/rastium.svg"

# 256x256 PNG depoda hazır; yoksa SVG'den üretmeyi dene.
if [[ -s "$script_path/rastium.png" ]]; then
  install -m 0644 "$script_path/rastium.png" "$pkg_dir/usr/share/icons/hicolor/256x256/apps/rastium.png"
else
  png_converter="$(command -v rsvg-convert || command -v magick || command -v convert || true)"
  if [[ -n "$png_converter" ]]; then
    case "$(basename "$png_converter")" in
      rsvg-convert)
        "$png_converter" -w 256 -h 256 "$script_path/rastium.svg" -o "$pkg_dir/usr/share/icons/hicolor/256x256/apps/rastium.png" ;;
      *)
        "$png_converter" -background none -density 96 "$script_path/rastium.svg" -resize 256x256 "$pkg_dir/usr/share/icons/hicolor/256x256/apps/rastium.png" ;;
    esac
  else
    # Simge kritik değil: masaüstü ortamı SVG'ye düşer.
    warn "256x256 PNG yok ve rsvg-convert/ImageMagick bulunamadı; 256x256 atlandı"
  fi
fi

if [[ -s "$script_path/rastium-128.png" ]]; then
  install -m 0644 "$script_path/rastium-128.png" "$pkg_dir/usr/share/icons/hicolor/128x128/apps/rastium.png"
else
  warn "rastium-128.png yok; 128x128 simge atlandı"
fi

# Lisanslar: proje MIT metni her zaman; LICENSES/ varsa Chromium/CEF BSD
# metinleri; CREDITS.html CEF dağıtımından gelir (bkz. docs/PACKAGING.md).
install -m 0644 "$repo_root/LICENSE" "$pkg_dir/usr/share/doc/rastium/copyright"
install -m 0644 "$repo_root/LICENSE" "$pkg_dir/usr/share/licenses/rastium/LICENSE"
if [[ -d "$repo_root/LICENSES" ]]; then
  cp -a "$repo_root/LICENSES/." "$pkg_dir/usr/share/licenses/rastium/"
else
  warn "LICENSES/ yok: Chromium/CEF BSD metinleri pakete girmiyor (bkz. docs/PACKAGING.md)"
fi
if [[ -f "$cef_dir/CREDITS.html" ]]; then
  install -m 0644 "$cef_dir/CREDITS.html" "$pkg_dir/usr/share/licenses/rastium/CREDITS.html"
else
  warn "CEF CREDITS.html yok: üçüncü taraf lisans bildirimleri eksik"
fi

# --- DEBIAN yardımcı betikleri ---------------------------------------------
# apt/dpkg arayüzü İngilizce olduğundan control metni İngilizce yazılır;
# betik içi yorumlar Türkçe kalır.
size_kb="$(du -sk "$pkg_dir/usr" | awk '{print $1}')"

cat > "$pkg_dir/DEBIAN/control" <<CONTROL
Package: rustium
Version: $version
Section: web
Priority: optional
Architecture: $deb_arch
Provides: rastium, www-browser
Installed-Size: $size_kb
Depends: libgtk-3-0 | libgtk-3-0t64, libnss3, libasound2 | libasound2t64, libx11-6, libxcb1, libxkbcommon0, libgbm1, libdrm2, libdbus-1-3, libexpat1, libgl1, libxcomposite1, libxdamage1, libxext6, libxfixes3, libxrandr2, libxi6, libxcursor1, libatk1.0-0 | libatk1.0-0t64, libatk-bridge2.0-0 | libatk-bridge2.0-0t64, libcups2 | libcups2t64, libpango-1.0-0, libcairo2, ca-certificates
Recommends: curl
Maintainer: Rustium Contributors <https://github.com/shenzy2023-bit/rustium>
Homepage: https://github.com/shenzy2023-bit/rustium
Description: Lightweight desktop web browser built with Rust, GTK3, and Chromium (CEF)
 Rustium uses Chromium (CEF 158 windowless OSR) inside a lean GTK3 shell
 with automatic tab suspension, PSS memory budgeting, built-in EasyList/EasyPrivacy
 adblocking, encrypted DNS (DoH), proxy/VPN tunneling, and site permission controls.
CONTROL

# postinst/postrm: masaüstü veritabanı ve simge önbelleği; araç yoksa
# (minimal konteynerler) hata vermeden geç.
cat > "$pkg_dir/DEBIAN/postinst" <<'POSTINST'
#!/bin/sh
set -e
update-desktop-database -q /usr/share/applications || true
gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
exit 0
POSTINST

cat > "$pkg_dir/DEBIAN/postrm" <<'POSTRM'
#!/bin/sh
set -e
update-desktop-database -q /usr/share/applications || true
gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
exit 0
POSTRM

chmod 0755 "$pkg_dir/DEBIAN/postinst" "$pkg_dir/DEBIAN/postrm"

# --- Paketleme -------------------------------------------------------------
if [[ -z "$output" ]]; then
  mkdir -p "$dist_dir"
  output="$dist_dir/rustium_${version}_${deb_arch}.deb"
else
  mkdir -p "$(dirname "$output")"
fi

command -v dpkg-deb >/dev/null 2>&1 \
  || die "dpkg-deb bulunamadı (Debian/Ubuntu: dpkg-dev paketi)."
command -v xz >/dev/null 2>&1 \
  || warn "xz bulunamadı; dpkg-deb -Zxz sıkıştırması başarısız olabilir"

log "sürüm: $version, mimari: $deb_arch ($arch), boyut: ${size_kb} KiB"
log "deb üretiliyor: $output"
rm -f "$output"
dpkg-deb --build --root-owner-group -Zxz "$pkg_dir" "$output"

[[ -s "$output" ]] || die "deb üretilemedi: $output"
chmod 0644 "$output"
log "hazır: $output ($(du -h "$output" | cut -f1))"
sha256sum "$output"