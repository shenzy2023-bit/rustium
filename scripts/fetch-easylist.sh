#!/usr/bin/env bash
# EasyList'i indirip Rastium'nin filtre önbelleğine yazar.
# Rastium açılışta bu dosyayı bulursa tam listeyi kullanır.
set -euo pipefail

dir="${XDG_CACHE_HOME:-$HOME/.cache}/rastium/filters"
mkdir -p "$dir"

url="https://easylist.to/easylist/easylist.txt"
printf 'indiriliyor: %s\n' "$url"
curl -fsSL "$url" -o "$dir/easylist.txt"

printf 'yazıldı: %s (%s satır)\n' "$dir/easylist.txt" "$(wc -l < "$dir/easylist.txt")"
