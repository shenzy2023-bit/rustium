#!/usr/bin/env bash
# Rastium RAM ölçüm betiği.
#
# Bir tarayıcıyı başlatır, süreç ağacını PSS (paylaşılan sayfalar bölünmüş
# gerçek fiziksel bellek) ile ölçer, sonra kapatır. Aynı betik hem Chrome hem
# Rastium için çalıştığı için karşılaştırma tarafsızdır.
#
# Kullanım:
#   scripts/bench-ram.sh --label chrome --marker m1 --wait 20 -- \
#     google-chrome --headless=new --user-data-dir=/tmp/x --remote-debugging-port=0 https://example.org
#
# Seçenekler:
#   --label   Rapor satırında görünecek ad
#   --marker  Süreçleri bulmak için komut satırında geçen tekil metin
#   --wait    Ölçümden önce beklenecek saniye (varsayılan 15)
#   --sample  Ölçüm sayısı (varsayılan 1); birden fazla ise aralıklı ölçer
#   --interval Ölçümler arası saniye (varsayılan 30)

set -euo pipefail

label="tarayıcı"
marker=""
wait_s=15
samples=1
interval=30

while [[ $# -gt 0 ]]; do
  case "$1" in
    --label) label="$2"; shift 2 ;;
    --marker) marker="$2"; shift 2 ;;
    --wait) wait_s="$2"; shift 2 ;;
    --sample) samples="$2"; shift 2 ;;
    --interval) interval="$2"; shift 2 ;;
    --) shift; break ;;
    *) break ;;
  esac
done

if [[ -z "$marker" ]]; then echo "hata: --marker zorunlu" >&2; exit 2; fi
if [[ $# -eq 0 ]]; then echo "hata: komut yok" >&2; exit 2; fi

"$@" >/dev/null 2>&1 &
launcher=$!

cleanup() {
  # Yalnızca bu ölçüme ait süreçler: marker ile eşleşenler.
  local p
  for p in $(pgrep -f -- "$marker" 2>/dev/null || true); do
    kill "$p" 2>/dev/null || true
  done
  kill "$launcher" 2>/dev/null || true
}
trap cleanup EXIT

sleep "$wait_s"

sum_pss() {
  local total=0 n=0 pid kb
  for pid in $(pgrep -f -- "$marker" 2>/dev/null || true); do
    kb=$(awk '/^Pss:/{print $2}' "/proc/$pid/smaps_rollup" 2>/dev/null || true)
    if [[ -n "${kb:-}" ]]; then total=$((total + kb)); n=$((n + 1)); fi
  done
  echo "$n $((total / 1024))"
}

echo "hedef : $label"
echo "komut : $*"
for ((i = 1; i <= samples; i++)); do
  read -r n mb <<<"$(sum_pss)"
  printf "ölçüm %d: %s süreç, %s MB PSS\n" "$i" "$n" "$mb"
  if [[ $i -lt $samples ]]; then sleep "$interval"; fi
done
