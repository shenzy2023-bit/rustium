# ADR-005 — CEF penceresi GTK'ya gömülemiyor

> 13 Aralık 2026 · Durum: açık, OSR'ye geçiş planlanıyor

## Bulgu
CEF 158 (X11 ozone) ile `WindowInfo::set_as_child(parent_xid, bounds)` çağrısı
tarayıcıyı oluşturuyor, sayfa yükleniyor (başlık/adres olayları geliyor) ama
**X11 çocuk penceresi oluşmuyor**:

- `host.window_handle()` bir kimlik döndürüyor (örn. `0x1C00004`),
- bu kimlik X ağacında **yok**; Xlib `BadDrawable` veriyor (pencere değil,
  pixmap benzeri),
- CEF'in kendi bağlantısından `ChangeProperty/MapWindow/Shape::Mask` için
  `BadWindow` hataları düşüyor,
- GPU süreci X11 modunda `exit_code=139` ile çöküyor.

Aynı CEF, **kendi penceresini** oluşturunca (M1) sorunsuz render ediyor. Yani
sorun motor değil, gömme yolu.

## Denenenler (hepsi başarısız)
| Deneme | Sonuç |
|---|---|
| Ebeveyn = GtkDrawingArea penceresi | pencere yok |
| Ebeveyn = toplevel pencere + konum | pencere yok |
| `--ozone-platform=x11` (zorunlu) | GPU çökmesi, pencere yok |
| `--disable-gpu`, `--in-process-gpu` | pencere yok |
| `--use-alloy-style` + `RuntimeStyle::ALLOY` | pencere yok |
| `browser_host_create_browser_sync` ve async | ikisi de aynı |
| EventBox (kendi X penceresi) | pencere yok |

## Karar
**OSR (windowless) rendering**'e geç: CEF sayfayı belleğe çizer, biz GTK
`DrawingArea` üzerine Cairo ile basarız. Girdi olayları (`send_mouse_*`,
`send_key_event`) elle iletilir.

- Artı: toolkit/motor penceresi çakışması biter; Wayland/X11 ayrımı kalmaz.
- Eksi: CPU ile kompozisyon (GPU hızlandırma yok), girdi/IME kodunu biz yazarız.
- Kabul ölçütü: example.org ve Wikipedia görünür, kaydırma çalışır, 10 sekme
  açılır, RAM Chrome'un altında kalır.

## Alternatif (yedek)
CEF Views ile kendi penceresini kullanmak ve sekme şeridini Views widget'larıyla
yazmak. Daha "yerel" ama Chrome görünümünü CSS ile taklit etmek zorlaşır.
