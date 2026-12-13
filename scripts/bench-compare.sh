#!/usr/bin/env bash
# Chrome ile Perde'yi aynı sayfalarla karşılaştırır (PSS, süreç sayısı).
#
# Kullanım:
#   scripts/bench-compare.sh
#   URLS="https://a https://b" scripts/bench-compare.sh
#
# Gereksinim: google-chrome, perde (target/debug/perde), perde-mem.

set -euo pipefail

cd "$(dirname "$0")/.."
PERDE=target/debug/perde
MEM=target/debug/perde-mem

[[ -x "$PERDE" ]] || { echo "önce derle: cargo build -p perde-app" >&2; exit 1; }
[[ -x "$MEM" ]] || { echo "perde-mem yok: cargo build -p perde-cli" >&2; exit 1; }

URLS="${URLS:-https://example.org https://en.wikipedia.org/wiki/WebAssembly https://en.wikipedia.org/wiki/CSS https://en.wikipedia.org/wiki/Rust_(programming_language)}"
read -r -a url_list <<<"$URLS"

cef_dir=$(find target/debug -name libcef.so -printf '%h\n' | head -1)
[[ -n "$cef_dir" ]] || { echo "CEF bulunamadı (cargo build -p perde-app)" >&2; exit 1; }
export LD_LIBRARY_PATH="$cef_dir:${LD_LIBRARY_PATH:-}"
export DISPLAY="${DISPLAY:-:0}"

cleanup() {
  pkill -9 -x perde 2>/dev/null || true
  pkill -9 -x perde_helper 2>/dev/null || true
  pkill -f 'user-data-dir=/tmp/perde-bench' 2>/dev/null || true
}
trap cleanup EXIT

measure() { "$MEM" "$1" 2>/dev/null | awk '/süreç|toplam/ {printf "%s ", $0} END {print ""}'; }

echo "=== Chrome (${#url_list[@]} sekme)"
rm -rf /tmp/perde-bench
google-chrome --no-first-run --no-default-browser-check \
  --user-data-dir=/tmp/perde-bench "${url_list[@]}" >/dev/null 2>&1 &
sleep 16
chrome_pid=$(pgrep -f 'user-data-dir=/tmp/perde-bench' | head -1)
[[ -n "$chrome_pid" ]] && measure "$chrome_pid"
pkill -f 'user-data-dir=/tmp/perde-bench' 2>/dev/null || true
sleep 2

echo "=== Perde (canlı -> askıya alma)"
PERDE_CYCLE_TABS=1 PERDE_IDLE_SECS=10 PERDE_MAX_LIVE=2 "$PERDE" \
  "${url_list[@]/#/--url=}" >/dev/null 2>&1 &
sleep 13
perde_pid=$(pgrep -x perde | head -1)
[[ -n "$perde_pid" ]] && { echo -n "canlı     : "; measure "$perde_pid"; }
sleep 20
[[ -n "$perde_pid" ]] && { echo -n "askıda    : "; measure "$perde_pid"; }
