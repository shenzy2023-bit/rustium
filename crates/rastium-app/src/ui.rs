//! Chrome'a benzeyen kabuk: sekme şeridi, araç çubuğu, içerik alanı.
//!
//! Bu modül yalnızca GTK bilir; CEF çağrıları `app` içinde yapılır.

use std::cell::Cell;
use std::time::Instant;

use gtk::prelude::*;

use crate::app;
use crate::panel::{Panel, PanelPage};

pub const WINDOW_TITLE: &str = "Rustium";

/// Uygulama logosu (ikiliye gömülü şeffaf PNG; pencere, diyaloglar ve Hakkında için).
const APP_LOGO_PNG: &[u8] = include_bytes!("../../../packaging/linux/rastium.png");

/// Gömülü PNG logosunu istenen piksel boyutunda `Pixbuf`'a çözer.
fn app_logo_pixbuf(size: i32) -> Option<gtk::gdk_pixbuf::Pixbuf> {
    use gtk::gdk_pixbuf::prelude::PixbufLoaderExt;

    let loader = gtk::gdk_pixbuf::PixbufLoader::with_type("png").ok()?;
    loader.write(APP_LOGO_PNG).ok()?;
    loader.close().ok()?;
    let pixbuf = loader.pixbuf()?;
    if size > 0 && (pixbuf.width() != size || pixbuf.height() != size) {
        pixbuf.scale_simple(size, size, gtk::gdk_pixbuf::InterpType::Bilinear)
    } else {
        Some(pixbuf)
    }
}

pub struct Ui {
    pub window: gtk::Window,
    pub tab_strip: gtk::Box,
    pub stack: gtk::Stack,
    pub url_entry: gtk::Entry,
    /// Adres çubuğunun solundaki kilit ikonu (HTTPS / HTTP / yerel).
    pub lock: gtk::Image,
    pub back: gtk::Button,
    pub forward: gtk::Button,
    pub reload: gtk::Button,
    /// Adres çubuğundaki yer imi yıldızı (dolu/boş).
    pub star: gtk::Button,
    pub menu_button: gtk::Button,
    /// Kalkan düğmesi: açılır panelde site başına açma/kapama sunar.
    pub shield_button: gtk::Button,
    pub shield_icon: gtk::Image,
    /// Sayfada engellenen istek sayısı; sıfırken boş kalır.
    pub shield_count: gtk::Label,
    /// Sağ yan paneli (geçmiş / yer imleri) açıp kapatan kap.
    pub panel: gtk::Revealer,
    pub panel_view: Panel,
    /// Sayfada ara çubuğu (Ctrl+F); kapalıyken yer kaplamaz.
    pub find_revealer: gtk::Revealer,
    pub find_entry: gtk::Entry,
    /// Eşleşme sayacı ("2/11").
    pub find_count: gtk::Label,
    pub tabs: Vec<TabView>,
    pub active: Option<u64>,
    pub next_id: u64,
}

pub struct TabView {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub area: gtk::DrawingArea,
    pub tab_box: gtk::EventBox,
    pub label: gtk::Label,
    pub favicon: gtk::Label,
    /// Sekmeyi kapatan düğme; sabitlenmiş sekmede gizlenir.
    pub close_button: gtk::Button,
    pub last_active: Instant,
    pub suspended: bool,
    /// Sabitlenmiş sekme: kapatılamaz ve şeridin solunda durur.
    pub pinned: bool,
    /// Sekmenin sesi kısıldı (Chrome'daki hoparlör simgesi).
    pub muted: bool,
    /// Sekmede ses/video oynuyor.
    pub playing_media: bool,
    /// Sayfada kaydedilmemiş form girdisi var.
    pub form_dirty: bool,
    /// Son kaydırma konumu (x, y).
    pub scroll_pos: (i32, i32),
    /// Bu sekmenin sayfasında son bilinen engellenen istek sayısı.
    ///
    /// `Cell` seçildi: `set_shield_state(&self, ...)` alıcıyı `&mut self`e
    /// çevirmeden sekmeye yazabilsin diye. Rozet tazelemesi `STATE` ödüncü
    /// açıkken yalnızca paylaşılan ödünç alabildiği için `&mut self` gerekmez.
    pub blocked_count: Cell<u64>,
}

pub fn install_css() {
    // Stil ayrı dosyada: tema değişiklikleri Rust derlemesini kirletmesin.
    let provider = gtk::CssProvider::new();
    if let Err(e) = provider.load_from_data(include_str!("theme.css").as_bytes()) {
        eprintln!("CSS yüklenemedi: {e}");
    }
    if let Some(screen) = gtk::gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(
            &screen,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

/// Widget'a "pointer" imleci ekler (GTK3'te düğmeler varsayılan oku korur).
///
/// GTK3'te `gtk::Button`, `gtk::ListBoxRow` ve `gtk::Switch` gibi widget'ların
/// kendi GDK penceresi yoktur (NO_WINDOW); bu yüzden imleç `window()` üzerinden
/// atanır, o da yoksa en üst pencereye düşülür. Üzerine gelindiğinde imleç
/// atanır, ayrılırken sıfırlanır: aksi hâlde işaretçi pencerenin tamamında el
/// olarak kalırdı. `enter` olayı ancak widget gerçekleştikten sonra gelebildiği
/// için gerçekleşmemiş widget'ta çağrı sessizce atlanır.
pub fn set_pointer_cursor(widget: &impl IsA<gtk::Widget>) {
    let widget = widget.upcast_ref::<gtk::Widget>().clone();
    widget.add_events(
        gtk::gdk::EventMask::ENTER_NOTIFY_MASK | gtk::gdk::EventMask::LEAVE_NOTIFY_MASK,
    );

    let enter = widget.clone();
    widget.connect_enter_notify_event(move |_, _| {
        apply_cursor(&enter, Some("pointer"));
        gtk::glib::Propagation::Proceed
    });
    let leave = widget.clone();
    widget.connect_leave_notify_event(move |_, _| {
        apply_cursor(&leave, None);
        gtk::glib::Propagation::Proceed
    });
}

/// Widget'ın imlecini yazar; `None` varsayılan oka döner.
///
/// Kendi GDK penceresi olmayan widget'larda (ör. `gtk::Button` NO_WINDOW'dur)
/// `window()` boş dönebilir; o durumda en üst pencerenin GDK penceresine
/// yazılır. Çıkışta imleç sıfırlandığı için bu, pencerenin tamamında kalıcı
/// bir el işaretçisi bırakmaz.
fn apply_cursor(widget: &gtk::Widget, name: Option<&str>) {
    let window = widget
        .window()
        .or_else(|| widget.toplevel().and_then(|top| top.window()));
    let Some(window) = window else {
        return;
    };
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let cursor = name.and_then(|name| gtk::gdk::Cursor::from_name(&display, name));
    window.set_cursor(cursor.as_ref());
}

fn map_button(button: u32) -> Option<cef::MouseButtonType> {
    use cef::MouseButtonType;
    match button {
        1 => Some(MouseButtonType::LEFT),
        2 => Some(MouseButtonType::MIDDLE),
        3 => Some(MouseButtonType::RIGHT),
        _ => None,
    }
}

/// Chrome'un metin ikonları (← → ↻ ⋮): emoji değil, sade glif.
fn text_button(text: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    button.set_tooltip_text(Some(tooltip));
    button.set_relief(gtk::ReliefStyle::None);
    button
}

/// URL'de alan adını parlak, protokol/yolu sönük gösterir (Chrome omnibox).
fn style_url(entry: &gtk::Entry, url: &str) {
    use gtk::pango;
    let list = pango::AttrList::new();
    let len = url.len();
    if len == 0 {
        entry.set_attributes(&list);
        return;
    }
    let (start, end) = domain_range(url);
    let bright = pango::AttrColor::new_foreground(0xe8 * 257, 0xea * 257, 0xed * 257);
    let muted = pango::AttrColor::new_foreground(0x9a * 257, 0xa0 * 257, 0xa6 * 257);

    if start > 0 {
        let mut attr = muted.clone();
        attr.set_start_index(0);
        attr.set_end_index(start as u32);
        list.insert(attr);
    }
    let mut attr = bright;
    attr.set_start_index(start as u32);
    attr.set_end_index(end as u32);
    list.insert(attr);
    if end < len {
        let mut attr = muted;
        attr.set_start_index(end as u32);
        attr.set_end_index(len as u32);
        list.insert(attr);
    }
    entry.set_attributes(&list);
}

/// Alan adının URL içindeki bayt aralığı.
fn domain_range(url: &str) -> (usize, usize) {
    let start = url.find("://").map(|i| i + 3).unwrap_or(0);
    let rest = &url[start..];
    let end = rest
        .find(['/', '?', '#'])
        .map(|i| start + i)
        .unwrap_or(url.len());
    (start, end)
}

/// Site adından favicon harfi ve renk sınıfı üretir (Chrome'un harf avatarı).
pub fn favicon_letter(url: &str) -> (String, usize) {
    let host = url
        .split("://")
        .nth(1)
        .unwrap_or(url)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .trim_start_matches("www.");
    let letter = host
        .chars()
        .next()
        .unwrap_or('R')
        .to_uppercase()
        .to_string();
    let mut hash: u32 = 0;
    for b in host.bytes() {
        hash = hash.wrapping_mul(31).wrapping_add(b as u32);
    }
    (letter, (hash as usize) % 6)
}

/// Sekme favicon'unu adrese göre günceller.
fn update_favicon(label: &gtk::Label, url: &str) {
    let (letter, idx) = favicon_letter(url);
    label.set_text(&letter);
    let ctx = label.style_context();
    for i in 0..6 {
        ctx.remove_class(&format!("fav-{i}"));
    }
    ctx.add_class(&format!("fav-{idx}"));
}

/// Yer imi yıldızını duruma göre boyar: dolu ikon + "active" sınıfı.
fn update_star_button(star: &gtk::Button, active: bool) {
    let icon = if active {
        "starred-symbolic"
    } else {
        "non-starred-symbolic"
    };
    star.set_image(Some(&gtk::Image::from_icon_name(
        Some(icon),
        gtk::IconSize::Menu,
    )));
    let ctx = star.style_context();
    if active {
        ctx.add_class("active");
    } else {
        ctx.remove_class("active");
    }
}

/// Menü satırı: solda başlık, sağda kısayol ipucu.
fn menu_item(title: &str, accel: &str) -> gtk::Button {
    let button = gtk::Button::new();
    button.set_relief(gtk::ReliefStyle::None);
    button.set_halign(gtk::Align::Fill);

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    row.pack_start(&label, true, true, 0);
    if !accel.is_empty() {
        let hint = gtk::Label::new(Some(accel));
        hint.style_context().add_class("menu-accel");
        row.pack_end(&hint, false, false, 0);
    }
    button.add(&row);
    button
}

/// Sağ üst menüyü ve öğelerini bağlar.
///
/// Menü bir `gtk::Popover`dır: `MenuButton` gibi kendi içeriğini yönetmez,
/// böylece Chrome'daki gibi sağa yaslı, koyu ve köşeleri yuvarlak durur.
fn wire_menu(menu_button: &gtk::Button, panel: &Panel, star: &gtk::Button, window: &gtk::Window) {
    let popover = gtk::Popover::new(Some(menu_button));
    popover.set_position(gtk::PositionType::Bottom);
    popover.set_modal(true);
    popover.style_context().add_class("rastium-popover");

    let menu = gtk::Box::new(gtk::Orientation::Vertical, 2);
    menu.style_context().add_class("rastium-menu");

    let new_tab = menu_item("Yeni sekme", "Ctrl+T");
    let bookmark = menu_item("Bu sayfayı yer imlerine ekle", "Ctrl+D");
    let history = menu_item("Geçmiş", "Ctrl+H");
    let bookmarks = menu_item("Yer imleri", "Ctrl+Shift+O");
    let downloads = menu_item("İndirmeler", "Ctrl+J");
    let settings = menu_item("Ayarlar", "Ctrl+,");
    let reader = menu_item("Okuma modu", "F9");
    let devtools = menu_item("Geliştirici araçları", "F12");
    let about = menu_item("Hakkında", "");

    // Menü satırlarının hepsi tıklanabilir: hepsi el imleci göstersin.
    for item in [
        &new_tab, &bookmark, &history, &bookmarks, &downloads, &settings, &reader, &devtools,
        &about,
    ] {
        set_pointer_cursor(item);
    }

    let separator = || {
        let line = gtk::Separator::new(gtk::Orientation::Horizontal);
        line.style_context().add_class("menu-sep");
        line.set_margin_top(4);
        line.set_margin_bottom(4);
        line
    };

    menu.pack_start(&new_tab, false, false, 0);
    menu.pack_start(&bookmark, false, false, 0);
    menu.pack_start(&separator(), false, false, 0);
    menu.pack_start(&history, false, false, 0);
    menu.pack_start(&bookmarks, false, false, 0);
    menu.pack_start(&downloads, false, false, 0);
    menu.pack_start(&separator(), false, false, 0);
    menu.pack_start(&settings, false, false, 0);
    menu.pack_start(&reader, false, false, 0);
    menu.pack_start(&devtools, false, false, 0);
    menu.pack_start(&separator(), false, false, 0);
    menu.pack_start(&about, false, false, 0);

    popover.add(&menu);
    popover.show_all();

    let popover_ref = popover.clone();
    new_tab.connect_clicked(move |_| {
        popover_ref.popdown();
        app::new_tab(None);
    });

    let popover_ref = popover.clone();
    let panel_ref = panel.clone();
    let star_ref = star.clone();
    bookmark.connect_clicked(move |_| {
        if let Some((url, title)) = app::current_page()
            && app::add_bookmark(&url, &title)
        {
            update_star_button(&star_ref, true);
            panel_ref.refresh();
        }
        popover_ref.popdown();
    });

    let popover_ref = popover.clone();
    let panel_ref = panel.clone();
    history.connect_clicked(move |_| {
        popover_ref.popdown();
        panel_ref.open(PanelPage::History);
    });

    let popover_ref = popover.clone();
    let panel_ref = panel.clone();
    bookmarks.connect_clicked(move |_| {
        popover_ref.popdown();
        panel_ref.open(PanelPage::Bookmarks);
    });

    let popover_ref = popover.clone();
    let panel_ref = panel.clone();
    downloads.connect_clicked(move |_| {
        popover_ref.popdown();
        panel_ref.open(PanelPage::Downloads);
    });

    let popover_ref = popover.clone();
    settings.connect_clicked(move |_| {
        popover_ref.popdown();
        app::open_settings();
    });

    let popover_ref = popover.clone();
    reader.connect_clicked(move |_| {
        popover_ref.popdown();
        app::toggle_reader_mode();
    });

    let popover_ref = popover.clone();
    devtools.connect_clicked(move |_| {
        popover_ref.popdown();
        app::open_dev_tools();
    });

    let parent = window.clone();
    about.connect_clicked(move |_| show_about(&parent));

    menu_button.connect_clicked(move |_| popover.popup());
}

/// Kalkan açılır panelini kurar ve site anahtarını bağlar.
///
/// Panel her açılışta durumu `app::current_shield_info` üzerinden tazeler;
/// anahtar değişimi de aynı kaynaktan geri okunur, böylece GTK'nın tuttuğu
/// durum ile tarayıcının durumu ayrışmaz. Ağ (DNS/Proxy), parmak izi ve filtre
/// kuralı satırları ayarlar penceresiyle aynı kaynaktan (`Settings`) beslenir;
/// iki arayüz böylece aynı gerçeği gösterir.
fn wire_shield(shield_button: &gtk::Button) {
    use std::cell::RefCell;
    use std::rc::Rc;

    let popover = gtk::Popover::new(Some(shield_button));
    popover.set_position(gtk::PositionType::Bottom);
    popover.set_modal(true);
    let popover_ctx = popover.style_context();
    popover_ctx.add_class("rastium-popover");
    popover_ctx.add_class("shield-popover");

    // "rastium-menu" sınıfı düğmeleri menüdeki gibi düz çizer.
    let body = gtk::Box::new(gtk::Orientation::Vertical, 6);
    body.style_context().add_class("rastium-menu");

    let title = gtk::Label::new(Some("Rustium Kalkanı"));
    title.set_xalign(0.0);
    title.style_context().add_class("shield-title");

    let host = gtk::Label::new(None);
    host.set_xalign(0.0);
    host.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    host.style_context().add_class("shield-host");

    let site_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let site_label = gtk::Label::new(Some("Bu site için kalkan"));
    site_label.set_xalign(0.0);
    site_label.set_hexpand(true);
    let site_switch = gtk::Switch::new();
    site_switch.set_valign(gtk::Align::Center);
    site_row.pack_start(&site_label, true, true, 0);
    site_row.pack_end(&site_switch, false, false, 0);
    set_pointer_cursor(&site_switch);

    let separator = || {
        let line = gtk::Separator::new(gtk::Orientation::Horizontal);
        line.style_context().add_class("menu-sep");
        line
    };

    // Bölüm başlıkları paneli taranabilir tutar; her biri küçük ve sönüktür.
    let section = |text: &str| {
        let label = gtk::Label::new(Some(text));
        label.set_xalign(0.0);
        label.style_context().add_class("shield-section");
        label
    };
    let page_section = section("Bu sayfa");
    let privacy_section = section("Gizlilik");
    let network_section = section("Ağ ve parmak izi");
    let filter_section = section("Filtreler");

    let stat = || {
        let label = gtk::Label::new(None);
        label.set_xalign(0.0);
        label.style_context().add_class("shield-stat");
        label
    };
    let page_stat = stat();
    let total_stat = stat();
    let https_stat = stat();
    let cosmetic_stat = stat();
    let tracking_stat = stat();
    let cookie_stat = stat();
    let brake_stat = stat();
    let dns_stat = stat();
    let proxy_stat = stat();
    let afp_stat = stat();
    let rules_stat = stat();
    let perm_stat = stat();

    // Eylem düğmeleri: düz çizilir, menü öğesi gibi davranır.
    let zapper = gtk::Button::with_label("Sayfada öğe gizle");
    zapper.set_relief(gtk::ReliefStyle::None);
    zapper.set_halign(gtk::Align::Fill);
    let clear_cookies = gtk::Button::with_label("Bu sitenin çerezlerini temizle");
    clear_cookies.set_relief(gtk::ReliefStyle::None);
    clear_cookies.set_halign(gtk::Align::Fill);
    let reset_perms = gtk::Button::with_label("Bu sitenin izinlerini sıfırla");
    reset_perms.set_relief(gtk::ReliefStyle::None);
    reset_perms.set_halign(gtk::Align::Fill);

    let settings = gtk::Button::with_label("Ayarlar...");
    settings.set_relief(gtk::ReliefStyle::None);
    settings.set_halign(gtk::Align::Fill);

    for item in [&zapper, &clear_cookies, &reset_perms, &settings] {
        set_pointer_cursor(item);
    }

    body.pack_start(&title, false, false, 0);
    body.pack_start(&host, false, false, 0);
    body.pack_start(&site_row, false, false, 0);
    body.pack_start(&separator(), false, false, 0);
    body.pack_start(&page_section, false, false, 0);
    body.pack_start(&page_stat, false, false, 0);
    body.pack_start(&total_stat, false, false, 0);
    body.pack_start(&perm_stat, false, false, 0);
    body.pack_start(&separator(), false, false, 0);
    body.pack_start(&privacy_section, false, false, 0);
    body.pack_start(&https_stat, false, false, 0);
    body.pack_start(&cosmetic_stat, false, false, 0);
    body.pack_start(&tracking_stat, false, false, 0);
    body.pack_start(&cookie_stat, false, false, 0);
    body.pack_start(&brake_stat, false, false, 0);
    body.pack_start(&separator(), false, false, 0);
    body.pack_start(&network_section, false, false, 0);
    body.pack_start(&dns_stat, false, false, 0);
    body.pack_start(&proxy_stat, false, false, 0);
    body.pack_start(&afp_stat, false, false, 0);
    body.pack_start(&separator(), false, false, 0);
    body.pack_start(&filter_section, false, false, 0);
    body.pack_start(&rules_stat, false, false, 0);
    body.pack_start(&separator(), false, false, 0);
    body.pack_start(&zapper, false, false, 0);
    body.pack_start(&clear_cookies, false, false, 0);
    body.pack_start(&reset_perms, false, false, 0);
    body.pack_start(&separator(), false, false, 0);
    body.pack_start(&settings, false, false, 0);
    popover.add(&body);

    // Kaydırıcı `set_active` ile yazılırken "state-set"in kullanıcı
    // tıklaması sanılmaması için kısa süreliğine kaldırılan bayrak.
    let syncing = Rc::new(Cell::new(false));

    // Panelin anlık host'u: düğme tıklamaları bu adı kullanır, `refresh` her
    // açılışta tazeler.
    let current_host = Rc::new(RefCell::new(String::new()));

    let refresh = {
        let syncing = syncing.clone();
        let current_host = current_host.clone();
        let perm_stat = perm_stat.clone();
        let clear_cookies = clear_cookies.clone();
        let reset_perms = reset_perms.clone();
        let host = host.clone();
        let site_switch = site_switch.clone();
        let page_stat = page_stat.clone();
        let total_stat = total_stat.clone();
        let https_stat = https_stat.clone();
        let cosmetic_stat = cosmetic_stat.clone();
        let tracking_stat = tracking_stat.clone();
        let cookie_stat = cookie_stat.clone();
        let brake_stat = brake_stat.clone();
        let dns_stat = dns_stat.clone();
        let proxy_stat = proxy_stat.clone();
        let afp_stat = afp_stat.clone();
        let rules_stat = rules_stat.clone();
        let zapper = zapper.clone();
        move || {
            let info = app::current_shield_info();
            host.set_text(if info.host.is_empty() {
                "Yerel sayfa"
            } else {
                info.host.as_str()
            });

            // `set_active` ve `set_state` birlikte yazılır: ilki
            // animasyonu başlatır, ikincisi topuzu mantıksal konuma oturtur.
            // Yalnızca `set_active` yazıldığında hızlı sekme geçişinde topuz
            // yarım kalıyor ve anahtar gerçek durumu yanlış gösteriyordu.
            syncing.set(true);
            site_switch.set_active(info.site_enabled);
            site_switch.set_state(info.site_enabled);
            site_switch.set_sensitive(!info.host.is_empty() && info.global_enabled);
            syncing.set(false);

            page_stat.set_text(&format!("Bu sayfada engellenen: {}", info.page_blocked));
            total_stat.set_text(&format!("Oturum toplamı: {}", info.total_blocked));
            https_stat.set_text(if info.https_first {
                "HTTPS-First: Etkin"
            } else {
                "HTTPS-First: Kapalı"
            });
            cosmetic_stat.set_text(if info.cosmetic_filtering {
                "Kozmetik filtre: Etkin"
            } else {
                "Kozmetik filtre: Kapalı"
            });
            tracking_stat.set_text(if info.strip_tracking_params {
                "Takip temizleme: Etkin"
            } else {
                "Takip temizleme: Kapalı"
            });
            cookie_stat.set_text(if info.block_third_party_cookies {
                "3. taraf çerez: Engelli"
            } else {
                "3. taraf çerez: Serbest"
            });
            brake_stat.set_text(
                match (info.block_remote_fonts, info.block_third_party_media) {
                    (true, true) => "İçerik freni: Font+Medya",
                    (true, false) => "İçerik freni: Font",
                    (false, true) => "İçerik freni: Medya",
                    (false, false) => "İçerik freni: Kapalı",
                },
            );
            // Ağ satırları: DNS modu, tünel ve parmak izi koruması ayarlar
            // penceresiyle aynı kaynaktan gelir; iki ekran çelişmez.
            dns_stat.set_text(&format!("DNS: {}", info.dns_label));
            proxy_stat.set_text(&format!("VPN / Proxy: {}", info.proxy_label));
            afp_stat.set_text(if info.anti_fingerprint {
                "Parmak izi koruması: Etkin"
            } else {
                "Parmak izi koruması: Kapalı"
            });
            rules_stat.set_text(&format!("Aktif filtre kuralı: {}", info.rule_count));
            perm_stat.set_text(&if info.permissions.is_empty() {
                "Site izinleri: Varsayılan".to_owned()
            } else {
                let liste = info
                    .permissions
                    .iter()
                    .map(|izin| {
                        format!(
                            "{} ({})",
                            izin.permission.label_tr(),
                            izin.decision.label_tr()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("Site izinleri: {liste}")
            });
            // Düğme etiketleri her açılışta tazelenir: önceki temizliğin
            // "temizlendi" yazısı kalıcı olmamalı.
            clear_cookies.set_label("Bu sitenin çerezlerini temizle");
            clear_cookies.set_sensitive(!info.host.is_empty());
            reset_perms.set_sensitive(!info.permissions.is_empty());
            // Öğe gizleyici yalnızca gerçek bir sitede ve kalkan açıkken
            // anlamlıdır: yerel sayfada kaydedilecek site kuralı yok.
            zapper.set_sensitive(!info.host.is_empty() && info.site_enabled && info.global_enabled);
            *current_host.borrow_mut() = info.host.clone();
        }
    };

    let popover_ref = popover.clone();
    let refresh_click = refresh.clone();
    shield_button.connect_clicked(move |_| {
        refresh_click();
        popover_ref.show_all();
        popover_ref.popup();
    });

    // "state-set" kullanılıyor: `toggle_site_shield` sonrası durum yeniden
    // `current_shield_info`dan okunur. `Stop` döndürülüyor ki GTK kendi
    // animasyonuyla topuzu ikinci kez (ve ters yönde) oynatmasın; görsel
    // durum `refresh` içindeki `set_state` yazımından gelir.
    let refresh_switch = refresh.clone();
    site_switch.connect_state_set(move |_, _state| {
        if syncing.get() {
            return gtk::glib::Propagation::Proceed;
        }
        app::toggle_site_shield();
        refresh_switch();
        gtk::glib::Propagation::Stop
    });

    // Öğe gizleyici: panel kapanır, sayfada seçim katmanı açılır.
    let popover_zapper = popover.clone();
    zapper.connect_clicked(move |_| {
        popover_zapper.popdown();
        app::start_element_zapper();
    });

    let popover_settings = popover.clone();
    settings.connect_clicked(move |_| {
        popover_settings.popdown();
        app::open_settings();
    });

    // Çerez düğmesi: temizliği yapar ve sonucu etiketle bildirir. Etiket bir
    // sonraki panel açılışında `refresh` tarafından eski hâline döner.
    let cookie_host = current_host.clone();
    clear_cookies.connect_clicked(move |button| {
        let host = cookie_host.borrow().clone();
        if app::clear_site_cookies(&host) {
            button.set_label("Çerezler temizlendi");
        }
    });

    // İzin düğmesi: sitenin kararlarını siler, panel kendini tazeler. Kayıt
    // silinince düğme yine etkisizleşir.
    let perm_host = current_host.clone();
    let refresh_perms = refresh.clone();
    reset_perms.connect_clicked(move |_| {
        let host = perm_host.borrow().clone();
        app::clear_site_permissions(&host);
        refresh_perms();
    });
}

/// Hakkında penceresi.
fn show_about(parent: &gtk::Window) {
    let dialog = gtk::AboutDialog::new();
    dialog.set_program_name(WINDOW_TITLE);
    dialog.set_version(Some(env!("CARGO_PKG_VERSION")));
    dialog.set_comments(Some("Chromium (CEF 158) motoru"));
    dialog.set_license_type(gtk::License::MitX11);
    dialog.set_authors(&["Rustium contributors"]);
    if let Some(logo) = app_logo_pixbuf(96) {
        dialog.set_logo(Some(&logo));
    } else {
        dialog.set_logo_icon_name(Some("web-browser"));
    }
    dialog.set_transient_for(Some(parent));
    dialog.set_modal(true);
    dialog.set_destroy_with_parent(true);
    dialog.connect_response(|dialog, _| dialog.close());
    dialog.present();
}

/// Sekme bağlam menüsü (sağ tık).
///
/// Menü her açılışta yeniden kurulur; etiketler ve etkinlik, sekmenin anlık
/// durumundan (`app::tab_context_info`) türetilir. Menüyü GTK gösterim
/// boyunca elinde tutar (grab bir referans alır), bu yüzden yerel değişken
/// yeterlidir.
fn show_tab_menu(tab_id: u64, event: &gtk::gdk::Event) {
    // (sabitlendi, sessiz, uyutuldu, etkin) — sekme yoksa menü açma.
    let Some((pinned, muted, suspended, is_active)) = app::tab_context_info(tab_id) else {
        return;
    };

    let menu = gtk::Menu::new();

    let pin_item = gtk::MenuItem::with_label(if pinned {
        "Sabitlemeyi kaldır"
    } else {
        "Sekmeyi sabitle"
    });
    pin_item.connect_activate(move |_| app::toggle_pin_tab(tab_id));
    menu.append(&pin_item);

    let mute_item = gtk::MenuItem::with_label(if muted { "Sesi aç" } else { "Sekmeyi sustur" });
    mute_item.connect_activate(move |_| app::toggle_mute_tab(tab_id));
    menu.append(&mute_item);

    // Sabitlenmiş sekme uyutulmaz; etkin sekme de elle uyutulmaz
    // (görünürken boşaltmak ekranı boşaltırdı).
    let sleep_item = gtk::MenuItem::with_label("Sekmeyi uyut");
    sleep_item.set_sensitive(!pinned && !suspended && !is_active);
    sleep_item.connect_activate(move |_| app::suspend_tab_manual(tab_id));
    menu.append(&sleep_item);

    let close_item = gtk::MenuItem::with_label("Sekmeyi kapat");
    close_item.set_sensitive(!pinned);
    close_item.connect_activate(move |_| app::close_tab(tab_id));
    menu.append(&close_item);

    menu.show_all();
    menu.popup_at_pointer(Some(event));
}

impl Ui {
    pub fn new() -> Self {
        if let Some(default_icon) = app_logo_pixbuf(128) {
            gtk::Window::set_default_icon(&default_icon);
        }
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_title(WINDOW_TITLE);
        if let Some(win_icon) = app_logo_pixbuf(128) {
            window.set_icon(Some(&win_icon));
        }
        window.set_default_size(1280, 860);

        // --- sekme şeridi (pencere başlığı çubuğunun içinde) ---------------
        let tab_strip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tab_strip.style_context().add_class("chrome-tabs");

        let new_tab = text_button("+", "Yeni sekme (Ctrl+T)");
        new_tab.style_context().add_class("chrome-newtab");
        set_pointer_cursor(&new_tab);
        // Sekmelerin hemen sağında dursun: pack_start + sekmeler 0'a eklenir.
        tab_strip.pack_start(&new_tab, false, false, 0);

        let header = gtk::HeaderBar::new();
        header.set_show_close_button(true);
        // Chrome'da sekmeler sol üstten başlar; custom_title ortalar.
        tab_strip.set_hexpand(true);
        header.pack_start(&tab_strip);
        // HeaderBar ortalanmış pencere başlığını göstermesin (Chrome'da yok).
        let no_title = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        header.set_custom_title(Some(&no_title));
        window.set_titlebar(Some(&header));

        // --- araç çubuğu ---------------------------------------------------
        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        toolbar.style_context().add_class("chrome-toolbar");

        let back = text_button("←", "Geri");
        let forward = text_button("→", "İleri");
        let reload = text_button("↻", "Yenile");
        // Gezinme geçmişi belli olana kadar ikisi de pasif (Chrome davranışı).
        back.set_sensitive(false);
        forward.set_sensitive(false);

        let url_entry = gtk::Entry::new();
        url_entry.style_context().add_class("chrome-url");
        url_entry.set_placeholder_text(Some("Ara veya adres yaz"));
        url_entry.set_hexpand(true);

        // Omnibox: solda güvenlik ikonu, sağda yer imi yıldızı.
        let url_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        url_box.style_context().add_class("url-box");
        // Kilit ikonu yalnızca bilgi verir, tıklanabilir değildir: el
        // imleci listesine bilinçli olarak alınmadı.
        let lock = gtk::Image::from_icon_name(Some("channel-secure-symbolic"), gtk::IconSize::Menu);
        let star = gtk::Button::new();
        star.set_image(Some(&gtk::Image::from_icon_name(
            Some("non-starred-symbolic"),
            gtk::IconSize::Menu,
        )));
        star.set_relief(gtk::ReliefStyle::None);
        star.set_tooltip_text(Some("Bu sayfayı yer imlerine ekle (Ctrl+D)"));
        star.style_context().add_class("url-star");

        url_box.pack_start(&lock, false, false, 0);
        url_box.pack_start(&url_entry, true, true, 0);
        url_box.pack_end(&star, false, false, 0);

        let focus_box = url_box.clone();
        url_entry.connect_focus_in_event(move |_, _| {
            focus_box.style_context().add_class("focused");
            gtk::glib::Propagation::Proceed
        });
        let blur_box = url_box.clone();
        url_entry.connect_focus_out_event(move |_, _| {
            blur_box.style_context().remove_class("focused");
            gtk::glib::Propagation::Proceed
        });

        let menu_button = text_button("⋮", "Menü");
        menu_button.style_context().add_class("menu-dots");

        // Kalkan: menü noktalarının hemen solunda, engellenen sayısıyla.
        let shield_button = gtk::Button::new();
        shield_button.set_relief(gtk::ReliefStyle::None);
        shield_button.style_context().add_class("shield-btn");
        shield_button.set_tooltip_text(Some("Rustium Kalkanı"));

        let shield_icon =
            gtk::Image::from_icon_name(Some("security-high-symbolic"), gtk::IconSize::Menu);
        let shield_count = gtk::Label::new(None);
        shield_count.style_context().add_class("shield-count");
        // Sayaç sıfırken hiç görünmemeli: `no_show_all` olmadan
        // `show_all()` boş etiketli hapı gösterip düğmeyi sağa itiyordu.
        shield_count.set_no_show_all(true);
        shield_count.set_visible(false);

        let shield_box = gtk::Box::new(gtk::Orientation::Horizontal, 3);
        shield_box.pack_start(&shield_icon, false, false, 0);
        shield_box.pack_start(&shield_count, false, false, 0);
        shield_button.add(&shield_box);

        toolbar.pack_start(&back, false, false, 0);
        toolbar.pack_start(&forward, false, false, 0);
        toolbar.pack_start(&reload, false, false, 0);
        toolbar.pack_start(&url_box, true, true, 8);
        toolbar.pack_end(&menu_button, false, false, 0);
        toolbar.pack_end(&shield_button, false, false, 2);

        // Araç çubuğundaki her tıklanabilir öğe el imleci göstersin.
        for button in [
            &back,
            &forward,
            &reload,
            &star,
            &shield_button,
            &menu_button,
        ] {
            set_pointer_cursor(button);
        }

        // --- içerik --------------------------------------------------------
        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::None);
        stack.style_context().add_class("chrome-view");
        stack.set_hexpand(true);
        stack.set_vexpand(true);

        // --- sağ yan panel (geçmiş / yer imleri) ---------------------------
        // Panel içerikle yan yana durur: açılınca görünüm alanı daralır,
        // kapanınca sıfır genişlik bırakır. CEF tarafında pencere yok,
        // OSR karesi DrawingArea'ya çizildiği için üstte kalmaz.
        let panel = gtk::Revealer::new();
        panel.set_vexpand(true);
        let panel_view = Panel::new(&panel);

        // Yıldız aç/kapa: kayıtlıysa kaldırır, değilse ekler.
        let star_button = star.clone();
        let star_panel = panel_view.clone();
        star.connect_clicked(move |_| {
            let Some((url, title)) = app::current_page() else {
                return;
            };
            if app::is_bookmarked(&url) {
                app::remove_bookmark(&url);
            } else {
                app::add_bookmark(&url, &title);
            }
            update_star_button(&star_button, app::is_bookmarked(&url));
            star_panel.refresh();
        });

        // Panel içeriğin üzerine biner (yan yana koyunca GtkRevealer
        // kapalıyken bile genişlik istiyor ve OSR görünümü yarıya iniyordu).
        let body = gtk::Overlay::new();
        body.add(&stack);
        panel.set_halign(gtk::Align::End);
        panel.set_valign(gtk::Align::Fill);
        body.add_overlay(&panel);

        // --- sayfada ara çubuğu (Ctrl+F) -----------------------------------
        // İçeriğin sağ üstüne biner; revealer kapalıyken sıfır yer kaplar,
        // açılınca Chrome'daki gibi yukarıdan aşağı kayar.
        let find_bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        find_bar.style_context().add_class("find-bar");

        let find_entry = gtk::Entry::new();
        find_entry.set_placeholder_text(Some("Sayfada ara..."));
        find_entry.set_width_chars(20);

        let find_count = gtk::Label::new(None);
        find_count.style_context().add_class("find-count");

        let find_prev = text_button("↑", "Önceki eşleşme (Shift+Enter)");
        let find_next = text_button("↓", "Sonraki eşleşme (Enter)");
        let find_close = text_button("×", "Aramayı kapat (Esc)");
        for button in [&find_prev, &find_next, &find_close] {
            set_pointer_cursor(button);
        }

        find_bar.pack_start(&find_entry, false, false, 0);
        find_bar.pack_start(&find_count, false, false, 0);
        find_bar.pack_start(&find_prev, false, false, 0);
        find_bar.pack_start(&find_next, false, false, 0);
        find_bar.pack_end(&find_close, false, false, 0);

        // Yazarken vurgular; alan boşalınca arama biter.
        find_entry.connect_changed(|entry| {
            let text = entry.text().to_string();
            if text.is_empty() {
                app::stop_find();
            } else {
                app::find_in_page(&text, true, false);
            }
        });
        // Enter: sonraki eşleşmeye geç.
        find_entry.connect_activate(|entry| {
            let text = entry.text().to_string();
            if !text.is_empty() {
                app::find_in_page(&text, true, true);
            }
        });

        let prev_entry = find_entry.clone();
        find_prev.connect_clicked(move |_| {
            let text = prev_entry.text().to_string();
            if !text.is_empty() {
                app::find_in_page(&text, false, true);
            }
        });

        let next_entry = find_entry.clone();
        find_next.connect_clicked(move |_| {
            let text = next_entry.text().to_string();
            if !text.is_empty() {
                app::find_in_page(&text, true, true);
            }
        });

        find_close.connect_clicked(|_| {
            let _ = app::close_find_bar();
        });

        let find_revealer = gtk::Revealer::new();
        find_revealer.set_transition_type(gtk::RevealerTransitionType::SlideDown);
        find_revealer.set_halign(gtk::Align::End);
        find_revealer.set_valign(gtk::Align::Start);
        find_revealer.add(&find_bar);
        find_revealer.set_reveal_child(false);
        body.add_overlay(&find_revealer);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.pack_start(&toolbar, false, false, 0);
        content.pack_start(&body, true, true, 0);
        window.add(&content);

        let ui = Self {
            window,
            tab_strip,
            stack,
            url_entry,
            lock,
            back,
            forward,
            reload,
            star,
            menu_button,
            shield_button,
            shield_icon,
            shield_count,
            panel,
            panel_view: panel_view.clone(),
            find_revealer,
            find_entry,
            find_count,
            tabs: Vec::new(),
            active: None,
            next_id: 1,
        };

        wire_menu(&ui.menu_button, &panel_view, &ui.star, &ui.window);
        wire_shield(&ui.shield_button);
        ui.panel.set_reveal_child(false);

        let w = ui.window.clone();
        ui.window
            .connect_destroy(move |_| app::on_window_destroy(&w));
        new_tab.connect_clicked(|_| app::new_tab(None));

        ui
    }

    pub fn add_tab(&mut self, url: &str) -> u64 {
        let id = self.next_id;
        self.next_id += 1;

        let area = gtk::DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_can_focus(true);
        area.add_events(
            gtk::gdk::EventMask::BUTTON_PRESS_MASK
                | gtk::gdk::EventMask::BUTTON_RELEASE_MASK
                | gtk::gdk::EventMask::POINTER_MOTION_MASK
                | gtk::gdk::EventMask::SCROLL_MASK,
        );

        let draw_id = id;
        area.connect_draw(move |_, cr| app::draw_tab(draw_id, cr));
        let move_id = id;
        area.connect_motion_notify_event(move |area, ev| {
            let (x, y) = ev.position();
            app::mouse_event(move_id, x as i32, y as i32, app::MouseKind::Move);
            let _ = area;
            gtk::glib::Propagation::Proceed
        });
        let press_id = id;
        area.connect_button_press_event(move |area, ev| {
            area.grab_focus();
            let (x, y) = ev.position();
            if let Some(button) = map_button(ev.button()) {
                app::mouse_event(press_id, x as i32, y as i32, app::MouseKind::Down(button));
            }
            gtk::glib::Propagation::Proceed
        });
        let release_id = id;
        area.connect_button_release_event(move |_, ev| {
            let (x, y) = ev.position();
            if let Some(button) = map_button(ev.button()) {
                app::mouse_event(release_id, x as i32, y as i32, app::MouseKind::Up(button));
            }
            gtk::glib::Propagation::Proceed
        });
        let scroll_id = id;
        area.connect_scroll_event(move |_, ev| {
            let (x, y) = ev.position();
            let (dx, dy) = match ev.direction() {
                gtk::gdk::ScrollDirection::Up => (0, -1),
                gtk::gdk::ScrollDirection::Down => (0, 1),
                gtk::gdk::ScrollDirection::Left => (-1, 0),
                gtk::gdk::ScrollDirection::Right => (1, 0),
                _ => (0, 0),
            };
            app::wheel_event(scroll_id, x as i32, y as i32, dx, dy);
            gtk::glib::Propagation::Proceed
        });
        area.connect_size_allocate(|_, alloc| app::set_view_size(alloc.width(), alloc.height()));
        let key_id = id;
        area.connect_key_press_event(move |area, ev| {
            area.grab_focus();
            app::key_event(key_id, ev, true);
            gtk::glib::Propagation::Proceed
        });
        let key_up_id = id;
        area.connect_key_release_event(move |_, ev| {
            app::key_event(key_up_id, ev, false);
            gtk::glib::Propagation::Proceed
        });
        let name = format!("tab-{id}");
        self.stack.add_named(&area, name.as_str());
        // Pencere görünürken eklenen widget'lar kendiliğinden gösterilmez;
        // gösterilmezse GtkStack sayfayı 1x1 yerleştirir.
        area.show();

        // Sekme: tıklanabilir kutu + başlık + kapat düğmesi.
        let tab_box = gtk::EventBox::new();
        tab_box.set_visible_window(true);
        tab_box.style_context().add_class("chrome-tab");
        // Sekme ve kapatma düğmesi Chrome'daki gibi el imleci göstersin.
        set_pointer_cursor(&tab_box);

        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let favicon = gtk::Label::new(Some("R"));
        favicon.style_context().add_class("tab-favicon");
        favicon.set_size_request(16, 16);
        favicon.set_xalign(0.5);
        favicon.set_yalign(0.5);
        update_favicon(&favicon, url);

        let label = gtk::Label::new(Some("Yeni sekme"));
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label.set_width_chars(20);
        label.set_max_width_chars(20);
        label.set_xalign(0.0);

        let close = gtk::Button::new();
        close.set_image(Some(&gtk::Image::from_icon_name(
            Some("window-close-symbolic"),
            gtk::IconSize::Menu,
        )));
        close.set_relief(gtk::ReliefStyle::None);
        close.style_context().add_class("tab-close");
        close.set_tooltip_text(Some("Sekmeyi kapat"));
        set_pointer_cursor(&close);

        row.pack_start(&favicon, false, false, 0);
        row.pack_start(&label, true, true, 0);
        row.pack_end(&close, false, false, 0);
        tab_box.add(&row);
        tab_box.show_all();
        self.tab_strip.pack_start(&tab_box, false, false, 0);
        self.tab_strip.reorder_child(&tab_box, 0);

        self.tabs.push(TabView {
            id,
            url: url.to_owned(),
            title: String::from("Yeni sekme"),
            area,
            tab_box: tab_box.clone(),
            label,
            favicon,
            close_button: close.clone(),
            last_active: Instant::now(),
            suspended: false,
            pinned: false,
            muted: false,
            playing_media: false,
            form_dirty: false,
            scroll_pos: (0, 0),
            blocked_count: Cell::new(0),
        });

        // Chrome'daki fare eşlemesi: sol tık etkinleştirir, orta tık kapatır,
        // sağ tık sekme bağlam menüsünü açar.
        let tab_id = id;
        tab_box.connect_button_press_event(move |_, event| match event.button() {
            1 => {
                app::activate_tab(tab_id);
                gtk::glib::Propagation::Proceed
            }
            2 => {
                app::close_tab_if_unpinned(tab_id);
                gtk::glib::Propagation::Stop
            }
            3 => {
                show_tab_menu(tab_id, event);
                gtk::glib::Propagation::Stop
            }
            _ => gtk::glib::Propagation::Proceed,
        });
        let close_id = id;
        close.connect_clicked(move |_| app::close_tab(close_id));

        self.select(id);
        id
    }

    pub fn select(&mut self, id: u64) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        for (i, tab) in self.tabs.iter().enumerate() {
            if i == index {
                tab.tab_box.style_context().add_class("active");
            } else {
                tab.tab_box.style_context().remove_class("active");
            }
        }
        self.stack.set_visible_child_name(&format!("tab-{id}"));
        self.active = Some(id);
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.last_active = Instant::now();
        }
        self.sync_toolbar();
    }

    pub fn sync_toolbar(&mut self) {
        if let Some(tab) = self.active_tab() {
            // Yeni sekme sayfası yerel dosya; adres çubuğunda yol gösterme.
            let url = if tab.url.contains("/rastium/newtab.html") {
                String::new()
            } else {
                tab.url.clone()
            };
            if self.url_entry.text().as_str() != url {
                self.url_entry.set_text(&url);
                style_url(&self.url_entry, &url);
            }
            // Kilit ikonu protokole göre: HTTPS yeşil, HTTP uyarılı, yerel nötr.
            let lock_ctx = self.lock.style_context();
            if url.starts_with("https://") {
                self.lock
                    .set_from_icon_name(Some("channel-secure-symbolic"), gtk::IconSize::Menu);
                lock_ctx.add_class("url-lock-secure");
                lock_ctx.remove_class("url-lock-insecure");
                self.lock.set_tooltip_text(Some("HTTPS bağlantısı güvenli"));
            } else if url.starts_with("http://") {
                self.lock
                    .set_from_icon_name(Some("channel-insecure-symbolic"), gtk::IconSize::Menu);
                lock_ctx.add_class("url-lock-insecure");
                lock_ctx.remove_class("url-lock-secure");
                self.lock
                    .set_tooltip_text(Some("Güvenli olmayan HTTP bağlantısı"));
            } else {
                self.lock
                    .set_from_icon_name(Some("channel-secure-symbolic"), gtk::IconSize::Menu);
                lock_ctx.remove_class("url-lock-secure");
                lock_ctx.remove_class("url-lock-insecure");
                self.lock.set_tooltip_text(Some("Yerel sayfa"));
            }
            // Yıldız yalnızca gerçek bir adreste anlamlı.
            let bookmarked = !url.is_empty() && app::is_bookmarked(&url);
            update_star_button(&self.star, bookmarked);
            self.star.set_sensitive(!url.is_empty());
            // ÖNEMLİ: bu çağrı `STATE` ödünç alınmışken gelir. Burada yalnızca
            // `STATE`e dokunmayan `is_shield_enabled_for_url` sorulabilir;
            // `current_shield_info` RefCell paniğine yol açar.
            //
            // Rozet, etkin sekmenin son bilinen sayacıyla birlikte yazılır:
            // sekmeler arasında geçerken ikon, hap ve ipucu anında o sekmeye
            // döner; sayaç başka sekmenin değerinde takılı kalmaz.
            let shield_on = app::is_shield_enabled_for_url(&url);
            let blocked = tab.blocked_count.get();
            self.set_shield_state(shield_on, blocked);
        }
    }

    /// Kalkan düğmesinin görünümünü site ve küresel duruma göre tazeler.
    ///
    /// Sayaç etkin sekmenin `blocked_count` hücresine yazılır: `sync_toolbar`
    /// sekme değişiminde rozeti bu değerle yeniden kurar, böylece geçilen
    /// sekmenin sayacı kaybolmaz ya da önceki sekmenin sayacı takılı kalmaz.
    pub fn set_shield_state(&self, enabled: bool, blocked: u64) {
        if let Some(tab) = self.active_tab() {
            tab.blocked_count.set(blocked);
        }

        let icon = if enabled {
            "security-high-symbolic"
        } else {
            "security-low-symbolic"
        };
        self.shield_icon
            .set_from_icon_name(Some(icon), gtk::IconSize::Menu);

        let ctx = self.shield_button.style_context();
        if enabled {
            ctx.remove_class("shield-off");
        } else {
            ctx.add_class("shield-off");
        }

        // Hap yalnızca gerçekten bir şey engellendiğinde görünür: sıfırda
        // yeri de kaplamaz (`no_show_all` ile `show_all` dışında tutulur).
        if blocked == 0 {
            self.shield_count.set_text("");
            self.shield_count.set_visible(false);
        } else {
            self.shield_count.set_text(&blocked.to_string());
            self.shield_count.set_visible(true);
        }

        let tooltip = if enabled {
            format!("Rustium Kalkanı: Etkin ({blocked} engellendi)")
        } else {
            "Rustium Kalkanı: Bu sitede kapalı".to_owned()
        };
        self.shield_button.set_tooltip_text(Some(&tooltip));
    }

    /// Sayfada ara çubuğunu açar ve odağı arama alanına verir.
    pub fn open_find_bar(&self) {
        self.find_revealer.set_reveal_child(true);
        self.find_entry.grab_focus();
        // Eski metni seç: yazmaya başlayınca kendiliğinden silinsin.
        self.find_entry.select_region(0, -1);
    }

    /// Ara çubuğunu kapatır; çubuk açıksa `true` döner.
    pub fn close_find_bar(&self) -> bool {
        if self.find_revealer.reveals_child() {
            self.find_revealer.set_reveal_child(false);
            self.find_count.set_text("");
            true
        } else {
            false
        }
    }

    /// Sayaç metnini tazeler: "etkin/toplam".
    pub fn set_find_result(&self, active: i32, count: i32) {
        if count > 0 {
            self.find_count.set_text(&format!("{active}/{count}"));
        } else if !self.find_entry.text().is_empty() {
            self.find_count.set_text("0/0");
        } else {
            self.find_count.set_text("");
        }
    }

    /// Geri/ileri düğmelerinin etkinliğini tarayıcının geçmişine göre ayarlar.
    pub fn set_nav_state(&self, can_back: bool, can_forward: bool) {
        self.back.set_sensitive(can_back);
        self.forward.set_sensitive(can_forward);
    }

    pub fn active_tab(&self) -> Option<&TabView> {
        let id = self.active?;
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn tab_mut(&mut self, id: u64) -> Option<&mut TabView> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn set_title(&mut self, id: u64, title: &str) {
        if let Some(tab) = self.tab_mut(id) {
            tab.title = title.to_owned();
            tab.label.set_text(title);
            if self.active == Some(id) {
                self.window.set_title(&format!("{title} — {WINDOW_TITLE}"));
            }
        }
    }

    pub fn set_url(&mut self, id: u64, url: &str) {
        if let Some(tab) = self.tab_mut(id) {
            tab.url = url.to_owned();
            update_favicon(&tab.favicon, url);
        }
        if self.active == Some(id) {
            self.sync_toolbar();
        }
    }

    /// Sekme kutusundaki durum sınıfını açar/kapatır.
    fn toggle_tab_class(tab_box: &gtk::EventBox, class: &str, active: bool) {
        let ctx = tab_box.style_context();
        if active {
            ctx.add_class(class);
        } else {
            ctx.remove_class(class);
        }
    }

    /// Uyutma durumunu yansıtır: soluk/italik görünüm ve ipucu metni.
    pub fn set_tab_suspended(&mut self, id: u64, suspended: bool) {
        let Some(tab) = self.tab_mut(id) else {
            return;
        };
        tab.suspended = suspended;
        Self::toggle_tab_class(&tab.tab_box, "suspended", suspended);
        let tooltip = if suspended {
            "Uyutuldu — tıklayınca yeniden yüklenir"
        } else {
            tab.title.as_str()
        };
        tab.tab_box.set_tooltip_text(Some(tooltip));
    }

    /// Sabitler ya da sabitlemeyi kaldırır.
    ///
    /// Sabit sekmede kapat düğmesi gizlenir ve sekme şeridin soluna taşınır.
    pub fn set_tab_pinned(&mut self, id: u64, pinned: bool) {
        let Some(tab) = self.tab_mut(id) else {
            return;
        };
        tab.pinned = pinned;
        Self::toggle_tab_class(&tab.tab_box, "pinned", pinned);
        tab.close_button.set_visible(!pinned);
        self.reorder_pinned_tabs();
    }

    /// Sekmenin sesini kısar/açar (yalnızca görsel gösterge).
    pub fn set_tab_muted(&mut self, id: u64, muted: bool) {
        let Some(tab) = self.tab_mut(id) else {
            return;
        };
        tab.muted = muted;
        Self::toggle_tab_class(&tab.tab_box, "muted", muted);
    }

    /// Sekmede ses/video oynatıldığını gösterir.
    pub fn set_tab_media(&mut self, id: u64, playing: bool) {
        let Some(tab) = self.tab_mut(id) else {
            return;
        };
        tab.playing_media = playing;
        Self::toggle_tab_class(&tab.tab_box, "playing", playing);
    }

    /// Sabit sekmeleri şeridin soluna alır.
    ///
    /// İki grubun da kendi iç sırası korunur. Sekmeler şeritte 0..n-1
    /// aralığındadır; "yeni sekme" düğmesi hepsinin sağında durur.
    fn reorder_pinned_tabs(&self) {
        let mut pinned: Vec<gtk::EventBox> = Vec::new();
        let mut rest: Vec<gtk::EventBox> = Vec::new();
        for widget in self.tab_strip.children() {
            let Ok(tab_box) = widget.downcast::<gtk::EventBox>() else {
                continue;
            };
            let Some(tab) = self.tabs.iter().find(|t| t.tab_box == tab_box) else {
                continue;
            };
            if tab.pinned {
                pinned.push(tab_box);
            } else {
                rest.push(tab_box);
            }
        }
        pinned.extend(rest);
        for (index, tab_box) in pinned.iter().enumerate() {
            self.tab_strip.reorder_child(tab_box, index as i32);
        }
    }

    pub fn remove_tab(&mut self, id: u64) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let tab = self.tabs.remove(index);
        self.stack.remove(&tab.area);
        self.tab_strip.remove(&tab.tab_box);
        if self.active == Some(id) {
            let next = self.tabs.get(index.saturating_sub(1)).map(|t| t.id);
            self.active = None;
            if let Some(next) = next {
                self.select(next);
            } else {
                self.url_entry.set_text("");
                self.window.set_title(WINDOW_TITLE);
            }
        }
    }
}
