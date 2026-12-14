#!/usr/bin/env bash
# Rustium — Debian/Ubuntu uyumlu .deb ve AppImage'ı konteynerde üretir.
#
# Neden konteyner? .deb ve AppImage ikilileri glibc'ye bağlanır. Ubuntu 22.04
# (glibc 2.35) tabanlı imaj kullanıldığında çıktı Debian 12+, Ubuntu 22.04+,
# Linux Mint 21+ ve Fedora gibi yeni dağıtımlarda çalışır; glibc 2.41 üzerinde
# derlenen bir ikili eski sistemlerde açılmaz.
#
# Kullanım:
#   packaging/linux/build-debian-container.sh
#
# Seçenekler:
#   -h, --help   Bu yardımı göster.
#
# Ortam değişkenleri:
#   RASTIUM_DEB_IMAGE     Derleme imajı (varsayılan ubuntu:22.04).
#   RASTIUM_VERSION       Sürüm etiketi (varsayılan: git describe -> Cargo.toml).
#   RASTIUM_LOCALES       Virgüllü locale listesi (ör. "tr,en-US").
#   CARGO_BUILD_JOBS      Paralel derleme işçi sayısı (varsayılan 2).
#   CEF_PATH              CEF dağıtım önbelleği (varsayılan ~/.cache/rastium-cef).
#   CARGO_HOME            Cargo kayıt önbelleği (~/.cargo).
#   XDG_CACHE_HOME        Araç/rustup önbellek kökü (~/.cache).
#   HTTP_PROXY, HTTPS_PROXY, http_proxy, https_proxy, NO_PROXY
#                         Konteynere olduğu gibi aktarılır.
#   SSL_CERT_FILE / CURL_CA_BUNDLE
#                         Varsa imaja bağlanır ve TLS araçlarına tanıtılır
#                         (sandbox/kurumsal proxy sertifikası için).
#
# Çıktı: dist/rustium_*.deb, dist/Rustium-*.AppImage, dist/SHA256SUMS

set -euo pipefail

log()  { printf '[deb-container] %s\n' "$*" >&2; }
warn() { printf '[deb-container] uyarı: %s\n' "$*" >&2; }
die()  { printf '[deb-container] hata: %s\n' "$*" >&2; exit 1; }

script_path="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd "$script_path/../.." && pwd)"

while [[ $# -gt 0 ]]; do
  case "$1" in
    -h|--help)
      awk 'NR > 1 && /^set -euo pipefail/ { exit } NR > 1 { sub(/^# ?/, ""); print }' "${BASH_SOURCE[0]}"
      exit 0 ;;
    *) die "bilinmeyen seçenek: $1 (--help)" ;;
  esac
done

# Fedora'da podman varsayılan; docker da desteklenir (root'suz docker için
# kullanıcı docker grubunda olmalı).
if command -v podman >/dev/null 2>&1; then
  runtime="podman"
elif command -v docker >/dev/null 2>&1; then
  runtime="docker"
else
  die "ne podman ne docker bulundu. Fedora: sudo dnf install podman"
fi
log "konteyner çalıştırıcısı: $runtime"

IMAGE="${RASTIUM_DEB_IMAGE:-ubuntu:22.04}"
log "imaj: $IMAGE (glibc 2.35 — Debian 12+, Ubuntu 22.04+, Mint 21+, Fedora)"

# --- Sürüm (konteynere aktarılır) ------------------------------------------
version="${RASTIUM_VERSION:-}"
if [[ -z "$version" ]]; then
  version="$(git -C "$repo_root" describe --tags --abbrev=0 2>/dev/null || true)"
fi
if [[ -z "$version" ]]; then
  version="$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\(.*\)"[[:space:]]*$/\1/p' "$repo_root/Cargo.toml" | head -n 1)"
fi
[[ -n "$version" ]] || die "sürüm bulunamadı; RASTIUM_VERSION verin"
version="${version#v}"
log "sürüm: $version"

# --- Kalıcı önbellekler ----------------------------------------------------
cef_cache="${CEF_PATH:-$HOME/.cache/rastium-cef}"
cargo_registry="${CARGO_HOME:-$HOME/.cargo}/registry"
tools_cache="${XDG_CACHE_HOME:-$HOME/.cache}/rastium-tools"
rustup_cache="${XDG_CACHE_HOME:-$HOME/.cache}/rastium-deb-rustup"
mkdir -p "$cef_cache" "$cargo_registry" "$tools_cache" "$rustup_cache" "$repo_root/dist"

run_args=(
  run --rm
  # --network=host: sandbox ve kurumsal proxy'ler çoğu zaman yalnızca host
  # loopback'inde dinler (ör. 127.0.0.1:45311); köprü ağında erişilemez.
  --network=host
  -e "CARGO_TARGET_DIR=/work/target-debian"
  -e "CEF_PATH=/cache/cef"
  -e "CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}"
  -e "RASTIUM_VERSION=$version"
  -e "XDG_CACHE_HOME=/root/.cache"
  -v "$repo_root:/work"
  -v "$cef_cache:/cache/cef"
  -v "$cargo_registry:/root/.cargo/registry"
  -v "$tools_cache:/root/.cache/rastium-tools"
  -v "$rustup_cache:/opt/rustup"
)

# locale budaması host'tan yönetilir
if [[ -n "${RASTIUM_LOCALES:-}" ]]; then
  run_args+=(-e "RASTIUM_LOCALES=$RASTIUM_LOCALES")
fi

# podman'de repo dizininin SELinux etiketi konteynerden okunamayabilir;
# yeniden etiketleme (yavaş, repo'yu kalıcı değiştirir) yerine etiketi kapat.
if [[ "$runtime" == "podman" ]]; then
  run_args+=(--security-opt label=disable)
fi

# --- Proxy ortam değişkenleri ---------------------------------------------
proxy_vars=(HTTP_PROXY HTTPS_PROXY http_proxy https_proxy NO_PROXY)
for name in "${proxy_vars[@]}"; do
  value="${!name:-}"
  if [[ -n "$value" ]]; then
    run_args+=(-e "$name=$value")
    log "$name konteynere aktarılıyor"
  fi
done

# --- Host proxy CA sertifikası --------------------------------------------
# Sandbox ağlarında TLS araya girer; sertifika sisteme eklenmezse apt-get,
# rustup, curl ve cargo "certificate verify failed" ile durur.
ca_file=""
for candidate in "${SSL_CERT_FILE:-}" "${CURL_CA_BUNDLE:-}"; do
  if [[ -n "$candidate" && -r "$candidate" ]]; then
    ca_file="$candidate"
    break
  fi
done

if [[ -n "$ca_file" ]]; then
  ca_abs="$(cd "$(dirname "$ca_file")" && pwd)/$(basename "$ca_file")"
  log "proxy CA bağlanıyor: $ca_abs"
  run_args+=(
    -v "$ca_abs:/tmp/host-proxy-ca.pem:ro"
    -e "SSL_CERT_FILE=/tmp/host-proxy-ca.pem"
    -e "CURL_CA_BUNDLE=/tmp/host-proxy-ca.pem"
    -e "CARGO_HTTP_CAINFO=/tmp/host-proxy-ca.pem"
  )
fi

# --- Konteyner içi betik ---------------------------------------------------
# Tek tırnaklı heredoc: $değişkenler konteynerde genişler (env ile geçiyoruz).
inner_script="$(cat <<'INNER_SCRIPT'
set -euo pipefail

export DEBIAN_FRONTEND=noninteractive
export HOME=/root
export XDG_CACHE_HOME=/root/.cache
# Toolchain ve rustup vekilleri /opt/rustup (kalıcı mount), cargo kaydı
# /root/.cargo (host ~/.cargo/registry mount'u) altında tutulur.
export RUSTUP_HOME=/opt/rustup
export CARGO_HOME=/root/.cargo
export PATH="/root/.cargo/bin:$PATH"

echo "[deb-sandbox] apt paketleri güncelleniyor"
apt-get update
# shellcheck disable=SC2086
apt-get install -y --no-install-recommends \
  build-essential cmake ninja-build pkg-config file curl ca-certificates \
  dpkg-dev xz-utils librsvg2-bin \
  libgtk-3-dev libnss3-dev libasound2-dev libx11-dev libxcb1-dev \
  libxkbcommon-dev libgbm-dev libgl1-mesa-dev libdrm-dev libdbus-1-dev \
  libexpat1-dev binutils

# Proxy CA'sı varsa sistem güven deposuna ekle: apt-get (https kaynaklar),
# rustup, curl ve cargo TLS doğrulamasını geçebilsin.
if [ -r /tmp/host-proxy-ca.pem ]; then
  cp /tmp/host-proxy-ca.pem /usr/local/share/ca-certificates/host-proxy.crt
  update-ca-certificates >/dev/null 2>&1 || true
  echo "[deb-sandbox] proxy CA sisteme kuruldu"
fi

if ! command -v rustc >/dev/null 2>&1; then
  echo "[deb-sandbox] rustup ile stable Rust kuruluyor (/opt/rustup)"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --profile minimal --default-toolchain stable --no-modify-path
fi
command -v rustc >/dev/null 2>&1 || { echo "[deb-sandbox] hata: rustc kurulamadı" >&2; exit 1; }
echo "[deb-sandbox] rustc: $(rustc --version)"
echo "[deb-sandbox] cargo: $(cargo --version)"

cd /work
echo "[deb-sandbox] release derlemesi (CARGO_TARGET_DIR=/work/target-debian)"
# --locked: Cargo.lock değişmesin (Debian build reproducibility).
cargo build --release --locked -p rastium-app -p rastium-cli

echo "[deb-sandbox] .deb paketleniyor"
RASTIUM_VERSION="$RASTIUM_VERSION" CARGO_TARGET_DIR=/work/target-debian \
  /work/packaging/linux/build-deb.sh --strip-cef

echo "[deb-sandbox] AppImage paketleniyor"
RASTIUM_VERSION="$RASTIUM_VERSION" CARGO_TARGET_DIR=/work/target-debian \
  /work/packaging/linux/build-appimage.sh --strip-cef

echo "[deb-sandbox] ikilinin glibc gereksinimi (son 5 simge sürümü)"
objdump -T /work/target-debian/release/rastium \
  | grep -oE 'GLIBC_[0-9]+\.[0-9]+' | sort -Vu | tail -n 5

echo "[deb-sandbox] deb bilgisi"
for deb in /work/dist/rustium_*.deb; do
  [ -e "$deb" ] || continue
  dpkg-deb --info "$deb"
done

echo "[deb-sandbox] sağlama toplamları"
(cd /work/dist && sha256sum Rustium-*.AppImage rustium_*.deb > SHA256SUMS && cat SHA256SUMS)
INNER_SCRIPT
)"

log "konteyner başlatılıyor ($runtime $IMAGE)"
"$runtime" "${run_args[@]}" "$IMAGE" bash -c "$inner_script"

log "bitti. Çıktılar: $repo_root/dist"
ls -la "$repo_root/dist" >&2 || true