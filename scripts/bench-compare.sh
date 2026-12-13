#!/usr/bin/env bash
# Chrome ile Rastium'yi aynı sayfalarla karşılaştırır (PSS, süreç sayısı).
#
# Kullanım:
#   scripts/bench-compare.sh
#   URLS="https://a https://b" scripts/bench-compare.sh
#
# Gereksinim: google-chrome, rastium (target/debug/rastium), rastium-mem.

set -euo pipefail

cd "$(dirname "$0")/.."
RASTIUM=target/debug/rastium
MEM=target/debug/rastium-mem

[[ -x "$RASTIUM" ]] || { echo "önce derle: cargo build -p rastium-app" >&2; exit 1; }
[[ -x "$MEM" ]] || { echo "rastium-mem yok: cargo build -p rastium-cli" >&2; exit 1; }

URLS="${URLS:-https://example.org https://en.wikipedia.org/wiki/WebAssembly https://en.wikipedia.org/wiki/CSS https://en.wikipedia.org/wiki/Rust_(programming_language)}"
read -r -a url_list <<<"$URLS"

cef_dir=$(find target/debug -name libcef.so -printf '%h\n' | head -1)
[[ -n "$cef_dir" ]] || { echo "CEF bulunamadı (cargo build -p rastium-app)" >&2; exit 1; }
export LD_LIBRARY_PATH="$cef_dir:${LD_LIBRARY_PATH:-}"
export DISPLAY="${DISPLAY:-:0}"

cleanup() {
  pkill -9 -x rastium 2>/dev/null || true
  pkill -9 -x rastium_helper 2>/dev/null || true
  pkill -f 'user-data-dir=/tmp/rastium-bench' 2>/dev/null || true
}
trap cleanup EXIT

measure() { "$MEM" "$1" 2>/dev/null | awk '/süreç|toplam/ {printf "%s ", $0} END {print ""}'; }

echo "=== Chrome (${#url_list[@]} sekme)"
rm -rf /tmp/rastium-bench
google-chrome --no-first-run --no-default-browser-check \
  --user-data-dir=/tmp/rastium-bench "${url_list[@]}" >/dev/null 2>&1 &
sleep 16
chrome_pid=$(pgrep -f 'user-data-dir=/tmp/rastium-bench' | head -1)
[[ -n "$chrome_pid" ]] && measure "$chrome_pid"
pkill -f 'user-data-dir=/tmp/rastium-bench' 2>/dev/null || true
sleep 2

echo "=== Rastium (canlı -> askıya alma)"
RASTIUM_CYCLE_TABS=1 RASTIUM_IDLE_SECS=10 RASTIUM_MAX_LIVE=2 "$RASTIUM" \
  "${url_list[@]/#/--url=}" >/dev/null 2>&1 &
sleep 13
rastium_pid=$(pgrep -x rastium | head -1)
[[ -n "$rastium_pid" ]] && { echo -n "canlı     : "; measure "$rastium_pid"; }
sleep 20
[[ -n "$rastium_pid" ]] && { echo -n "askıda    : "; measure "$rastium_pid"; }
