# OSR ve Linux alt süreç notları

## 1. Sayfa neden görünmüyordu?
İki ayrı kök neden vardı:

1. **CEF penceresi GTK'ya gömülemiyor.** `set_as_child` ile oluşturulan tarayıcı
   için X11 penceresi hiç oluşmuyor (X ağacında yok, `BadDrawable`). Bu yüzden
   pencere gömme terk edildi → **OSR (windowless render)**.
2. **Renderer süreçleri hiç doğmuyordu.** Fedora/SELinux ortamında CEF'in
   zygote fork'u renderer üretmiyordu; süreç listesinde yalnızca zygote'lar
   görünüyordu (`--type=renderer` yok). `--no-zygote` ile renderer, GPU, network
   ve storage süreçleri doğdu.

## 2. Çalışan kombinasyon
```
--ozone-platform=x11 --no-zygote --use-alloy-style
```
Bunlar `main.rs` içinde otomatik ekleniyor (kendini bir kez yeniden başlatır).

## 3. OSR akışı
- `Settings.windowless_rendering_enabled = 1`
- `WindowInfo::set_as_windowless(parent_xid)`
- `RenderHandler::on_paint` → BGRA kare → sekme başına tampon
- GTK `DrawingArea::connect_draw` → Cairo `ImageSurface` → ekrana bas
- Mesaj pompası: 4 ms'lik GLib zamanlayıcısı, her turda `do_message_loop_work()`
- Girdi: fare olayları `send_mouse_*` ile CEF'e iletilir (klavye sırada)

## 4. Ölçümler (13 Aralık 2026)

### 4 sekme (example.org, WebAssembly, CSS, Rust)

| Durum | Süreç | PSS |
|---|---|---|
| Chrome 159 (4 sekme canlı) | 23 | 614,6 MB |
| Rustium (4 sekme canlı, OSR) | 13 | 801,6 MB |
| Rustium (max_live=2, askıya alma sonrası) | 7 | **485,3 MB** |
| Rustium (boşta askıya alma, 3 sekme kapalı) | 7 | 522,9 MB |

OSR'nin kare tamponları canlı sekme başına ek yük getiriyor; kazanç askıya
almadan geliyor. Hedef: `max_live=3-4`, boşta 5 dk varsayılanlarıyla
Chrome'un ~%20 altında kalmak.

### 3 sekme (önceki ölçüm)
| Tarayıcı | Süreç | PSS |
|---|---|---|
| Chrome 159 | 22 | 657,6 MB |
| Rustium (CEF 158, OSR) | 12 | 665,4 MB |

Süreç sayısı %45 düşük; RAM farkı yok. Asıl kazanç **sekme askıya alma**
devreye girince gelecek (politika kodu hazır, doğrulanacak).
