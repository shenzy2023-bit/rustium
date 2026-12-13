//! Ayar penceresi: kullanıcı ayarlarını düzenleyen modal GTK3 diyaloğu.
//!
//! Pencere, `rastium_core::Settings`in bir kopyasından doldurulur. "Kaydet"
//! yalnızca yeni bir `Settings` üretir; diske yazmak ve CEF anahtarlarını
//! tazelemek çağıran tarafın (menü/işleyici) sorumluluğundadır.
//!
//! Önbellek boyutları (`disk_cache_size_mb`, `media_cache_size_mb`) bu
//! pencerede düzenlenmez; kaydederken mevcut değerleri korunur. Çerez
//! deposunu boşaltan düğme de bir ayar değildir: basıldığı anda çalışır ve
//! "Kaydet" beklemez.

use gtk::prelude::*;

use rastium_core::Settings;

/// Ayarlar penceresini açar.
///
/// `on_save` yalnızca "Kaydet"e basıldığında, yeni ayarlarla bir kez çağrılır.
pub fn show(parent: &gtk::Window, current: &Settings, on_save: impl Fn(Settings) + 'static) {
    let dialog = gtk::Dialog::with_buttons(
        Some("Ayarlar — Rustium"),
        Some(parent),
        gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT,
        &[
            ("İptal", gtk::ResponseType::Cancel),
            ("Kaydet", gtk::ResponseType::Accept),
        ],
    );
    dialog.set_transient_for(Some(parent));
    dialog.set_modal(true);
    dialog.set_default_size(480, 520);
    dialog.set_default_response(gtk::ResponseType::Accept);
    dialog.style_context().add_class("settings-dialog");

    // --- form alanları ---------------------------------------------------
    // 0 değeri "sınırsız"/"varsayılan" demektir; alanlar öyle doldurulur.
    let homepage = entry(&current.homepage);
    let search_engine = entry(&current.search_engine);
    let adblock = check(current.adblock);
    let cosmetic_filtering = check(current.cosmetic_filtering);
    let https_first = check(current.https_first);
    let strip_tracking_params = check(current.strip_tracking_params);
    let block_third_party_cookies = check(current.block_third_party_cookies);
    let webrtc_ip_protection = check(current.webrtc_ip_protection);
    let block_autoplay = check(current.block_autoplay);
    let block_remote_fonts = check(current.block_remote_fonts);
    let block_third_party_media = check(current.block_third_party_media);
    let suspend_idle_secs = spin(30.0, 86400.0, 30.0, current.suspend_idle_secs as f64);
    let suspend_max_live = spin(1.0, 50.0, 1.0, current.suspend_max_live as f64);
    let memory_budget_mb = spin(0.0, 32768.0, 64.0, option_u64(current.memory_budget_mb));
    let renderer_process_limit = spin(0.0, 32.0, 1.0, option_usize(current.renderer_process_limit));
    let v8_optimize_for_size = check(current.v8_optimize_for_size);
    let v8_max_old_space_mb = spin(0.0, 4096.0, 32.0, option_u64(current.v8_max_old_space_mb));
    let aggressive_background_trim = check(current.aggressive_background_trim);
    let in_process_gpu = check(current.in_process_gpu);
    let process_per_site = check(current.process_per_site);
    let never_suspend_domains = entry(&current.never_suspend_domains.join(", "));
    // Çerez temizliği bir ayar değil, tek seferlik bir bakım eylemidir; bu
    // yüzden "Kaydet"i beklemez, basıldığı anda uygulanır.
    let clear_cookies = gtk::Button::with_label("Tüm çerezleri temizle");
    clear_cookies.set_halign(gtk::Align::Start);
    clear_cookies.connect_clicked(|button| {
        if crate::app::clear_all_cookies() {
            button.set_label("Tüm çerezler temizlendi");
        }
    });

    // --- yerleşim --------------------------------------------------------
    let grid = gtk::Grid::new();
    grid.set_row_spacing(10);
    grid.set_column_spacing(16);
    grid.set_margin_top(16);
    grid.set_margin_bottom(16);
    grid.set_margin_start(16);
    grid.set_margin_end(16);
    grid.set_halign(gtk::Align::Fill);
    grid.set_hexpand(true);

    attach(&grid, 0, "Giriş sayfası", &homepage);
    attach(&grid, 1, "Arama motoru", &search_engine);
    attach(&grid, 2, "Reklam ve izleyici engelleme", &adblock);
    attach(&grid, 3, "DOM kozmetik filtreleme", &cosmetic_filtering);
    attach(
        &grid,
        4,
        "HTTPS-First (otomatik şifreli bağlantı)",
        &https_first,
    );
    attach(
        &grid,
        5,
        "URL takip parametrelerini temizle",
        &strip_tracking_params,
    );
    attach(
        &grid,
        6,
        "Üçüncü taraf çerezleri engelle",
        &block_third_party_cookies,
    );
    attach(&grid, 7, "WebRTC yerel IP koruması", &webrtc_ip_protection);
    attach(
        &grid,
        8,
        "Otomatik video/ses oynatmayı engelle (yeniden başlatma gerekir)",
        &block_autoplay,
    );
    attach(
        &grid,
        9,
        "Uzak yazı tiplerini (WebFont) engelle",
        &block_remote_fonts,
    );
    attach(
        &grid,
        10,
        "Üçüncü taraf medya akışlarını engelle",
        &block_third_party_media,
    );
    attach(&grid, 11, "Boşta uyutma süresi (sn)", &suspend_idle_secs);
    attach(&grid, 12, "Maks. canlı sekme", &suspend_max_live);
    attach(
        &grid,
        13,
        "Bellek bütçesi MB (0 = sınırsız)",
        &memory_budget_mb,
    );
    attach(
        &grid,
        14,
        "Renderer süreç sınırı (0 = varsayılan)",
        &renderer_process_limit,
    );
    attach(&grid, 15, "V8 boyut optimizasyonu", &v8_optimize_for_size);
    attach(
        &grid,
        16,
        "V8 yığın sınırı MB (0 = sınırsız)",
        &v8_max_old_space_mb,
    );
    attach(
        &grid,
        17,
        "Arka plan bellek kırpma",
        &aggressive_background_trim,
    );
    attach(
        &grid,
        18,
        "GPU sürecini birleştir (düşük RAM, yeniden başlatma gerekir)",
        &in_process_gpu,
    );
    attach(
        &grid,
        19,
        "Site başına tek işleyici (düşük RAM, yeniden başlatma gerekir)",
        &process_per_site,
    );
    attach(
        &grid,
        20,
        "Asla uyutulmayacak siteler (virgüllü)",
        &never_suspend_domains,
    );
    attach(&grid, 21, "Çerez deposu", &clear_cookies);

    // Küçük pencerede alanlar kırpılmasın diye kaydırılabilir kap.
    let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    scroll.set_hexpand(true);
    scroll.set_vexpand(true);
    scroll.add(&grid);
    dialog.content_area().pack_start(&scroll, true, true, 0);

    if let Some(save) = dialog.widget_for_response(gtk::ResponseType::Accept) {
        save.style_context().add_class("suggested-action");
    }

    // --- kaydetme --------------------------------------------------------
    // Önbellek boyutları pencerede yok: mevcut değerleri aynen taşınır.
    let disk_cache_size_mb = current.disk_cache_size_mb;
    let media_cache_size_mb = current.media_cache_size_mb;
    dialog.connect_response(move |dialog, response| {
        if response == gtk::ResponseType::Accept {
            let updated = Settings {
                homepage: homepage.text().trim().to_owned(),
                search_engine: search_engine.text().trim().to_owned(),
                adblock: adblock.is_active(),
                cosmetic_filtering: cosmetic_filtering.is_active(),
                https_first: https_first.is_active(),
                strip_tracking_params: strip_tracking_params.is_active(),
                block_third_party_cookies: block_third_party_cookies.is_active(),
                webrtc_ip_protection: webrtc_ip_protection.is_active(),
                block_autoplay: block_autoplay.is_active(),
                block_remote_fonts: block_remote_fonts.is_active(),
                block_third_party_media: block_third_party_media.is_active(),
                suspend_idle_secs: spin_value(&suspend_idle_secs),
                suspend_max_live: spin_value(&suspend_max_live) as usize,
                memory_budget_mb: positive(spin_value(&memory_budget_mb)),
                never_suspend_domains: split_domains(never_suspend_domains.text().as_str()),
                renderer_process_limit: positive(spin_value(&renderer_process_limit))
                    .map(|limit| limit as usize),
                disk_cache_size_mb,
                media_cache_size_mb,
                v8_optimize_for_size: v8_optimize_for_size.is_active(),
                v8_max_old_space_mb: positive(spin_value(&v8_max_old_space_mb)),
                aggressive_background_trim: aggressive_background_trim.is_active(),
                in_process_gpu: in_process_gpu.is_active(),
                process_per_site: process_per_site.is_active(),
            };
            on_save(updated);
        }
        dialog.close();
    });

    dialog.show_all();
    dialog.present();
}

/// Metin girişi (genişleyen, tek satırlık alan).
fn entry(value: &str) -> gtk::Entry {
    let entry = gtk::Entry::new();
    entry.set_text(value);
    entry.set_hexpand(true);
    entry
}

/// Onay kutusu (etiketi soldaki form satırında).
fn check(active: bool) -> gtk::CheckButton {
    let check = gtk::CheckButton::new();
    check.set_active(active);
    check.set_halign(gtk::Align::Start);
    check
}

/// Tam sayı seçici; değerler tam sayıdır (`digits = 0`).
fn spin(min: f64, max: f64, step: f64, value: f64) -> gtk::SpinButton {
    let spin = gtk::SpinButton::with_range(min, max, step);
    spin.set_digits(0);
    spin.set_numeric(true);
    spin.set_increments(step, step * 4.0);
    spin.set_value(value.clamp(min, max));
    spin.set_halign(gtk::Align::Start);
    spin
}

/// Seçicinin değeri (en yakın tam sayı, negatife düşmez).
fn spin_value(spin: &gtk::SpinButton) -> u64 {
    spin.value().round().max(0.0) as u64
}

/// `Option<u64>` → seçici değeri (0 = sınırsız).
fn option_u64(value: Option<u64>) -> f64 {
    value.unwrap_or(0) as f64
}

/// `Option<usize>` → seçici değeri (0 = varsayılan).
fn option_usize(value: Option<usize>) -> f64 {
    value.unwrap_or(0) as f64
}

/// 0 "sınırsız"/"varsayılan" demektir; pozitif değerden `Some` üretir.
fn positive(value: u64) -> Option<u64> {
    (value > 0).then_some(value)
}

/// Virgülle ayrılmış alan adlarını listeye çevirir (kırpar, boşları atar).
fn split_domains(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|domain| !domain.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Form etiketi: solda, tek satır.
fn field_label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.style_context().add_class("settings-label");
    label
}

/// Etiketi sola, alanı sağa yerleştirir.
fn attach(grid: &gtk::Grid, row: i32, title: &str, widget: &impl IsA<gtk::Widget>) {
    grid.attach(&field_label(title), 0, row, 1, 1);
    grid.attach(widget, 1, row, 1, 1);
}
