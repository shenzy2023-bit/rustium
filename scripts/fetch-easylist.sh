#!/usr/bin/env bash
# EasyList ve EasyPrivacy listelerini indirip Rustium'un filtre önbelleğine yazar.
# Rustium açılışta bu dosyaları bulursa tam listeyi kullanır. Liste değiştiği için
# derlenmiş motor önbelleği (engine.dat) silinir; Rustium sonraki açılışta
# listeleri yeniden derleyip önbelleği tazeler.
set -euo pipefail

dir="${XDG_CACHE_HOME:-$HOME/.cache}/rastium/filters"
mkdir -p "$dir"

# Yarım kalan indirmeler geride kalmasın.
trap 'rm -f "$dir"/*.part' EXIT

base="https://easylist.to/easylist"
lists=(
  "easylist.txt=$base/easylist.txt"
  "easyprivacy.txt=$base/easyprivacy.txt"
)

for entry in "${lists[@]}"; do
  name="${entry%%=*}"
  url="${entry#*=}"
  printf 'indiriliyor: %s\n' "$url"
  curl -fsSL "$url" -o "$dir/$name.part"
  mv -f "$dir/$name.part" "$dir/$name"
  printf 'yazıldı: %s (%s satır)\n' "$dir/$name" "$(wc -l < "$dir/$name")"
done

# Bayat FlatBuffers önbelleğini geçersiz kıl.
rm -f "$dir/engine.dat"
