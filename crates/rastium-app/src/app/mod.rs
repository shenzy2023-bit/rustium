//! CEF yaşam döngüsü ve sekme↔tarayıcı eşlemesi.
//!
//! Tüm CEF ve GTK çağrıları ana iş parçacığında çalışır: CEF'in "UI thread"i
//! bizim ana thread'imizdir (external message pump). Bu yüzden durum
//! `thread_local` tutulabilir; GTK nesneleri Send değildir.
//!
//! Alt modüller sorumluluklarına göre ayrılmıştır: `settings` (ayarlar ve CEF
//! komut satırı anahtarları), `storage` (geçmiş/oturum/yer imi), `adblock`
//! (filtre motoru), `tabs` (sekme↔tarayıcı eşlemesi ve askıya alma), `render`
//! (OSR kareleri ve mesaj pompası), `input` (girdi olayları ve kısayollar),
//! `handlers` (CEF geri çağırmaları).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};

use cef::*;
use gtk::prelude::*;

use crate::ui::{self, Ui};

mod adblock;
mod handlers;
mod input;
mod render;
mod settings;
mod shield;
mod storage;
mod tabs;

use adblock::ensure_filters;
// Ayar penceresi özel kuralları bu sözleşmeden okur ve yazar; "Listeleri
// şimdi güncelle" eylemi de listeleri elle tazeler.
pub use adblock::{read_custom_rules, save_custom_rules_and_reload, update_filters_now};
use handlers::RastiumApp;
use input::wire_shortcuts;
use render::{pump_now, schedule_gtk_pump, start_pump_timer, use_cef_loop};
use settings::init_settings;
use storage::{init_store, load_session, save_session};
use tabs::{newtab_url, start_tab_timer};

pub use input::MouseKind;
pub use input::{key_event, mouse_event, wheel_event};
pub use render::{draw_tab, set_view_size};
pub use storage::{
    add_bookmark, bookmarks, history_recent, history_search, is_bookmarked, remove_bookmark,
};
// Panelin indirmeler sayfası bu sözleşmeyi buradan okur.
pub use storage::{DownloadEntry, DownloadStatus, clear_downloads, downloads_recent};
// Kalkan paneli site izinlerini buradan okur ve sıfırlar.
pub use storage::{clear_site_permissions, list_site_permissions};
pub use tabs::{
    activate_tab, close_tab, close_tab_if_unpinned, current_page, ensure_browser, navigate_active,
    navigate_current, new_tab, normalize_input, open_in_new_tab, suspend_tab_manual,
    tab_context_info, toggle_mute_tab, toggle_pin_tab,
};

struct AppState {
    ui: Option<Ui>,
    /// sekme kimliği -> CEF tarayıcısı
    browsers: HashMap<u64, Browser>,
    /// CEF tarayıcı kimliği -> sekme kimliği
    by_browser: HashMap<i32, u64>,
    cef_ready: bool,
    /// Zaman uyumsuz tarayıcı oluşturmayı bekleyen sekmeler (oluşma sırası).
    pending_queue: VecDeque<u64>,
    /// Aynı sekme için ikinci bir oluşturma istenmesin diye hızlı bakış.
    pending_set: HashSet<u64>,
    /// OSR: görünüm boyutu ve son kare (BGRA).
    view: (i32, i32),
}

impl AppState {
    fn tab_of(&self, browser_id: i32) -> Option<u64> {
        self.by_browser.get(&browser_id).copied()
    }
}

thread_local! {
    static STATE: RefCell<AppState> = RefCell::new(AppState {
        ui: None,
        browsers: HashMap::new(),
        by_browser: HashMap::new(),
        cef_ready: false,
        pending_queue: VecDeque::new(),
        pending_set: HashSet::new(),
        view: (1280, 800),
    });
}

// ------------------------------------------------------------- uygulama

pub fn run() {
    // CEF API sürümünü sabitle: bu çağrı olmadan üretilen sarmalayıcılar
    // yanlış sürümle konuşur ve CEF CHECK ile çöker.
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);

    // CEF, Linux'ta X11 penceresi oluşturur; GTK da X11 (XWayland) olmalı.
    if std::env::var_os("GDK_BACKEND").is_none() {
        // SAFETY: tek iş parçacıklı başlangıç; GTK/CEF henüz başlatılmadı.
        unsafe { std::env::set_var("GDK_BACKEND", "x11") };
    }

    // CEF, GTK'nın locale ayarını kendisi yönetir; uyarıyı önle.
    gtk::disable_setlocale();
    gtk::init().expect("GTK başlatılamadı");
    ui::install_css();

    let ui = Ui::new();
    wire_toolbar(&ui);
    STATE.with(|s| s.borrow_mut().ui = Some(ui));

    // Ayarlar CEF'ten önce yüklenmeli: `on_before_command_line_processing`
    // renderer/önbellek anahtarlarını buradan okur, `adblock` bayrağı da
    // filtre indirmesini belirler.
    init_settings();
    init_store();
    // Kalkanın site tercihleri CEF'ten ve ilk tarayıcıdan önce hazır olmalı:
    // ağ iş parçacığı ilk istekte bu önbelleği okur.
    shield::init_shield_cache(storage::shield_disabled_hosts());
    init_cef();
    ensure_filters();

    // (adres, sabitlendi): komut satırından gelen sekmeler sabitlenmez,
    // oturumdan gelenler önceki sabitlenme durumunu korur.
    let mut start_urls: Vec<(String, bool)> = std::env::args()
        .filter_map(|a| a.strip_prefix("--url=").map(|url| (url.to_owned(), false)))
        .collect();
    if start_urls.is_empty() {
        start_urls = load_session()
            .into_iter()
            .map(|(url, _title, pinned)| (url, pinned))
            .collect();
    }
    if start_urls.is_empty() {
        start_urls.push((newtab_url(), false));
    }

    // Sekmeler pencere görünür olduktan sonra kurulur: gizli GtkStack
    // sayfaları 1x1 yerleşim alıyor ve OSR görünümü boş kalıyordu.
    let window = STATE.with(|s| s.borrow().ui.as_ref().map(|u| u.window.clone()));
    if let Some(window) = window {
        window.show_all();
    }
    pump_now();
    for (url, pinned) in &start_urls {
        new_tab(Some(url));
        // Yeni sekme etkinleştiği için kimliği etkin sekmeden alıyoruz.
        if *pinned && let Some(id) = STATE.with(|s| s.borrow().ui.as_ref().and_then(|u| u.active)) {
            STATE.with(|s| {
                if let Some(ui) = s.borrow_mut().ui.as_mut() {
                    ui.set_tab_pinned(id, true);
                }
            });
        }
    }
    pump_now();
    // Chrome davranışı: açılışta odak adres çubuğunda.
    if let Some(entry) = STATE.with(|s| s.borrow().ui.as_ref().map(|u| u.url_entry.clone())) {
        entry.grab_focus();
    }
    // Test/görsel doğrulama: paneli açık başlat.
    match std::env::var("RASTIUM_OPEN_PANEL").as_deref() {
        Ok("history") => open_panel(crate::panel::PanelPage::History),
        Ok("bookmarks") => open_panel(crate::panel::PanelPage::Bookmarks),
        _ => {}
    }

    // Görünür sekmenin tarayıcısını kur.
    let active = STATE.with(|s| s.borrow().ui.as_ref().and_then(|u| u.active));
    if let Some(id) = active {
        // GTK yerleşimi ve X11 haritalaması otursun, sonra tarayıcıyı kur.
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
            ensure_browser(id);
        });
    }
    // Ölçüm/demo için: tüm sekmeleri hemen canlı tut.
    if std::env::var("RASTIUM_EAGER").as_deref() == Ok("1") {
        let ids = STATE.with(|s| {
            s.borrow()
                .ui
                .as_ref()
                .map(|u| u.tabs.iter().map(|t| t.id).collect::<Vec<_>>())
        });
        for id in ids.unwrap_or_default() {
            ensure_browser(id);
        }
    }
    if std::env::var("RASTIUM_CYCLE_TABS").as_deref() == Ok("1") {
        let ids = STATE.with(|s| {
            s.borrow()
                .ui
                .as_ref()
                .map(|u| u.tabs.iter().map(|t| t.id).collect::<Vec<_>>())
        });
        let ids = ids.unwrap_or_default();
        if ids.len() > 1 {
            // Her sekmeyi sırayla gez (tarayıcıları kur), sonra ilkine dön.
            for (i, id) in ids.iter().enumerate().skip(1) {
                let id = *id;
                let at = std::time::Duration::from_secs(2 + (i as u64) * 2);
                gtk::glib::timeout_add_local_once(at, move || activate_tab(id));
            }
            let first = ids[0];
            let back_at = std::time::Duration::from_secs(2 + (ids.len() as u64) * 2);
            gtk::glib::timeout_add_local_once(back_at, move || activate_tab(first));
        }
    }

    gtk::glib::timeout_add_local(std::time::Duration::from_secs(15), || {
        save_session();
        gtk::glib::ControlFlow::Continue
    });

    start_tab_timer();
    wire_shortcuts();
    pump_now();

    if use_cef_loop() {
        // CEF döngüyü sürer; GTK'yı CEF görevleriyle pompalıyoruz.
        schedule_gtk_pump();
        cef::run_message_loop();
    } else {
        gtk::main();
    }
    shutdown();
}

fn wire_toolbar(ui: &Ui) {
    ui.back
        .connect_clicked(|_| with_active_browser(|browser| browser.go_back()));
    ui.forward
        .connect_clicked(|_| with_active_browser(|browser| browser.go_forward()));
    ui.reload
        .connect_clicked(|_| with_active_browser(|browser| browser.reload()));
    ui.url_entry.connect_activate(|entry| {
        let url = normalize_input(entry.text().as_str());
        navigate_active(&url);
    });
}

fn init_cef() {
    let args = args::Args::new();
    let Some(cmd_line) = args.as_cmd_line() else {
        eprintln!("komut satırı okunamadı");
        std::process::exit(1);
    };

    let ret = execute_process(
        Some(args.as_main_args()),
        None::<&mut App>,
        std::ptr::null_mut(),
    );
    if cmd_line.has_switch(Some(&CefString::from("type"))) == 1 {
        assert!(ret >= 0, "alt süreç çalıştırılamadı");
        std::process::exit(0);
    }

    // CEF Linux'ta X11 kullanır; GPU süreci Wayland/Vulkan'a kaymasın.
    if let Some(global) = command_line_get_global() {
        global.append_switch_with_value(
            Some(&CefString::from("ozone-platform")),
            Some(&CefString::from("x11")),
        );
    }

    let helper = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("rastium_helper")))
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let cache_root = std::env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        })
        .join("rastium");
    let _ = std::fs::create_dir_all(&cache_root);
    let cache = cache_root.to_string_lossy().to_string();
    let log = cache_root.join("cef.log").to_string_lossy().to_string();

    let mut app = RastiumApp::new();
    let settings = Settings {
        no_sandbox: 1,
        external_message_pump: if use_cef_loop() { 0 } else { 1 },
        windowless_rendering_enabled: 1,
        log_severity: LogSeverity::WARNING,
        root_cache_path: CefString::from(cache.as_str()),
        cache_path: CefString::from(cache.as_str()),
        log_file: CefString::from(log.as_str()),
        browser_subprocess_path: CefString::from(helper.as_str()),
        ..Default::default()
    };

    let ok = initialize(
        Some(args.as_main_args()),
        Some(&settings),
        Some(&mut app),
        std::ptr::null_mut(),
    );
    assert_eq!(ok, 1, "CEF başlatılamadı");
    STATE.with(|s| s.borrow_mut().cef_ready = true);
    start_pump_timer();
}

fn shutdown() {
    // Açık tarayıcıları kapat, CEF'e temiz çıkma şansı ver.
    STATE.with(|s| {
        let st = s.borrow();
        for browser in st.browsers.values() {
            if let Some(host) = browser.host() {
                host.close_browser(1);
            }
        }
    });
    for _ in 0..16 {
        cef::do_message_loop_work();
    }
    cef::shutdown();
}

// ---------------------------------------------------------------- panel API

/// Sağ paneli verilen sayfada açar (menü ve test kancası için).
pub fn open_panel(page: crate::panel::PanelPage) {
    STATE.with(|s| {
        if let Some(ui) = s.borrow().ui.as_ref() {
            ui.panel_view.open(page);
        }
    });
}

// ------------------------------------------------------------------ kalkan

/// Kalkan panelinin ve rozetin göstereceği anlık durum.
///
/// `global_enabled` genel ayardır (adblock ayarı), `site_enabled` ise yalnızca
/// etkin sekmenin sitesi için geçerli tercihtir. Sayaçlar ayrıdır:
/// `page_blocked` etkin tarayıcının sayacı, `total_blocked` oturum toplamıdır.
///
/// Ağ ve parmak izi alanları (`dns_label`, `proxy_label`, `anti_fingerprint`,
/// `rule_count`) kalkan panelinin "Ağ ve parmak izi" ile "Filtreler"
/// bölümlerinde satır olarak gösterilir.
#[derive(Clone, Debug)]
pub struct ShieldInfo {
    pub host: String,
    pub global_enabled: bool,
    pub site_enabled: bool,
    pub page_blocked: u64,
    pub total_blocked: u64,
    pub https_first: bool,
    pub cosmetic_filtering: bool,
    /// Takip parametrelerini adresten temizleme ayarı (gizlilik).
    pub strip_tracking_params: bool,
    /// Üçüncü taraf çerezleri engelleme ayarı (gizlilik).
    pub block_third_party_cookies: bool,
    /// Uzak yazı tiplerini engelleme ayarı (bellek ve ağ).
    pub block_remote_fonts: bool,
    /// Üçüncü taraf medyayı engelleme ayarı (bellek ve CPU).
    pub block_third_party_media: bool,
    /// Sitenin kayıtlı izin kararları (kamera, mikrofon, konum, ...).
    pub permissions: Vec<rastium_store::SitePermission>,
    /// DNS modunun Türkçe etiketi ("Cloudflare DoH", "Sistem DNS", ...).
    pub dns_label: String,
    /// Proxy modunun Türkçe etiketi ("Tor (SOCKS5)", "Sistem Proxy", ...).
    pub proxy_label: String,
    /// Parmak izi koruması (GPC/DNT sinyalleri) açık mı?
    pub anti_fingerprint: bool,
    /// Yüklü filtre kuralı sayısı (motor yoksa sıfır).
    pub rule_count: usize,
}

/// Tarayıcının sayfada engellediği istek sayısı (rozet ve panel için).
///
/// `STATE`e hiç dokunmaz: sayaç `shield` tarafında kilitle korunur, bu yüzden
/// çağrı UI kilitlenmesine yol açmaz (kalkan paneli `STATE` ödüncü açıkken de
/// güvenle okuyabilir).
pub fn blocked_count_for_browser_id(browser_id: i32) -> u64 {
    shield::blocked_count_for_browser(browser_id)
}

/// Adres için kalkan etkin mi?
///
/// `STATE`e hiç dokunmaz: `ui.rs` bu işlevi `STATE` ödüncü açıkken çağırır,
/// `current_shield_info` ise aynı yerde RefCell paniğine yol açardı.
pub fn is_shield_enabled_for_url(url: &str) -> bool {
    shield::is_shield_active_for_url(url)
}

/// Etkin sekmenin kalkan bilgisi (panel her açılışta bunu okur).
///
/// Adres ve tarayıcı kimliği `STATE` ödüncü bırakıldıktan sonra kullanılır:
/// kalan işler (ayar, depo, sayaç) başka kilitlere ve GTK'ya dokunur.
pub fn current_shield_info() -> ShieldInfo {
    let (url, browser_id) = STATE.with(|s| {
        let st = s.borrow();
        let url = st
            .ui
            .as_ref()
            .and_then(|ui| ui.active_tab())
            .map(|tab| tab.url.clone())
            .unwrap_or_default();
        let browser_id = st
            .ui
            .as_ref()
            .and_then(|ui| ui.active)
            .and_then(|id| st.browsers.get(&id))
            .map(|browser| browser.identifier());
        (url, browser_id)
    });

    let host = storage::url_host(&url);
    let s = settings::settings();
    let site_enabled = shield::is_site_shield_enabled(&host);
    let page_blocked = browser_id.map_or(0, shield::blocked_count_for_browser);
    let total_blocked = adblock::total_blocked_count();
    // Yeniden dışa aktarılan yardımcı kullanılır: kalkan paneli de aynı
    // sözleşmeyi (`app::list_site_permissions`) okur.
    let permissions = list_site_permissions(&host);
    ShieldInfo {
        host,
        global_enabled: s.adblock,
        site_enabled,
        page_blocked,
        total_blocked,
        https_first: s.https_first,
        cosmetic_filtering: s.cosmetic_filtering,
        strip_tracking_params: s.strip_tracking_params,
        block_third_party_cookies: s.block_third_party_cookies,
        block_remote_fonts: s.block_remote_fonts,
        block_third_party_media: s.block_third_party_media,
        permissions,
        dns_label: rastium_core::dns_label_tr(&s.dns_mode, &s.dns_custom_url),
        proxy_label: rastium_core::proxy_label_tr(&s.proxy_mode, &s.proxy_server),
        anti_fingerprint: s.anti_fingerprint,
        rule_count: adblock::rule_count(),
    }
}

// ------------------------------------------------------------------ çerezler

/// Sitenin çerezlerini (https ve http şemaları) siler; yönetici varsa doğru.
///
/// CEF çerezleri kökene göre siler; site adresi iki şemayla da denenir, aksi
/// hâlde yalnızca HTTPS ile gezilen sitelerde HTTP çerezleri kalırdı.
/// `flush_store` diske yazmayı hemen tetikler: kullanıcı temizliği onayladıysa
/// tarayıcı bir sonraki açılışta eski çerezleri geri getirmemeli.
pub fn clear_site_cookies(host: &str) -> bool {
    if host.trim().is_empty() {
        return false;
    }
    let Some(manager) = cef::cookie_manager_get_global_manager(None) else {
        return false;
    };
    for scheme in ["https", "http"] {
        let url = format!("{scheme}://{host}");
        let url_cef = CefString::from(url.as_str());
        manager.delete_cookies(Some(&url_cef), None, None);
    }
    manager.flush_store(None);
    true
}

/// Bütün çerezleri siler; çerez yöneticisi varsa doğru.
///
/// Ayarlar penceresindeki "Tüm çerezleri temizle" düğmesi bunu kullanır.
pub fn clear_all_cookies() -> bool {
    let Some(manager) = cef::cookie_manager_get_global_manager(None) else {
        return false;
    };
    manager.delete_cookies(None, None, None);
    manager.flush_store(None);
    true
}

/// Etkin sekmenin sitesi için kalkanı açar/kapatır ve sayfayı tazeler.
///
/// Tarayıcı `STATE` ödüncü bırakılmadan önce klonlanır: `reload` bir CEF
/// çağrısıdır ve geri çağırmaları aynı `RefCell` ödüncünü tekrar isteyerek
/// paniğe yol açardı. Web dışı adreslerde (site yok) yalnızca rozet tazelenir.
pub fn toggle_site_shield() {
    let (url, browser) = STATE.with(|s| {
        let st = s.borrow();
        let url = st
            .ui
            .as_ref()
            .and_then(|ui| ui.active_tab())
            .map(|tab| tab.url.clone())
            .unwrap_or_default();
        let browser = st
            .ui
            .as_ref()
            .and_then(|ui| ui.active)
            .and_then(|id| st.browsers.get(&id))
            .cloned();
        (url, browser)
    });

    let host = storage::url_host(&url);
    if !host.is_empty() {
        shield::set_site_shield_enabled(&host, !shield::is_site_shield_enabled(&host));
    }
    refresh_shield_badge();
    if let Some(browser) = browser {
        browser.reload();
    }
}

/// Araç çubuğundaki kalkan rozetini etkin sekmeye göre tazeler.
///
/// `STATE` ödüncü yalnızca adres ve tarayıcı kimliğini okumak için tutulur;
/// kalkan yardımcıları ve GTK güncellemesi ödünç bırakıldıktan sonra
/// çağrılır. Böylece `ui.rs` içinden (ödünç açıkken) tetiklenen bir tazeleme
/// de güvenli kalır.
pub(super) fn refresh_shield_badge() {
    let (url, browser_id) = STATE.with(|s| {
        let st = s.borrow();
        let url = st
            .ui
            .as_ref()
            .and_then(|ui| ui.active_tab())
            .map(|tab| tab.url.clone())
            .unwrap_or_default();
        let browser_id = st
            .ui
            .as_ref()
            .and_then(|ui| ui.active)
            .and_then(|id| st.browsers.get(&id))
            .map(|browser| browser.identifier());
        (url, browser_id)
    });
    let enabled = shield::is_shield_active_for_url(&url);
    let blocked = browser_id.map_or(0, blocked_count_for_browser_id);
    STATE.with(|s| {
        if let Some(ui) = s.borrow().ui.as_ref() {
            ui.set_shield_state(enabled, blocked);
        }
    });
}
// ------------------------------------------------------------ arayüz eylemleri

/// Ayarlar penceresini açar (menü ve Ctrl+,).
///
/// Pencere, `STATE` ödüncü bırakıldıktan sonra kurulur: diyalog kendi
/// döngüsünü çalıştırırken ödünç açık kalsaydı, içeride tetiklenen CEF/GTK
/// geri çağırmaları panik üretirdi. Kaydetme başarılıysa filtre motoru
/// tazelenir; reklam engelleme ayarı indirmeyi belirler.
pub fn open_settings() {
    let window = STATE.with(|s| s.borrow().ui.as_ref().map(|ui| ui.window.clone()));
    let Some(window) = window else { return };
    let current = settings::settings();
    crate::settings_dialog::show(&window, &current, |updated| {
        // Ayarlar önce diske yazılır: kaydetme başarısızsa CEF'e yeni
        // DNS/proxy tercihi uygulanmaz, kullanıcı kaydedilmemiş bir değeri
        // çalışır hâlde görmez.
        if let Err(e) = settings::update_settings(updated.clone()) {
            eprintln!("ayarlar kaydedilemedi: {e}");
        } else {
            // Ağ modu (DNS-over-HTTPS, proxy) çalışma anında CEF tercihi
            // olarak yazılır; komut satırı anahtarları burada okunmaz.
            settings::apply_network_preferences(&updated);
            adblock::ensure_filters();
            // Kalkan ayarları (adblock, https_first) değişmiş olabilir; rozet
            // yeni durumu hemen göstermeli.
            refresh_shield_badge();
        }
    });
}

// --------------------------------------------------------------- sayfada ara

/// Sayfada ara çubuğunu açar (Ctrl+F) ve odağı arama alanına verir.
pub fn open_find_bar() {
    STATE.with(|s| {
        if let Some(ui) = s.borrow().ui.as_ref() {
            ui.open_find_bar();
        }
    });
}

/// Arama çubuğunu kapatır; çubuk zaten kapalıysa `false` döner.
///
/// `false`, Escape'in CEF'e bırakılması demektir: sayfa kendi Escape
/// davranışını (ileti kapatma, tam ekrandan çıkma) böylece korur.
pub fn close_find_bar() -> bool {
    let closed = STATE.with(|s| s.borrow().ui.as_ref().is_some_and(|ui| ui.close_find_bar()));
    if closed {
        stop_find();
    }
    closed
}

/// Etkin sekmede metin arar. `find_next` eşleşmeler arasında ilerletir.
pub fn find_in_page(query: &str, forward: bool, find_next: bool) {
    with_active_browser(|browser| {
        if let Some(host) = browser.host() {
            host.find(
                Some(&CefString::from(query)),
                i32::from(forward),
                0,
                i32::from(find_next),
            );
        }
    });
}

/// Sayfadaki arama vurgularını ve seçimi kaldırır.
pub fn stop_find() {
    with_active_browser(|browser| {
        if let Some(host) = browser.host() {
            host.stop_finding(1);
        }
    });
}

// ---------------------------------------------------------------- okuma modu

/// Okuma modu katmanının betiği (F9 ve menü aynı betiği çalıştırır).
///
/// Betik yalnızca DOM düğümü kurar ve metni `textContent` ile yazar; sayfadan
/// gelen işaretleme hiçbir zaman HTML olarak yorumlanmaz. Katman açıkken aynı
/// betik onu kaldırıp `overflow` değerini geri yazar.
const READER_MODE_JS: &str = r##"(function () {
  var ID = 'rustium-reader-overlay';
  // Kapatma tek yerde: düğme ve F9 aynı yolu izler, overflow geri yazılır.
  function closeOverlay() {
    var el = document.getElementById(ID);
    if (el && el.parentNode) el.parentNode.removeChild(el);
    var prev = document.documentElement.getAttribute('data-prev-overflow');
    document.documentElement.style.overflow = prev || '';
    document.documentElement.removeAttribute('data-prev-overflow');
  }
  // Katman açıksa bu çağrı onu kaldırır: kısayol aç/kapa anahtarıdır.
  if (document.getElementById(ID)) { closeOverlay(); return; }
  // Arka planda çalan medya okumayı böler; duraklatmak CPU ve RAM de kazandırır.
  var media = document.querySelectorAll('video,audio');
  for (var i = 0; i < media.length; i++) { try { media[i].pause(); } catch (e) {} }
  var root = document.querySelector('article, main, [role="main"]') || document.body;
  if (!root) return;
  var html = document.documentElement;
  var previous = html.style.overflow;
  html.setAttribute('data-prev-overflow', previous);
  html.style.overflow = 'hidden';
  var overlay = document.createElement('div');
  overlay.id = ID;
  overlay.setAttribute('style', 'position:fixed;inset:0;z-index:2147483647;overflow-y:auto;background:#202124;color:#e8eaed;font-family:system-ui,sans-serif;padding:32px 20px 64px;');
  var box = document.createElement('div');
  box.setAttribute('style', 'max-width:720px;margin:0 auto;font-size:18px;line-height:1.75;');
  var bar = document.createElement('div');
  bar.setAttribute('style', 'display:flex;align-items:center;justify-content:space-between;gap:12px;margin:0 0 24px;font-size:13px;color:#9aa0a6;');
  var label = document.createElement('span');
  label.textContent = 'Rustium Okuma Modu';
  var back = document.createElement('button');
  back.textContent = 'Orijinal sayfaya dön (F9)';
  back.setAttribute('style', 'background:#3c4043;color:#e8eaed;border:0;border-radius:6px;padding:8px 12px;font-size:13px;cursor:pointer;');
  back.onclick = closeOverlay;
  bar.appendChild(label);
  bar.appendChild(back);
  box.appendChild(bar);
  var heading = document.createElement('h1');
  heading.textContent = (document.title || '').trim() || 'Okuma Modu';
  heading.setAttribute('style', 'font-size:28px;line-height:1.3;margin:0 0 24px;color:#f1f3f4;');
  box.appendChild(heading);
  // Her parça textContent ile yazılır: sayfadan gelen işaretleme hiçbir
  // zaman HTML olarak yorumlanmaz.
  var seen = Object.create(null);
  var items = [];
  var nodes = root.querySelectorAll('h1,h2,h3,h4,p,li,blockquote,pre');
  for (var n = 0; n < nodes.length && items.length < 400; n++) {
    var tag = nodes[n].tagName.toLowerCase();
    var text = (nodes[n].textContent || '').replace(/\s+/g, ' ').trim();
    if (text.length < 2 || seen[text]) continue;
    seen[text] = 1;
    items.push({ tag: tag, text: text });
  }
  // Seçiciler az sonuç verirse (ör. tablo düzenli sayfalar) düz metne düşülür.
  if (items.length < 3) {
    items = [];
    seen = Object.create(null);
    var lines = (root.innerText || '').split(/\n+/);
    for (var l = 0; l < lines.length && items.length < 400; l++) {
      var line = lines[l].replace(/\s+/g, ' ').trim();
      if (line.length < 2 || seen[line]) continue;
      seen[line] = 1;
      items.push({ tag: 'p', text: line });
    }
  }
  for (var k = 0; k < items.length; k++) {
    var source = items[k].tag;
    var name = 'p';
    if (source === 'h1' || source === 'h2') name = 'h2';
    else if (source === 'h3' || source === 'h4') name = 'h3';
    else if (source === 'blockquote') name = 'blockquote';
    else if (source === 'pre') name = 'pre';
    var block = document.createElement(name);
    block.textContent = items[k].text;
    if (name === 'blockquote') block.setAttribute('style', 'margin:0 0 16px;padding:4px 16px;border-left:3px solid #5f6368;color:#bdc1c6;');
    else if (name === 'pre') block.setAttribute('style', 'white-space:pre-wrap;overflow-x:auto;background:#292a2d;padding:12px;border-radius:6px;font-size:15px;');
    else if (name === 'h2' || name === 'h3') block.setAttribute('style', 'line-height:1.35;margin:28px 0 12px;color:#f1f3f4;');
    else block.setAttribute('style', 'margin:0 0 16px;');
    box.appendChild(block);
  }
  overlay.appendChild(box);
  (document.documentElement || document.body).appendChild(overlay);
})();"##;

/// Etkin sekmede okuma modunu açar; katman zaten açıksa kapatır.
///
/// Tarayıcı `STATE` ödüncü bırakıldıktan sonra kullanılır: `main_frame` ve
/// `execute_java_script` CEF çağrılarıdır, geri çağırmaları aynı `RefCell`
/// ödüncünü tekrar istediğinde panik oluşur. Web dışı sayfalarda (chrome://,
/// about:, file:, DevTools) okunacak içerik yoktur, betik çalıştırılmaz.
pub fn toggle_reader_mode() {
    with_active_browser(|browser| {
        let Some(frame) = browser.main_frame() else {
            return;
        };
        let url = CefString::from(&frame.url()).to_string();
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return;
        }
        frame.execute_java_script(
            Some(&CefString::from(READER_MODE_JS)),
            Some(&CefString::from(url.as_str())),
            0,
        );
    });
}

// ---------------------------------------------------------- öğe gizleyici

/// Öğe gizleyici katmanının betiği (menü ve kısayol aynı betiği çalıştırır).
///
/// Katman yalnızca DOM düğümü kurar: üstte kısa bir bilgi çubuğu, imleçte
/// artı işareti ve fare altındaki öğede kırmızı çerçeve. Tıklanan öğe
/// `display: none !important` ile gizlenir ve seçicisi
/// `__RUSTIUM_ZAP__:<seçici>` satırıyla konsola yazılır; konsol handler bu
/// satırı siteye özel kurala çevirir. `Esc` ya da ikinci çağrı katmanı
/// kaldırır. Seçici sırası: `#kimlik`, `etiket.sinif1.sinif2` (en çok üç
/// sınıf), yoksa dört adıma kadar `:nth-child` yolu.
const ELEMENT_ZAPPER_JS: &str = r##"(function () {
  var ID = 'rustium-zapper-bar';
  var current = null;
  // Kapatma tek yerde toplanır: Esc, tıklama ve ikinci çağrı aynı yolu izler.
  function stop() {
    document.removeEventListener('mouseover', onOver, true);
    document.removeEventListener('mouseout', onOut, true);
    document.removeEventListener('click', onClick, true);
    document.removeEventListener('keydown', onKey, true);
    if (current && current.style) { current.style.outline = ''; }
    current = null;
    var bar = document.getElementById(ID);
    if (bar && bar.parentNode) { bar.parentNode.removeChild(bar); }
    document.documentElement.style.cursor = '';
    window.__rustiumZapper = false;
    window.__rustiumZapperStop = null;
  }
  // Katman zaten açıksa bu çağrı onu kapatır: kısayol aç/kapa anahtarıdır.
  if (window.__rustiumZapper) { stop(); return; }
  function onOver(event) {
    var target = event.target;
    if (!target || target === document.body || target === document.documentElement) {
      return;
    }
    if (current && current !== target && current.style) { current.style.outline = ''; }
    current = target;
    target.style.outline = '2px solid #ff5f5f';
  }
  function onOut(event) {
    if (current === event.target && current.style) { current.style.outline = ''; current = null; }
  }
  function selectorFor(target) {
    if (!target || !target.tagName) { return ''; }
    if (target.id) { return '#' + target.id; }
    var tag = target.tagName.toLowerCase();
    var classes = '';
    if (target.classList) {
      for (var i = 0; i < target.classList.length && i < 3; i++) {
        var token = target.classList[i];
        if (token) { classes += '.' + token; }
      }
    }
    if (classes) { return tag + classes; }
    // Sınıf ve kimlik yoksa yol yazılır: her adım, üst düğümün çocukları
    // arasındaki sırasıyla belirtilir.
    var parts = [];
    var node = target;
    while (node && node.tagName && parts.length < 4) {
      var name = node.tagName.toLowerCase();
      var parent = node.parentNode;
      if (parent && parent.children) {
        var index = 1;
        for (var c = 0; c < parent.children.length; c++) {
          if (parent.children[c] === node) { index = c + 1; break; }
        }
        name += ':nth-child(' + index + ')';
      }
      parts.unshift(name);
      node = parent;
    }
    return parts.join(' > ');
  }
  function onClick(event) {
    var target = event.target;
    if (!target || target === document.body || target === document.documentElement) {
      return;
    }
    // Sayfanın kendi tıklama davranışı çalışmasın: gizleme eylemi kazanır.
    event.preventDefault();
    event.stopPropagation();
    var selector = selectorFor(target);
    if (selector) {
      try { target.style.setProperty('display', 'none', 'important'); } catch (e) {}
      console.log('__RUSTIUM_ZAP__:' + selector);
    }
    stop();
  }
  function onKey(event) {
    if (event.key === 'Escape' || event.key === 'Esc') {
      event.preventDefault();
      event.stopPropagation();
      stop();
    }
  }
  var bar = document.createElement('div');
  bar.id = ID;
  bar.setAttribute('style', 'position:fixed;top:0;left:0;right:0;z-index:2147483647;background:#202124;color:#e8eaed;font-family:system-ui,sans-serif;font-size:13px;line-height:1.4;padding:8px 12px;box-shadow:0 2px 8px rgba(0,0,0,0.5);');
  bar.textContent = 'Rustium Öğe Gizleyici — gizlemek için öğeye tıkla, çıkmak için Esc';
  (document.body || document.documentElement).appendChild(bar);
  document.documentElement.style.cursor = 'crosshair';
  document.addEventListener('mouseover', onOver, true);
  document.addEventListener('mouseout', onOut, true);
  document.addEventListener('click', onClick, true);
  document.addEventListener('keydown', onKey, true);
  window.__rustiumZapper = true;
  window.__rustiumZapperStop = stop;
})();"##;

/// Etkin sekmede öğe gizleyiciyi açar; katman zaten açıksa kapatır.
///
/// Tarayıcı `STATE` ödüncü bırakıldıktan sonra kullanılır: `main_frame` ve
/// `execute_java_script` CEF çağrılarıdır. Web dışı sayfalarda (chrome://,
/// about:, file:) gizlenecek bir öğe yoktur, betik çalıştırılmaz.
///
/// Kalkan panelindeki "Sayfada öğe gizle" düğmesi bu işlevi çağırır.
pub fn start_element_zapper() {
    with_active_browser(|browser| {
        let Some(frame) = browser.main_frame() else {
            return;
        };
        let url = CefString::from(&frame.url()).to_string();
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return;
        }
        frame.execute_java_script(
            Some(&CefString::from(ELEMENT_ZAPPER_JS)),
            Some(&CefString::from(url.as_str())),
            0,
        );
    });
}

// ------------------------------------------------------------- yakınlaştırma

/// Yakınlaştırma aralığı (CEF'te bir basamak ~%20).
const ZOOM_MIN: f64 = -3.0;
const ZOOM_MAX: f64 = 5.0;

/// Etkin sekmeyi `delta` basamak yakınlaştırır ve site tercihini yazar.
pub fn zoom_active(delta: f64) {
    apply_zoom(|current| (current + delta).clamp(ZOOM_MIN, ZOOM_MAX));
}

/// Etkin sekmenin yakınlaştırmasını varsayılana döndürür.
pub fn zoom_reset_active() {
    apply_zoom(|_| 0.0);
}

/// Yakınlaştırmayı uygular.
///
/// Adres ve tarayıcı `STATE` ödüncü bırakıldıktan sonra kullanılır: CEF
/// çağrısı kilit altında yapılırsa geri çağırmalar aynı `RefCell` ödüncünü
/// tekrar istediğinde panik oluşur.
fn apply_zoom(next: impl FnOnce(f64) -> f64) {
    let (url, browser) = STATE.with(|s| {
        let st = s.borrow();
        let url = st
            .ui
            .as_ref()
            .and_then(|ui| ui.active_tab())
            .map(|tab| tab.url.clone())
            .unwrap_or_default();
        let browser = st
            .ui
            .as_ref()
            .and_then(|ui| ui.active)
            .and_then(|id| st.browsers.get(&id))
            .cloned();
        (url, browser)
    });
    let Some(browser) = browser else { return };
    let Some(host) = browser.host() else { return };
    let zoom = next(host.zoom_level());
    host.set_zoom_level(zoom);
    // Site tercihi yalnızca web adresleri için yazılır: `about:`/`file:`
    // sayfalarında paylaşılacak bir "site" yok.
    if url.starts_with("http") {
        storage::set_site_zoom(&storage::url_host(&url), zoom);
    }
}

// ------------------------------------------------------ geliştirici araçları

/// Etkin sekmenin geliştirici araçlarını açar.
///
/// OSR'de DevTools ayrı bir CEF penceresidir; pencere bilgisi varsayılan
/// bırakılır, CEF kendi penceresini kurar.
pub fn open_dev_tools() {
    with_active_browser(|browser| {
        if let Some(host) = browser.host() {
            let info = WindowInfo::default();
            let browser_settings = BrowserSettings::default();
            host.show_dev_tools(Some(&info), None, Some(&browser_settings), None);
        }
    });
}

/// Temiz çıkış: oturumu kaydet ve süren döngüyü sonlandır.
///
/// GTK döngüsünde gtk::main_quit, CEF döngüsünde quit_message_loop gerekir;
/// yanlış olanı çağırmak son sekme kapatıldığında süreci askıda bırakıyordu.
fn quit_app() {
    save_session();
    if use_cef_loop() {
        cef::quit_message_loop();
    } else {
        gtk::main_quit();
    }
}

pub fn on_window_destroy(_window: &gtk::Window) {
    quit_app();
}

// ------------------------------------------------------------- tarayıcı erişimi

fn with_browser(tab_id: u64, f: impl FnOnce(&mut Browser)) {
    // Kilidi bırakmadan CEF çağırmak, on_before_close gibi eşzamanlı
    // callback'lerin tekrar borrow almasıyla panik üretir.
    let browser = STATE.with(|s| s.borrow().browsers.get(&tab_id).cloned());
    if let Some(mut browser) = browser {
        f(&mut browser);
    }
}

fn with_active_browser(f: impl FnOnce(&mut Browser)) {
    let id = STATE.with(|s| s.borrow().ui.as_ref().and_then(|u| u.active));
    if let Some(id) = id {
        with_browser(id, f);
    }
}
