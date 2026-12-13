#!/usr/bin/env bash
# Perde — Linux AppImage paketleyici.
#
# Girdi : target/release/{perde,perde_helper} ve cef-dll-sys'in indirdiği CEF
#         dağıtımı (libcef.so, *.pak, icudtl.dat, locales/, ...).
# Çıktı : dist/Perde-<sürüm>-<mimari>.AppImage
#
# Bu betik DERLEME YAPMAZ. Sıra:
#   CEF_PATH="${XDG_CACHE_HOME:-$HOME/.cache}/perde-cef" \
#     cargo build --release -p perde-app
#   packaging/linux/build-appimage.sh
#
# Seçenekler:
#   --download-only    Yalnızca appimagetool'u indirip çıkar, sonra çık.
#   --strip-cef        libcef.so ve yardımcı .so dosyalarını strip et.
#   --appdir <dizin>   AppDir hedefi (varsayılan: target/perde-appimage/Perde.AppDir).
#   --output <dosya>   AppImage çıktı yolu.
#   -h, --help         Bu yardımı göster.
#
# Ortam değişkenleri:
#   CARGO_TARGET_DIR   Derleme dizini (varsayılan <repo>/target).
#   PERDE_DIST_DIR     Çıktı dizini (varsayılan <repo>/dist).
#   PERDE_VERSION      Sürüm etiketi (varsayılan: git describe -> Cargo.toml).
#   PERDE_LOCALES      Virgüllü locale listesi, tümü yerine (ör. "tr,en-US").
#   APPIMAGETOOL_URL   appimagetool indirme adresi (ayna/test için).

set -euo pipefail

log()  { printf '[appimage] %s\n' "$*" >&2; }
warn() { printf '[appimage] uyarı: %s\n' "$*" >&2; }
die()  { printf '[appimage] hata: %s\n' "$*" >&2; exit 1; }

script_path="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd "$script_path/../.." && pwd)"

download_only=0
strip_cef=0
appdir=""
output=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --download-only) download_only=1; shift ;;
    --strip-cef)     strip_cef=1; shift ;;
    --appdir)
      [[ $# -ge 2 ]] || die "--appdir bir dizin ister"
      appdir="$2"; shift 2 ;;
    --output)
      [[ $# -ge 2 ]] || die "--output bir dosya yolu ister"
      output="$2"; shift 2 ;;
    -h|--help)
      awk 'NR > 1 && /^set -euo pipefail/ { exit } NR > 1 { sub(/^# ?/, ""); print }' "${BASH_SOURCE[0]}"
      exit 0 ;;
    *) die "bilinmeyen seçenek: $1 (--help)" ;;
  esac
done

case "$(uname -m)" in
  x86_64|amd64)  arch="x86_64" ;;
  aarch64|arm64) arch="aarch64" ;;
  *) die "desteklenmeyen mimari: $(uname -m) (x86_64, aarch64)" ;;
esac

target_dir="${CARGO_TARGET_DIR:-$repo_root/target}"
release_dir="$target_dir/release"
dist_dir="${PERDE_DIST_DIR:-$repo_root/dist}"
if [[ -z "$appdir" ]]; then
  appdir="$target_dir/perde-appimage/Perde.AppDir"
fi

tool_cache="${XDG_CACHE_HOME:-$HOME/.cache}/perde-tools"
appimagetool_appimage="$tool_cache/appimagetool-$arch.AppImage"
appimagetool_dir="$tool_cache/appimagetool-$arch"

# appimagetool'u indirir (yoksa) ve FUSE gerektirmeyen çıkarılmış hâlini hazırlar.
ensure_appimagetool() {
  mkdir -p "$tool_cache"

  if [[ ! -x "$appimagetool_appimage" ]]; then
    local -a urls=()
    if [[ -n "${APPIMAGETOOL_URL:-}" ]]; then
      urls+=("$APPIMAGETOOL_URL")
    fi
    urls+=(
      "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$arch.AppImage"
      "https://github.com/AppImage/AppImageKit/releases/download/continuous/appimagetool-$arch.AppImage"
    )

    local url part
    part="$appimagetool_appimage.part"
    for url in "${urls[@]}"; do
      log "appimagetool indiriliyor: $url"
      if curl -fL --retry 3 --connect-timeout 20 -o "$part" "$url"; then
        mv -f "$part" "$appimagetool_appimage"
        chmod 0755 "$appimagetool_appimage"
        break
      fi
      rm -f "$part"
      warn "indirilemedi: $url"
    done
    [[ -x "$appimagetool_appimage" ]] \
      || die "appimagetool indirilemedi. APPIMAGETOOL_URL verin ya da $tool_cache içine elle koyun."
  fi

  # appimagetool'un kendisi bir AppImage. FUSE bulunmayan ortamlarda (CI,
  # konteyner) çalışsın diye bir kez --appimage-extract ile açıp AppRun'ını
  # kullanıyoruz; böylece /dev/fuse gerekmiyor.
  if [[ ! -x "$appimagetool_dir/AppRun" ]]; then
    log "appimagetool açılıyor: $appimagetool_dir"
    rm -rf "$tool_cache/squashfs-root" "$appimagetool_dir"
    ( cd "$tool_cache" && "$appimagetool_appimage" --appimage-extract >/dev/null )
    mv "$tool_cache/squashfs-root" "$appimagetool_dir"
  fi
}

ensure_appimagetool

if [[ "$download_only" -eq 1 ]]; then
  log "hazır: $appimagetool_dir/AppRun"
  exit 0
fi

if [[ ! -x "$release_dir/perde" || ! -x "$release_dir/perde_helper" ]]; then
  die "derleme çıktısı yok: $release_dir/perde ve $release_dir/perde_helper gerekli.
  Önce şunu çalıştırın:
    CEF_PATH=\"\$HOME/.cache/perde-cef\" cargo build --release -p perde-app"
fi

# cef-dll-sys, CEF dağıtımını OUT_DIR'ın içine açar:
#   target/release/build/cef-dll-sys/<hash>/out/cef_linux_x86_64
cef_build_root="$release_dir/build/cef-dll-sys"
if [[ ! -d "$cef_build_root" ]]; then
  die "$cef_build_root yok: release derlemesi CEF dağıtımını hiç indirmemiş görünüyor.
  CEF_PATH'i kalıcı bir dizine verip tekrar derleyin:
    CEF_PATH=\"\$HOME/.cache/perde-cef\" cargo build --release -p perde-app"
fi

required_cef=(
  libcef.so
  resources.pak
  chrome_100_percent.pak
  chrome_200_percent.pak
  icudtl.dat
  v8_context_snapshot.bin
)

# Birden fazla cef-dll-sys hash dizini olabilir; en yeni ve eksiksiz olanı seç.
cef_dir=""
while IFS= read -r candidate; do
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
done < <(find "$cef_build_root" -type d -name 'cef_linux_x86_64' -printf '%T@\t%p\n' 2>/dev/null \
           | sort -rn | cut -f2-)

if [[ -z "$cef_dir" ]]; then
  die "CEF dağıtımı bulunamadı: $cef_build_root altında libcef.so, *.pak, icudtl.dat
  ve locales/ dizinini içeren 'cef_linux_x86_64' yok.
  Aranan komut:
    find $cef_build_root -type d -name cef_linux_x86_64
  CEF_PATH'i kalıcı bir dizine verip tekrar derleyin:
    CEF_PATH=\"\$HOME/.cache/perde-cef\" cargo build --release -p perde-app"
fi
log "CEF dizini: $cef_dir"

if [[ -f "$cef_dir/archive.json" ]]; then
  cef_archive="$(sed -n 's/.*"name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$cef_dir/archive.json" | head -n 1)"
  if [[ -n "$cef_archive" ]]; then
    log "CEF arşivi: $cef_archive"
  fi
fi

log "AppDir hazırlanıyor: $appdir"
rm -rf "$appdir"
install -d "$appdir/usr/bin" \
           "$appdir/usr/lib/perde" \
           "$appdir/usr/share/applications" \
           "$appdir/usr/share/icons/hicolor/scalable/apps" \
           "$appdir/usr/share/icons/hicolor/256x256/apps" \
           "$appdir/usr/share/licenses/perde"

# İkililer CEF dosyalarıyla AYNI dizinde durur: libcef, resources.pak ve
# locales/ dosyalarını çalıştırılabilir dosyanın yanında arar. usr/bin
# altındaki girişler yalnızca FHS uyumu için sembolik bağdır.
install -m 0755 "$release_dir/perde" "$appdir/usr/lib/perde/perde"
install -m 0755 "$release_dir/perde_helper" "$appdir/usr/lib/perde/perde_helper"
ln -sfn ../lib/perde/perde "$appdir/usr/bin/perde"
ln -sfn ../lib/perde/perde_helper "$appdir/usr/bin/perde_helper"

for f in "${required_cef[@]}"; do
  install -m 0644 "$cef_dir/$f" "$appdir/usr/lib/perde/$f"
done

# GPU/yazılımsal çizim ve (kullanılmayan) sandbox yardımcısı: varsa kopyala.
for f in chrome-sandbox libvk_swiftshader.so libvulkan.so.1; do
  if [[ -f "$cef_dir/$f" ]]; then
    install -m 0755 "$cef_dir/$f" "$appdir/usr/lib/perde/$f"
  else
    warn "CEF dizininde yok, atlandı: $f"
  fi
done

if [[ -f "$cef_dir/vk_swiftshader_icd.json" ]]; then
  install -m 0644 "$cef_dir/vk_swiftshader_icd.json" "$appdir/usr/lib/perde/vk_swiftshader_icd.json"
fi

cp -a "$cef_dir/locales" "$appdir/usr/lib/perde/locales"
log "locales: $(find "$appdir/usr/lib/perde/locales" -maxdepth 1 -name '*.pak' | wc -l) dosya"

# Locale budama: 220 .pak ~51 MB. PERDE_LOCALES="tr,en-US" gibi daraltılabilir.
if [[ -n "${PERDE_LOCALES:-}" ]]; then
  log "locale listesi uygulanıyor: $PERDE_LOCALES"
  IFS=',' read -r -a keep_locales <<< "$PERDE_LOCALES"
  for pak in "$appdir/usr/lib/perde/locales"/*.pak; do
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
  log "locales: $(find "$appdir/usr/lib/perde/locales" -maxdepth 1 -name '*.pak' | wc -l) dosya kaldı"
fi

if [[ "$strip_cef" -eq 1 ]]; then
  if command -v strip >/dev/null 2>&1; then
    for so in libcef.so libvk_swiftshader.so libvulkan.so.1; do
      if [[ -f "$appdir/usr/lib/perde/$so" ]]; then
        log "strip: $so"
        strip --strip-unneeded "$appdir/usr/lib/perde/$so" || warn "strip başarısız: $so"
      fi
    done
  else
    warn "strip bulunamadı, --strip-cef atlandı"
  fi
fi

install -m 0755 "$script_path/AppRun" "$appdir/AppRun"
install -m 0644 "$script_path/perde.desktop" "$appdir/perde.desktop"
install -m 0644 "$script_path/perde.desktop" "$appdir/usr/share/applications/perde.desktop"
install -m 0644 "$script_path/perde.svg" "$appdir/perde.svg"
install -m 0644 "$script_path/perde.svg" "$appdir/usr/share/icons/hicolor/scalable/apps/perde.svg"

# .DirIcon PNG olmalı: appimagetool SVG'yi kabul ediyor ama ERROR olarak
# işaretliyor ve sonraki sürümlerde reddedecek. Dönüştürücü varsa 256x256
# PNG üretiyoruz; yoksa SVG'ye düşüp uyarı bırakıyoruz.
png_converter="$(command -v rsvg-convert || command -v magick || command -v convert || true)"
if [[ -n "$png_converter" ]]; then
  case "$(basename "$png_converter")" in
    rsvg-convert)
      "$png_converter" -w 256 -h 256 "$script_path/perde.svg" -o "$appdir/perde.png" ;;
    magick|convert)
      "$png_converter" -background none -density 96 "$script_path/perde.svg" -resize 256x256 "$appdir/perde.png" ;;
    *)
      "$png_converter" -w 256 -h 256 -o "$appdir/perde.png" "$script_path/perde.svg" ;;
  esac
fi

if [[ -s "$appdir/perde.png" ]]; then
  install -m 0644 "$appdir/perde.png" "$appdir/usr/share/icons/hicolor/256x256/apps/perde.png"
  ln -sfn perde.png "$appdir/.DirIcon"
else
  warn "rsvg-convert/ImageMagick yok: .DirIcon SVG kalıyor (appimagetool uyaracak)"
  ln -sfn perde.svg "$appdir/.DirIcon"
fi

# Lisanslar: proje MIT metni her zaman; LICENSES/ varsa Chromium/CEF BSD
# metinleri ve üçüncü taraf bildirimleri; CREDITS.html CEF'ten gelir.
install -m 0644 "$repo_root/LICENSE" "$appdir/usr/share/licenses/perde/LICENSE"
if [[ -d "$repo_root/LICENSES" ]]; then
  cp -a "$repo_root/LICENSES/." "$appdir/usr/share/licenses/perde/"
else
  warn "LICENSES/ yok: Chromium/CEF BSD metinleri pakete girmiyor (bkz. docs/PACKAGING.md)"
fi
if [[ -f "$cef_dir/CREDITS.html" ]]; then
  install -m 0644 "$cef_dir/CREDITS.html" "$appdir/usr/share/licenses/perde/CREDITS.html"
else
  warn "CEF CREDITS.html yok: üçüncü taraf lisans bildirimleri eksik"
fi

version="${PERDE_VERSION:-}"
if [[ -z "$version" ]]; then
  version="$(git -C "$repo_root" describe --tags --abbrev=0 2>/dev/null || true)"
fi
if [[ -z "$version" ]]; then
  version="$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\(.*\)"[[:space:]]*$/\1/p' "$repo_root/Cargo.toml" | head -n 1)"
fi
[[ -n "$version" ]] || die "sürüm bulunamadı; PERDE_VERSION verin"
version="${version#v}"

if [[ -z "$output" ]]; then
  mkdir -p "$dist_dir"
  output="$dist_dir/Perde-$version-$arch.AppImage"
fi

log "AppImage üretiliyor: $output"
# --no-appstream: AppStream metainfo henüz yok (bkz. docs/PACKAGING.md).
# --comp zstd: gzip'e göre belirgin küçük dosya.
ARCH="$arch" "$appimagetool_dir/AppRun" --no-appstream --comp zstd "$appdir" "$output"

[[ -s "$output" ]] || die "AppImage üretilemedi: $output"
chmod 0755 "$output"
log "hazır: $output ($(du -h "$output" | cut -f1))"
sha256sum "$output"