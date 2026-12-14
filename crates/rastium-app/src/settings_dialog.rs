//! Ayar penceresi: kullanıcı ayarlarını düzenleyen modal GTK3 diyaloğu.
//!
//! Pencere, `rastium_core::Settings`in bir kopyasından doldurulur. "Kaydet"
//! yalnızca yeni bir `Settings` üretir; diske yazmak ve CEF anahtarlarını
//! tazelemek çağıran tarafın (menü/işleyici) sorumluluğundadır.
//!
//! Yerleşim beş kategorili bir yan çubuktur (`gtk::StackSidebar`): solda
//! kategoriler, sağda kaydırılabilir ayar sayfası. Önbellek boyutları
//! (`disk_cache_size_mb`, `media_cache_size_mb`) bu pencerede düzenlenmez;
//! kaydederken mevcut değerleri korunur. Çerez deposunu boşaltan düğme ve
//! filtre listesi güncellemesi ayar değildir: basıldığı anda çalışır ve
//! "Kaydet" beklemez. Özel filtre kuralları ise "Kaydet" ile birlikte yazılır
//! ve motor tazelenir.

use gtk::prelude::*;

use rastium_core::Settings;

/// Şifreli DNS (DoH) seçenekleri: kimlik ve görünen etiket.
const DNS_MODES: [(&str, &str); 5] = [
    ("system", "Sistem DNS"),
    ("cloudflare", "Cloudflare (DoH)"),
    ("quad9", "Quad9 (DoH)"),
    ("adguard", "AdGuard DNS (DoH)"),
    ("custom", "Özel DoH (HTTPS)"),
];

/// VPN / proxy seçenekleri: kimlik ve görünen etiket.
const PROXY_MODES: [(&str, &str); 4] = [
    ("system", "Sistem Proxy"),
    ("direct", "Doğrudan Bağlantı"),
    ("tor", "Tor SOCKS5 (127.0.0.1:9050)"),
    ("custom", "Özel Proxy / VPN"),
];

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
    dialog.set_default_size(760, 580);
    dialog.set_default_response(gtk::ResponseType::Accept);
    dialog.style_context().add_class("settings-dialog");

    // Sağ taraf: sayfalar arasında yumuşak geçiş yapan yığın.
    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(150);
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    // --- 1. sayfa: Genel -------------------------------------------------
    let homepage = entry(&current.homepage, None, 36);
    let search_engine = entry(&current.search_engine, None, 36);
    let genel = page();
    genel.pack_start(&section("Başlangıç"), false, false, 0);
    genel.pack_start(&row("Giriş sayfası", &homepage), false, false, 0);
    genel.pack_start(&row("Arama motoru", &search_engine), false, false, 0);
    genel.pack_start(
        &hint("Arama motoru adresinde {query} yer tutucusu aranan sözle değiştirilir."),
        false,
        false,
        0,
    );

    // --- 2. sayfa: Kalkan & Gizlilik -------------------------------------
    let adblock = switch(current.adblock);
    let cosmetic_filtering = switch(current.cosmetic_filtering);
    let anti_fingerprint = switch(current.anti_fingerprint);
    let https_first = switch(current.https_first);
    let strip_tracking_params = switch(current.strip_tracking_params);
    let block_third_party_cookies = switch(current.block_third_party_cookies);
    let webrtc_ip_protection = switch(current.webrtc_ip_protection);

    // Filtre güncellemesi: indirme arka planda sürer, durum metni burada
    // yazılır. Düğme bir ayar değildir; basıldığı anda çalışır.
    let filter_status = gtk::Label::new(Some("Hazır"));
    filter_status.set_xalign(0.0);
    filter_status.set_line_wrap(true);
    filter_status.style_context().add_class("settings-hint");
    let update_filters = gtk::Button::with_label("Listeleri şimdi güncelle");
    crate::ui::set_pointer_cursor(&update_filters);

    // Çerez temizliği tek seferlik bir bakım eylemidir; "Kaydet"i beklemez.
    let clear_cookies = gtk::Button::with_label("Tüm çerezleri temizle");
    crate::ui::set_pointer_cursor(&clear_cookies);

    // Özel kurallar: eş aralıklı yazı, saran satırlar, kendi kaydırma alanı.
    let rules_view = gtk::TextView::new();
    rules_view.set_wrap_mode(gtk::WrapMode::WordChar);
    rules_view.set_monospace(true);
    // GTK3'te her görünümün bir buffer'ı vardır; Option dönen getter'a
    // karşı yine de sessizce boş metne düşülür.
    if let Some(buffer) = rules_view.buffer() {
        buffer.set_text(&crate::app::read_custom_rules());
    }
    let rules_scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    rules_scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    rules_scroll.set_min_content_height(110);
    rules_scroll.set_hexpand(true);
    rules_scroll.add(&rules_view);

    let kalkan = page();
    kalkan.pack_start(&section("Engelleme"), false, false, 0);
    kalkan.pack_start(
        &row("Reklam ve izleyici engelleme", &adblock),
        false,
        false,
        0,
    );
    kalkan.pack_start(
        &row("DOM kozmetik filtreleme", &cosmetic_filtering),
        false,
        false,
        0,
    );
    kalkan.pack_start(
        &row("Parmak izi koruması & GPC", &anti_fingerprint),
        false,
        false,
        0,
    );
    kalkan.pack_start(&section("Bağlantı gizliliği"), false, false, 0);
    kalkan.pack_start(
        &row("HTTPS-First (otomatik şifreli bağlantı)", &https_first),
        false,
        false,
        0,
    );
    kalkan.pack_start(
        &row("URL takip parametrelerini temizle", &strip_tracking_params),
        false,
        false,
        0,
    );
    kalkan.pack_start(
        &row("Üçüncü taraf çerezleri engelle", &block_third_party_cookies),
        false,
        false,
        0,
    );
    kalkan.pack_start(
        &row("WebRTC yerel IP koruması", &webrtc_ip_protection),
        false,
        false,
        0,
    );
    kalkan.pack_start(&section("Bakım"), false, false, 0);
    kalkan.pack_start(&row("Filtre listeleri", &update_filters), false, false, 0);
    kalkan.pack_start(&filter_status, false, false, 0);
    kalkan.pack_start(&row("Çerez deposu", &clear_cookies), false, false, 0);
    kalkan.pack_start(
        &section("Özel filtre kuralları (custom-rules.txt)"),
        false,
        false,
        0,
    );
    kalkan.pack_start(&rules_scroll, false, false, 0);
    kalkan.pack_start(
        &hint("Her satıra bir kural yazılır. Kaydet'e basınca dosya yazılır ve filtre motoru yeniden derlenir."),
        false,
        false,
        0,
    );

    // --- 3. sayfa: Ağ (DNS & VPN) ---------------------------------------
    let dns = combo(&DNS_MODES, &current.dns_mode);
    let dns_custom = entry(
        &current.dns_custom_url,
        Some("https://dns.example.com/dns-query"),
        36,
    );
    dns_custom.set_sensitive(current.dns_mode == "custom");
    // Özel adres alanı yalnızca "Özel DoH" seçiliyken yazılabilir.
    let dns_custom_entry = dns_custom.clone();
    dns.connect_changed(move |combo| {
        let custom = combo.active_id().as_deref() == Some("custom");
        dns_custom_entry.set_sensitive(custom);
    });

    let proxy = combo(&PROXY_MODES, &current.proxy_mode);
    let proxy_server = entry(&current.proxy_server, Some("socks5://127.0.0.1:1080"), 36);
    let proxy_bypass = entry(&current.proxy_bypass, None, 36);
    apply_proxy_sensitivity(&proxy, &proxy_server, &proxy_bypass);
    let proxy_server_entry = proxy_server.clone();
    let proxy_bypass_entry = proxy_bypass.clone();
    proxy.connect_changed(move |combo| {
        apply_proxy_sensitivity(combo, &proxy_server_entry, &proxy_bypass_entry);
    });

    let ag = page();
    ag.pack_start(&section("Şifreli DNS (DoH)"), false, false, 0);
    ag.pack_start(&row("DNS sağlayıcısı", &dns), false, false, 0);
    ag.pack_start(&row("Özel DoH adresi", &dns_custom), false, false, 0);
    ag.pack_start(&section("VPN / Proxy Tüneli"), false, false, 0);
    ag.pack_start(&row("Proxy türü", &proxy), false, false, 0);
    ag.pack_start(&row("Proxy sunucusu", &proxy_server), false, false, 0);
    ag.pack_start(&row("İstisna adresleri", &proxy_bypass), false, false, 0);
    ag.pack_start(
        &hint("DNS ve Proxy ayarları Kaydet'e basıldığında anında uygulanır."),
        false,
        false,
        0,
    );

    // --- 4. sayfa: İçerik & Medya ---------------------------------------
    let block_autoplay = switch(current.block_autoplay);
    let block_remote_fonts = switch(current.block_remote_fonts);
    let block_third_party_media = switch(current.block_third_party_media);

    let icerik = page();
    icerik.pack_start(&section("Medya ve yazı tipleri"), false, false, 0);
    icerik.pack_start(
        &row(
            "Otomatik video/ses oynatmayı engelle (yeniden başlatma gerekir)",
            &block_autoplay,
        ),
        false,
        false,
        0,
    );
    icerik.pack_start(
        &row("Uzak yazı tiplerini (WebFont) engelle", &block_remote_fonts),
        false,
        false,
        0,
    );
    icerik.pack_start(
        &row(
            "Üçüncü taraf medya akışlarını engelle",
            &block_third_party_media,
        ),
        false,
        false,
        0,
    );

    // --- 5. sayfa: Bellek & Performans ----------------------------------
    // 0 değeri "sınırsız"/"varsayılan" demektir; alanlar öyle doldurulur.
    let suspend_idle_secs = spin(30.0, 86400.0, 30.0, current.suspend_idle_secs as f64);
    let suspend_max_live = spin(1.0, 50.0, 1.0, current.suspend_max_live as f64);
    let memory_budget_mb = spin(0.0, 32768.0, 64.0, option_u64(current.memory_budget_mb));
    let renderer_process_limit = spin(0.0, 32.0, 1.0, option_usize(current.renderer_process_limit));
    let v8_optimize_for_size = switch(current.v8_optimize_for_size);
    let v8_max_old_space_mb = spin(0.0, 4096.0, 32.0, option_u64(current.v8_max_old_space_mb));
    let aggressive_background_trim = switch(current.aggressive_background_trim);
    let in_process_gpu = switch(current.in_process_gpu);
    let process_per_site = switch(current.process_per_site);
    let never_suspend_domains = entry(&current.never_suspend_domains.join(", "), None, 36);

    let bellek = page();
    bellek.pack_start(&section("Askıya alma"), false, false, 0);
    bellek.pack_start(
        &row("Boşta uyutma süresi (sn)", &suspend_idle_secs),
        false,
        false,
        0,
    );
    bellek.pack_start(
        &row("Maks. canlı sekme", &suspend_max_live),
        false,
        false,
        0,
    );
    bellek.pack_start(
        &row("Bellek bütçesi MB (0 = sınırsız)", &memory_budget_mb),
        false,
        false,
        0,
    );
    bellek.pack_start(
        &row(
            "Asla uyutulmayacak siteler (virgüllü)",
            &never_suspend_domains,
        ),
        false,
        false,
        0,
    );
    bellek.pack_start(&section("İşleyici ve V8"), false, false, 0);
    bellek.pack_start(
        &row(
            "Renderer süreç sınırı (0 = varsayılan)",
            &renderer_process_limit,
        ),
        false,
        false,
        0,
    );
    bellek.pack_start(
        &row("V8 boyut optimizasyonu", &v8_optimize_for_size),
        false,
        false,
        0,
    );
    bellek.pack_start(
        &row("V8 yığın sınırı MB (0 = sınırsız)", &v8_max_old_space_mb),
        false,
        false,
        0,
    );
    bellek.pack_start(
        &row("Arka plan bellek kırpma", &aggressive_background_trim),
        false,
        false,
        0,
    );
    bellek.pack_start(
        &row(
            "GPU sürecini birleştir (düşük RAM, yeniden başlatma gerekir)",
            &in_process_gpu,
        ),
        false,
        false,
        0,
    );
    bellek.pack_start(
        &row(
            "Site başına tek işleyici (düşük RAM, yeniden başlatma gerekir)",
            &process_per_site,
        ),
        false,
        false,
        0,
    );

    // --- yerleşim: solda kategoriler, sağda kaydırılabilir sayfa ---------
    stack.add_titled(&genel, "genel", "Genel");
    stack.add_titled(&kalkan, "kalkan", "Kalkan & Gizlilik");
    stack.add_titled(&ag, "ag", "Ağ (DNS & VPN)");
    stack.add_titled(&icerik, "icerik", "İçerik & Medya");
    stack.add_titled(&bellek, "bellek", "Bellek & Performans");
    stack.set_visible_child_name("genel");

    let sidebar = gtk::StackSidebar::new();
    sidebar.set_stack(&stack);

    let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_hexpand(true);
    scroll.set_vexpand(true);
    scroll.add(&stack);

    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.pack_start(&sidebar, false, false, 0);
    root.pack_start(&scroll, true, true, 0);
    dialog.content_area().pack_start(&root, true, true, 0);

    if let Some(save) = dialog.widget_for_response(gtk::ResponseType::Accept) {
        save.style_context().add_class("suggested-action");
        crate::ui::set_pointer_cursor(&save);
    }
    if let Some(cancel) = dialog.widget_for_response(gtk::ResponseType::Cancel) {
        crate::ui::set_pointer_cursor(&cancel);
    }

    // --- anlık eylemler (Kaydet'i beklemez) ------------------------------
    let status = filter_status.clone();
    let update_button = update_filters.clone();
    update_filters.connect_clicked(move |_| {
        // İndirme arka planda sürer. Sonuç, `Send` gerektiren geri çağrıdan
        // kanalla alınır ve ana döngüde yoklanır: GTK nesneleri iş
        // parçacığına taşınamadığı için geri çağrı doğrudan arayüze yazamaz.
        update_button.set_sensitive(false);
        status.set_text("Güncelleniyor...");
        let (tx, rx) = std::sync::mpsc::channel();
        let label = status.clone();
        let button = update_button.clone();
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
            match rx.try_recv() {
                Ok(Ok(count)) => {
                    label.set_text(&format!("{count} kural yüklendi"));
                    button.set_sensitive(true);
                    gtk::glib::ControlFlow::Break
                }
                Ok(Err(error)) => {
                    label.set_text(&format!("Hata: {error}"));
                    button.set_sensitive(true);
                    gtk::glib::ControlFlow::Break
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
                // Gönderen düştü: sonuç hiç gelmedi, kullanıcı bekletilmez.
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    label.set_text("Filtre listeleri güncellenemedi");
                    button.set_sensitive(true);
                    gtk::glib::ControlFlow::Break
                }
            }
        });
        crate::app::update_filters_now(move |result| {
            let _ = tx.send(result);
        });
    });

    // Çerez temizliği: sonucu düğme etiketiyle bildirir.
    let cookie_button = clear_cookies.clone();
    clear_cookies.connect_clicked(move |_| {
        if crate::app::clear_all_cookies() {
            cookie_button.set_label("Tüm çerezler temizlendi");
        }
    });

    // --- kaydetme --------------------------------------------------------
    // Önbellek boyutları pencerede yok: mevcut değerleri aynen taşınır.
    let disk_cache_size_mb = current.disk_cache_size_mb;
    let media_cache_size_mb = current.media_cache_size_mb;
    dialog.connect_response(move |dialog, response| {
        if response == gtk::ResponseType::Accept {
            // Özel kurallar Kaydet ile birlikte yazılır ve motor tazelenir;
            // aksi hâlde düzenlenen metin yalnızca pencerede kalırdı.
            let custom_rules = rules_text(&rules_view);
            crate::app::save_custom_rules_and_reload(&custom_rules);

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
                dns_mode: combo_id(&dns),
                dns_custom_url: dns_custom.text().trim().to_owned(),
                proxy_mode: combo_id(&proxy),
                proxy_server: proxy_server.text().trim().to_owned(),
                proxy_bypass: proxy_bypass.text().trim().to_owned(),
                anti_fingerprint: anti_fingerprint.is_active(),
            };
            on_save(updated);
        }
        dialog.close();
    });

    dialog.show_all();
    dialog.present();
}

/// Sayfa kabı: dikey, eşit aralıklı, kenar boşluklu.
fn page() -> gtk::Box {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 10);
    page.set_margin_top(16);
    page.set_margin_bottom(16);
    page.set_margin_start(18);
    page.set_margin_end(18);
    page
}

/// Bölüm başlığı (mavi, kalın, küçük).
fn section(title: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.0);
    label.style_context().add_class("settings-section-title");
    label
}

/// İpucu metni: sönük, saran, okunabilir genişlikte.
fn hint(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_line_wrap(true);
    label.set_max_width_chars(64);
    label.style_context().add_class("settings-hint");
    label
}

/// Ayar satırı: solda açıklama (gerekirse sarar), sağda denetim.
fn row(title: &str, control: &impl IsA<gtk::Widget>) -> gtk::Box {
    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_line_wrap(true);
    label.set_max_width_chars(46);

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.pack_start(&label, true, true, 0);
    row.pack_end(control, false, false, 0);
    row
}

/// Açma/kapama anahtarı: sağa yaslı, el imleçli.
fn switch(active: bool) -> gtk::Switch {
    let switch = gtk::Switch::new();
    switch.set_active(active);
    switch.set_halign(gtk::Align::End);
    switch.set_valign(gtk::Align::Center);
    crate::ui::set_pointer_cursor(&switch);
    switch
}

/// Metin girişi (sağa yaslı, sabit genişlikte).
fn entry(value: &str, placeholder: Option<&str>, width: i32) -> gtk::Entry {
    let entry = gtk::Entry::new();
    entry.set_text(value);
    entry.set_width_chars(width);
    entry.set_halign(gtk::Align::End);
    if let Some(text) = placeholder {
        entry.set_placeholder_text(Some(text));
    }
    entry
}

/// Tam sayı seçici; değerler tam sayıdır (`digits = 0`).
fn spin(min: f64, max: f64, step: f64, value: f64) -> gtk::SpinButton {
    let spin = gtk::SpinButton::with_range(min, max, step);
    spin.set_digits(0);
    spin.set_numeric(true);
    spin.set_increments(step, step * 4.0);
    spin.set_value(value.clamp(min, max));
    spin.set_halign(gtk::Align::End);
    spin
}

/// Açılır liste: kimlik/etiket çiftleriyle doldurulur.
///
/// Kayıtlı kimlik listede yoksa ilk seçenek geçerli olur: bilinmeyen bir
/// kimlik GTK'da hiçbir satırı seçili göstermezdi.
fn combo(options: &[(&str, &str)], active: &str) -> gtk::ComboBoxText {
    let combo = gtk::ComboBoxText::new();
    for (id, label) in options {
        combo.append(Some(id), label);
    }
    let known = options.iter().any(|(id, _)| *id == active);
    let selected = if known { active } else { options[0].0 };
    combo.set_active_id(Some(selected));
    combo.set_halign(gtk::Align::End);
    combo
}

/// Açılır listenin seçili kimliği (seçim yoksa "system").
fn combo_id(combo: &gtk::ComboBoxText) -> String {
    combo
        .active_id()
        .map(|id| id.to_string())
        .unwrap_or_else(|| "system".to_owned())
}

/// Proxy alanlarını seçilen moda göre açar/kapatır.
///
/// Sunucu yalnızca özel modda yazılır; istisna listesi sabit sunuculu
/// modlarda (Tor ve özel proxy) anlamlıdır.
fn apply_proxy_sensitivity(combo: &gtk::ComboBoxText, server: &gtk::Entry, bypass: &gtk::Entry) {
    let mode = combo.active_id().unwrap_or_default().to_string();
    server.set_sensitive(mode == "custom");
    bypass.set_sensitive(mode == "tor" || mode == "custom");
}

/// Özel kural düzenleyicisinin metni (buffer'ın tamamı).
fn rules_text(view: &gtk::TextView) -> String {
    let Some(buffer) = view.buffer() else {
        return String::new();
    };
    buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), false)
        .map(|text| text.to_string())
        .unwrap_or_default()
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
