#!/usr/bin/env bash
# Chrome ile Rustium'u aynı sayfalarla karşılaştırır (PSS, süreç sayısı).
#
# Kullanım:
#   scripts/bench-compare.sh
#   scripts/bench-compare.sh --release
#   URLS="https://a https://b" scripts/bench-compare.sh
#   scripts/bench-compare.sh --json target/bench.json
#
# Gereksinim: google-chrome, rastium (target/debug/rastium ya da
# --release ile target/release/rastium), rastium-mem.

set -euo pipefail

cd "$(dirname "$0")/.."
PROFILE="debug"
RASTIUM=""
MEM=""

json_path=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --release)
      PROFILE="release"
      shift
      ;;
    --json)
      [[ $# -ge 2 ]] || { echo "--json için dosya yolu gerekli" >&2; exit 2; }
      json_path="$2"
      shift 2
      ;;
    -h | --help)
      sed -n '2,11p' "$0"
      exit 0
      ;;
    *)
      echo "bilinmeyen argüman: $1" >&2
      exit 2
      ;;
  esac
done

RASTIUM="target/$PROFILE/rastium"
MEM="target/$PROFILE/rastium-mem"

build_flags=""
if [[ "$PROFILE" == "release" ]]; then
  build_flags=" --release"
fi

[[ -x "$RASTIUM" ]] || { echo "önce derle: cargo build${build_flags} -p rastium-app" >&2; exit 1; }
[[ -x "$MEM" ]] || { echo "rastium-mem yok: cargo build${build_flags} -p rastium-cli" >&2; exit 1; }

URLS="${URLS:-https://example.org https://en.wikipedia.org/wiki/WebAssembly https://en.wikipedia.org/wiki/CSS https://en.wikipedia.org/wiki/Rust_(programming_language)}"
read -r -a url_list <<<"$URLS"

# CEF: önce derleme çıktısı (target/$PROFILE), yoksa kalıcı CEF_PATH / XDG önbelleği.
cef_dir=$(find "target/$PROFILE" -name libcef.so -printf '%h\n' 2>/dev/null | head -1 || true)
if [[ -z "$cef_dir" ]]; then
  cef_cache="${CEF_PATH:-${XDG_CACHE_HOME:-$HOME/.cache}/rastium-cef}"
  cef_dir=$(find "$cef_cache" -name libcef.so -printf '%h\n' 2>/dev/null | head -1 || true)
fi
[[ -n "$cef_dir" ]] || {
  echo "CEF bulunamadı: cargo build${build_flags} -p rastium-app ya da CEF_PATH (~/.cache/rastium-cef)" >&2
  exit 1
}
export LD_LIBRARY_PATH="$cef_dir:${LD_LIBRARY_PATH:-}"
export DISPLAY="${DISPLAY:-:0}"

cleanup() {
  pkill -9 -x rastium 2>/dev/null || true
  pkill -9 -x rastium_helper 2>/dev/null || true
  pkill -f 'user-data-dir=/tmp/rastium-bench' 2>/dev/null || true
  # Geçici Chrome profil dizinini geride bırakma.
  rm -rf /tmp/rastium-bench
}
trap cleanup EXIT

# Ölçüm: stdout'a eski metin biçimi, sayılar M_PROCS / M_PSS değişkenlerine.
M_PROCS=""
M_PSS=""
measure() {
  local out
  out=$("$MEM" "$1" 2>/dev/null || true)
  [[ -n "$out" ]] || return 0
  printf '%s\n' "$out" | awk '/süreç|toplam/ {printf "%s ", $0} END {print ""}'
  M_PROCS=$(printf '%s\n' "$out" | awk '/^süreç/ {print $3; exit}')
  M_PSS=$(printf '%s\n' "$out" | awk '/^toplam/ {print $3; exit}')
}

echo "=== Chrome (${#url_list[@]} sekme)"
rm -rf /tmp/rastium-bench
google-chrome --no-first-run --no-default-browser-check \
  --user-data-dir=/tmp/rastium-bench "${url_list[@]}" >/dev/null 2>&1 &
sleep 16
chrome_pid=$(pgrep -f 'user-data-dir=/tmp/rastium-bench' | head -1 || true)
chrome_procs=""
chrome_pss=""
if [[ -n "$chrome_pid" ]]; then
  measure "$chrome_pid"
  chrome_procs="$M_PROCS"
  chrome_pss="$M_PSS"
fi
pkill -f 'user-data-dir=/tmp/rastium-bench' 2>/dev/null || true
sleep 2

echo "=== Rustium (canlı -> askıya alma)"
RASTIUM_CYCLE_TABS=1 RASTIUM_IDLE_SECS=10 RASTIUM_MAX_LIVE=2 "$RASTIUM" \
  "${url_list[@]/#/--url=}" >/dev/null 2>&1 &
sleep 13
rastium_pid=$(pgrep -x rastium | head -1 || true)
live_procs=""
live_pss=""
susp_procs=""
susp_pss=""
if [[ -n "$rastium_pid" ]]; then
  echo -n "canlı     : "
  measure "$rastium_pid"
  live_procs="$M_PROCS"
  live_pss="$M_PSS"
fi
sleep 20
if [[ -n "$rastium_pid" ]]; then
  echo -n "askıda    : "
  measure "$rastium_pid"
  susp_procs="$M_PROCS"
  susp_pss="$M_PSS"
fi

# --json: Chrome, Rustium canlı ve askıda değerleri + Chrome'a göre RAM kazancı
# (askıya alınmış Rustium üzerinden hesaplanır).
if [[ -n "$json_path" ]]; then
  mkdir -p "$(dirname "$json_path")"
  savings=null
  if [[ -n "$chrome_pss" && -n "$susp_pss" ]]; then
    savings=$(awk -v c="$chrome_pss" -v r="$susp_pss" \
      'BEGIN {if (c + 0 <= 0) print "null"; else printf "%.1f", (c - r) * 100.0 / c}')
  fi
  urls_json="["
  for i in "${!url_list[@]}"; do
    [[ $i -eq 0 ]] || urls_json+=", "
    urls_json+="\"${url_list[$i]}\""
  done
  urls_json+="]"
  cat >"$json_path" <<EOF
{
  "urls": $urls_json,
  "chrome": {"procs": ${chrome_procs:-null}, "pss_mb": ${chrome_pss:-null}},
  "rustium_live": {"procs": ${live_procs:-null}, "pss_mb": ${live_pss:-null}},
  "rustium_suspended": {"procs": ${susp_procs:-null}, "pss_mb": ${susp_pss:-null}},
  "savings_pct": $savings
}
EOF
  echo "json      : $json_path"
fi
