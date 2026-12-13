//! CEF yaşam döngüsü ve sekme↔tarayıcı eşlemesi.
//!
//! Tüm CEF ve GTK çağrıları ana iş parçacığında çalışır: CEF'in "UI thread"i
//! bizim ana thread'imizdir (external message pump). Bu yüzden durum
//! `thread_local` tutulabilir; GTK nesneleri Send değildir.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use cef::*;
use gtk::prelude::*;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::ConnectionExt as _;

use crate::ui::{self, Ui};

struct AppState {
    ui: Option<Ui>,
    /// sekme kimliği -> CEF tarayıcısı
    browsers: HashMap<u64, Browser>,
    /// CEF tarayıcı kimliği -> sekme kimliği
    by_browser: HashMap<i32, u64>,
    cef_ready: bool,
    x11: Option<x11rb::rust_connection::RustConnection>,
    /// Zaman uyumsuz tarayıcı oluşturmayı bekleyen sekme.
    pending: Option<u64>,
    pending_pos: (i32, i32, i32, i32),
    pending_url: Option<String>,
    /// OSR: görünüm boyutu ve son kare (BGRA).
    view: (i32, i32),
}

/// Sekme başına OSR karesi.
#[derive(Default)]
struct OsrFrame {
    pixels: Vec<u8>,
    width: i32,
    height: i32,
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
        x11: None,
        pending: None,
        pending_pos: (0, 0, 0, 0),
        pending_url: None,
        view: (1280, 800),
    });
}

thread_local! {
    /// CEF OSR kareleri: sekme kimliği -> son kare (BGRA).
    static FRAMES: RefCell<HashMap<u64, OsrFrame>> = RefCell::new(HashMap::new());
}

/// CEF'in "iş var" bayrağı; CEF kendi iş parçacığından set edebilir.
static PUMP_REQUESTED: AtomicBool = AtomicBool::new(true);

// ---------------------------------------------------------------- yardımcılar

/// Girdiyi adres veya arama sorgusuna çevirir.
pub fn normalize_input(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        return "about:blank".to_owned();
    }
    if text.contains("://") || text.starts_with("about:") || text.starts_with("file:") {
        return text.to_owned();
    }
    // Alan adı gibi görünüyorsa şema ekle.
    let host_like = !text.contains(char::is_whitespace)
        && (text.contains('.') || text == "localhost" || text.starts_with("localhost:"));
    if host_like {
        format!("https://{text}")
    } else {
        format!("https://duckduckgo.com/?q={}", urlencode(text))
    }
}

fn urlencode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// CEF iş istediğinde işaretlenir.
///
/// `on_schedule_message_pump_work` CEF'in kendi iş parçacığından gelebilir;
/// GLib'e oradan dokunmak yasak olduğu için yalnızca atomik bayrak set edilir,
/// pompalamayı ana iş parçacığındaki zamanlayıcı yapar.
fn schedule_pump(_delay_ms: i64) {
    PUMP_REQUESTED.store(true, Ordering::Relaxed);
}

/// Ana iş parçacığında CEF mesaj döngüsünü sürekli pompalayan zamanlayıcı.
fn start_pump_timer() {
    // CEF'in dış mesaj pompası: her turda bir iş çevir. Yalnızca bayrak
    // geldiğinde pompalamak, sayfa yüklemesini 100 kat yavaşlatıyordu.
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(4), || {
        let _ = PUMP_REQUESTED.swap(false, Ordering::Relaxed);
        cef::do_message_loop_work();
        gtk::glib::ControlFlow::Continue
    });
}

fn pump_now() {
    for _ in 0..8 {
        cef::do_message_loop_work();
    }
}

// ---------------------------------------------------------------- uygulama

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

    init_cef();

    let start_urls: Vec<String> = std::env::args()
        .filter_map(|a| a.strip_prefix("--url=").map(str::to_owned))
        .collect();
    if start_urls.is_empty() {
        new_tab(None);
    } else {
        for url in &start_urls {
            new_tab(Some(url));
        }
    }

    let window = STATE.with(|s| s.borrow().ui.as_ref().map(|u| u.window.clone()));
    if let Some(window) = window {
        window.show_all();
    }
    pump_now();

    // Görünür sekmenin tarayıcısını kur.
    let active = STATE.with(|s| s.borrow().ui.as_ref().and_then(|u| u.active));
    if let Some(id) = active {
        // GTK yerleşimi ve X11 haritalaması otursun, sonra tarayıcıyı kur.
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
            ensure_browser(id);
        });
    }
    // Ölçüm/demo için: tüm sekmeleri hemen canlı tut.
    if std::env::var("PERDE_EAGER").as_deref() == Ok("1") {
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
    start_tab_timer();
    wire_shortcuts();
    pump_now();

    gtk::main();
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
        .and_then(|p| p.parent().map(|d| d.join("perde_helper")))
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let cache_root = std::env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        })
        .join("perde");
    let _ = std::fs::create_dir_all(&cache_root);
    let cache = cache_root.to_string_lossy().to_string();
    let log = cache_root.join("cef.log").to_string_lossy().to_string();

    let mut app = PerdeApp::new();
    let settings = Settings {
        no_sandbox: 1,
        external_message_pump: 1,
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

// ---------------------------------------------------------------- sekmeler

pub fn new_tab(url: Option<&str>) {
    let url = url
        .map(str::to_owned)
        .unwrap_or_else(|| "about:blank".to_owned());
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        let Some(ui) = st.ui.as_mut() else { return };
        ui.add_tab(&url);
    });
    // Tarayıcı yalnızca pencere görünürken kurulur: aksi hâlde CEF çocuk
    // penceresi 0x0 boyutta oluşur ve sayfa görünmez.
    let visible = STATE.with(|s| {
        s.borrow()
            .ui
            .as_ref()
            .is_some_and(|u| u.window.is_visible())
    });
    if visible {
        let active = STATE.with(|s| s.borrow().ui.as_ref().and_then(|u| u.active));
        if let Some(id) = active {
            ensure_browser(id);
        }
    }
}

pub fn activate_tab(id: u64) {
    STATE.with(|s| {
        if let Some(ui) = s.borrow_mut().ui.as_mut() {
            ui.select(id);
        }
    });
    ensure_browser(id);
}

/// Sekmenin CEF tarayıcısı yoksa kurar (askıdan dönüş de buradan geçer).
pub fn ensure_browser(tab_id: u64) {
    let ready = STATE.with(|s| s.borrow().cef_ready);
    if !ready {
        return;
    }

    let (area, url, exists) = STATE.with(|s| {
        let st = s.borrow();
        let exists = st.browsers.contains_key(&tab_id);
        let Some(ui) = st.ui.as_ref() else {
            return (None, String::new(), true);
        };
        let Some(tab) = ui.tabs.iter().find(|t| t.id == tab_id) else {
            return (None, String::new(), true);
        };
        (Some(tab.area.clone()), tab.url.clone(), exists)
    });
    if exists {
        return;
    }
    let Some(area) = area else { return };

    if area.window().is_none() {
        // Gizli sekme henüz realize edilmemiş olabilir; penceresini kur.
        area.realize();
    }
    let Some(toplevel) = area.toplevel() else {
        return;
    };
    let Some(window) = toplevel.window() else {
        // Pencere henüz realize değil: bir sonraki döngüde tekrar dene.
        gtk::glib::idle_add_local_once(move || ensure_browser(tab_id));
        return;
    };

    let Some(x11) = window.downcast_ref::<gdkx11::X11Window>() else {
        eprintln!("X11 penceresi alınamadı (GDK_BACKEND=x11 gerekli)");
        return;
    };
    let xid = x11.xid();
    let alloc = area.allocation();
    let (pos_x, pos_y) = area
        .translate_coordinates(&toplevel, 0, 0)
        .unwrap_or((0, 0));

    // OSR: pencere oluşturulmaz; çizim belleğe yapılır ve GTK üzerine basılır.
    let info = WindowInfo {
        runtime_style: RuntimeStyle::ALLOY,
        ..Default::default()
    }
    .set_as_windowless(xid);

    let mut client = PerdeClient::new();
    let settings = BrowserSettings {
        background_color: 0xFF20_2124,
        ..Default::default()
    };

    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.pending = Some(tab_id);
        st.pending_pos = (pos_x, pos_y, alloc.width(), alloc.height());
        st.pending_url = Some(url.clone());
        st.view = (alloc.width(), alloc.height());
    });

    let ok = browser_host_create_browser(
        Some(&info),
        Some(&mut client),
        Some(&CefString::from(url.as_str())),
        Some(&settings),
        None,
        None,
    );
    if ok == 0 {
        eprintln!("tarayıcı oluşturulamadı: {url}");
        STATE.with(|s| s.borrow_mut().pending = None);
        return;
    }
    eprintln!(
        "[perde] sekme {tab_id}: oluşturma istendi ata={xid} ({pos_x},{pos_y}) {}x{}",
        alloc.width(),
        alloc.height()
    );

    let area_for_resize = area.clone();
    area.connect_size_allocate(move |area, alloc| {
        let Some(toplevel) = area.toplevel() else {
            return;
        };
        let (x, y) = area
            .translate_coordinates(&toplevel, 0, 0)
            .unwrap_or((0, 0));
        with_browser(tab_id, |browser| {
            if let Some(host) = browser.host() {
                position_cef_window(host.window_handle(), x, y, alloc.width(), alloc.height());
                host.was_resized();
            }
        });
    });
}

pub fn navigate_active(url: &str) {
    let url = normalize_input(url);
    let tab_id = STATE.with(|s| {
        let mut st = s.borrow_mut();
        let Some(ui) = st.ui.as_mut() else {
            return None;
        };
        let id = ui.active?;
        ui.set_url(id, &url);
        Some(id)
    });
    let Some(tab_id) = tab_id else { return };
    ensure_browser(tab_id);
    with_browser(tab_id, |browser| {
        if let Some(frame) = browser.main_frame() {
            frame.load_url(Some(&CefString::from(url.as_str())));
        }
    });
}

pub fn close_tab(id: u64) {
    with_browser(id, |browser| {
        if let Some(host) = browser.host() {
            host.close_browser(1);
        }
    });
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.browsers.remove(&id);
        if let Some(ui) = st.ui.as_mut() {
            ui.remove_tab(id);
        }
    });
    // Hiç sekme kalmadıysa uygulamadan çık.
    let empty = STATE.with(|s| s.borrow().ui.as_ref().is_some_and(|u| u.tabs.is_empty()));
    if empty {
        gtk::main_quit();
    }
}

/// Boşta kalan / fazla sekmelerin tarayıcısını kapatır (RAM kazancının kaynağı).
fn suspend_tab(id: u64) {
    with_browser(id, |browser| {
        if let Some(host) = browser.host() {
            host.close_browser(1);
        }
    });
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.browsers.remove(&id);
        if let Some(ui) = st.ui.as_mut()
            && let Some(tab) = ui.tab_mut(id)
        {
            tab.suspended = true;
        }
    });
}

/// CEF'in X11 çocuk penceresini GTK alanına oturtur.
fn position_cef_window(handle: u64, x: i32, y: i32, width: i32, height: i32) {
    if handle == 0 || width <= 0 || height <= 0 {
        return;
    }
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        if st.x11.is_none() {
            if let Ok((conn, _)) = x11rb::connect(None) {
                st.x11 = Some(conn);
            }
        }
        if let Some(conn) = st.x11.as_ref() {
            let aux = x11rb::protocol::xproto::ConfigureWindowAux::new()
                .x(x)
                .y(y)
                .width(width as u32)
                .height(height as u32);
            let _ = conn.configure_window(handle as u32, &aux);
            // CEF çocuk penceresi bazen haritalanmadan kalıyor; açıkça göster.
            let _ = conn.map_window(handle as u32);
            let _ = conn.flush();
        }
    });
}

fn env_u64(key: &str, default: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// Sekme politikası: boşta kalanları ve eşzamanlı sınırı aşanları askıya al.
fn apply_policy() {
    let idle_secs = env_u64("PERDE_IDLE_SECS", 600);
    let max_live = env_u64("PERDE_MAX_LIVE", 6) as usize;
    let now = std::time::Instant::now();

    let (mut live, active_live) = STATE.with(|s| {
        let st = s.borrow();
        let Some(ui) = st.ui.as_ref() else {
            return (Vec::new(), false);
        };
        let mut live: Vec<(u64, std::time::Instant)> = Vec::new();
        let mut active_live = false;
        for tab in &ui.tabs {
            if !st.browsers.contains_key(&tab.id) {
                continue;
            }
            if Some(tab.id) == ui.active {
                active_live = true;
            } else {
                live.push((tab.id, tab.last_active));
            }
        }
        (live, active_live)
    });

    if live.is_empty() {
        return;
    }
    live.sort_by_key(|(_, last)| *last);

    let total = live.len() + usize::from(active_live);
    let mut remaining = total;
    for (id, last) in live {
        let idle = now.saturating_duration_since(last).as_secs() >= idle_secs;
        let over_capacity = remaining > max_live;
        if idle || over_capacity {
            suspend_tab(id);
            remaining -= 1;
        }
    }
}

fn start_tab_timer() {
    gtk::glib::timeout_add_local(std::time::Duration::from_secs(5), || {
        apply_policy();
        gtk::glib::ControlFlow::Continue
    });
}

fn wire_shortcuts() {
    let Some(window) = STATE.with(|s| s.borrow().ui.as_ref().map(|u| u.window.clone())) else {
        return;
    };
    window.connect_key_press_event(|_, event| {
        let ctrl = event.state().contains(gtk::gdk::ModifierType::CONTROL_MASK);
        if !ctrl {
            return gtk::glib::Propagation::Proceed;
        }
        match event.keyval().name().as_deref() {
            Some("t") => {
                new_tab(None);
                gtk::glib::Propagation::Stop
            }
            Some("w") => {
                let active = STATE.with(|s| s.borrow().ui.as_ref().and_then(|u| u.active));
                if let Some(id) = active {
                    close_tab(id);
                }
                gtk::glib::Propagation::Stop
            }
            Some("l") => {
                let entry = STATE.with(|s| s.borrow().ui.as_ref().map(|u| u.url_entry.clone()));
                if let Some(entry) = entry {
                    entry.grab_focus();
                    entry.select_region(0, -1);
                }
                gtk::glib::Propagation::Stop
            }
            _ => gtk::glib::Propagation::Proceed,
        }
    });
}

/// Görünüm boyutu değişti: CEF'e yeni ölçüyü bildir (OSR yeniden çizer).
pub fn set_view_size(width: i32, height: i32) {
    if width <= 0 || height <= 0 {
        return;
    }
    STATE.with(|s| s.borrow_mut().view = (width, height));
    let browsers = STATE.with(|s| s.borrow().browsers.values().cloned().collect::<Vec<_>>());
    for browser in browsers {
        if let Some(host) = browser.host() {
            host.was_resized();
        }
    }
}

/// GTK'nın çizim sinyali: son OSR karesini cairo ile basar.
pub fn draw_tab(tab_id: u64, cr: &gtk::cairo::Context) -> gtk::glib::Propagation {
    let frame = FRAMES.with(|f| {
        let f = f.borrow();
        f.get(&tab_id)
            .map(|fr| (fr.pixels.clone(), fr.width, fr.height))
    });
    let Some((pixels, width, height)) = frame else {
        return gtk::glib::Propagation::Proceed;
    };
    if width <= 0 || height <= 0 || pixels.len() < (width * height * 4) as usize {
        return gtk::glib::Propagation::Proceed;
    }
    let stride = width * 4;
    match gtk::cairo::ImageSurface::create_for_data(
        pixels,
        gtk::cairo::Format::ARgb32,
        width,
        height,
        stride,
    ) {
        Ok(surface) => {
            let _ = cr.set_source_surface(&surface, 0.0, 0.0);
            let _ = cr.paint();
        }
        Err(e) => eprintln!("cairo yüzeyi kurulamadı: {e}"),
    }
    gtk::glib::Propagation::Proceed
}

/// Fare olaylarını CEF'e iletir (OSR'de pencere yok, girdi elle gider).
pub fn mouse_event(tab_id: u64, x: i32, y: i32, kind: MouseKind) {
    with_browser(tab_id, |browser| {
        if let Some(host) = browser.host() {
            let event = MouseEvent {
                x,
                y,
                modifiers: 0,
                ..Default::default()
            };
            match kind {
                MouseKind::Move => {
                    host.send_mouse_move_event(Some(&event), 0);
                }
                MouseKind::Down(button) => {
                    host.send_mouse_click_event(Some(&event), button, 0, 1);
                }
                MouseKind::Up(button) => {
                    host.send_mouse_click_event(Some(&event), button, 1, 1);
                }
            }
        }
    });
}

#[derive(Clone, Copy)]
pub enum MouseKind {
    Move,
    Down(MouseButtonType),
    Up(MouseButtonType),
}

pub fn wheel_event(tab_id: u64, x: i32, y: i32, delta_x: i32, delta_y: i32) {
    with_browser(tab_id, |browser| {
        if let Some(host) = browser.host() {
            let event = MouseEvent {
                x,
                y,
                modifiers: 0,
                ..Default::default()
            };
            host.send_mouse_wheel_event(Some(&event), delta_x, delta_y);
        }
    });
}

pub fn on_window_destroy(_window: &gtk::Window) {
    gtk::main_quit();
}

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

// ---------------------------------------------------------------- CEF callbacks

wrap_app! {
    pub struct PerdeApp;

    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(PerdeBrowserProcessHandler::new())
        }
    }
}

wrap_browser_process_handler! {
    struct PerdeBrowserProcessHandler;

    impl BrowserProcessHandler {
        fn on_schedule_message_pump_work(&self, delay_ms: i64) {
            schedule_pump(delay_ms);
        }
    }
}

wrap_client! {
    struct PerdeClient;

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(PerdeLifeSpanHandler::new())
        }

        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(PerdeDisplayHandler::new())
        }

        fn render_handler(&self) -> Option<RenderHandler> {
            Some(PerdeRenderHandler::new())
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(PerdeLoadHandler::new())
        }
    }
}

wrap_life_span_handler! {
    struct PerdeLifeSpanHandler;

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            let Some(browser) = browser else { return };
            let browser_id = browser.identifier();
            let (tab_id, pos, url) = STATE.with(|s| {
                let mut st = s.borrow_mut();
                let tab = st.pending.take();
                let pos = st.pending_pos;
                let url = st.pending_url.take();
                (tab, pos, url)
            });
            let Some(tab_id) = tab_id else { return };
            // İlk URL tarayıcı oluşturulurken verildi; burada yeniden
            // yüklemek ilk gezinmeyi iptal ediyor (ERR_ABORTED).
            let _ = url;
            if let Some(host) = browser.host() {
                host.set_focus(1);
                host.was_resized();
                host.invalidate(PaintElementType::VIEW);
            }
            let browser = browser.clone();
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.by_browser.insert(browser_id, tab_id);
                st.browsers.insert(tab_id, browser);
            });
        }

        /// 0: kapatmaya izin ver (CEF pencereyi kendisi kapatır).
        /// 1 döndürmek, pencere yok edilirken tarayıcıyı sahipsiz bırakıyordu.
        fn do_close(&self, _browser: Option<&mut Browser>) -> i32 {
            0
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            let Some(browser) = browser else { return };
            let browser_id = browser.identifier();
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                if let Some(tab_id) = st.by_browser.remove(&browser_id) {
                    st.browsers.remove(&tab_id);
                    if let Some(ui) = st.ui.as_mut()
                        && let Some(tab) = ui.tab_mut(tab_id)
                    {
                        tab.suspended = true;
                    }
                }
            });
        }
    }
}

wrap_load_handler! {
    struct PerdeLoadHandler;

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            _browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            can_go_back: ::std::os::raw::c_int,
            can_go_forward: ::std::os::raw::c_int,
        ) {
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            error_code: Errorcode,
            error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            eprintln!(
                "yükleme hatası {error_code:?}: {:?}",
                failed_url.map(CefString::to_string)
            );
        }
    }
}

wrap_render_handler! {
    struct PerdeRenderHandler;

    impl RenderHandler {
        fn view_rect(&self, _browser: Option<&mut Browser>, rect: Option<&mut Rect>) {
            if let Some(r) = rect {
                let (w, h) = STATE.with(|s| s.borrow().view);
                r.x = 0;
                r.y = 0;
                r.width = w;
                r.height = h;
            }
        }

        fn on_paint(
            &self,
            browser: Option<&mut Browser>,
            _type_: PaintElementType,
            _dirty_rects: Option<&[Rect]>,
            buffer: *const u8,
            width: ::std::os::raw::c_int,
            height: ::std::os::raw::c_int,
        ) {
            let Some(browser) = browser else { return };
            if buffer.is_null() || width <= 0 || height <= 0 {
                return;
            }
            let browser_id = browser.identifier();
            let len = (width as usize) * (height as usize) * 4;
            // SAFETY: CEF, on_paint sırasında buffer'ın width*height*4 bayt
            // geçerli olduğunu garanti eder; kopyayı hemen alıyoruz.
            let pixels = unsafe { std::slice::from_raw_parts(buffer, len) }.to_vec();

            let tab_id = STATE.with(|s| s.borrow().tab_of(browser_id));
            if let Some(tab_id) = tab_id {
                FRAMES.with(|f| {
                    let mut f = f.borrow_mut();
                    let frame = f.entry(tab_id).or_default();
                    frame.pixels = pixels;
                    frame.width = width;
                    frame.height = height;
                });
                STATE.with(|s| {
                    let st = s.borrow();
                    if let Some(ui) = st.ui.as_ref()
                        && let Some(tab) = ui.tabs.iter().find(|t| t.id == tab_id)
                    {
                        tab.area.queue_draw();
                    }
                });
            }
        }
    }
}

wrap_display_handler! {
    struct PerdeDisplayHandler;

    impl DisplayHandler {
        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            let Some(browser) = browser else { return };
            let browser_id = browser.identifier();
            let title = title.map(CefString::to_string).unwrap_or_default();
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                if let Some(tab_id) = st.tab_of(browser_id)
                    && let Some(ui) = st.ui.as_mut()
                {
                    ui.set_title(tab_id, &title);
                }
            });
            schedule_pump(0);
        }

        fn on_address_change(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            let Some(browser) = browser else { return };
            let browser_id = browser.identifier();
            let url = url.map(CefString::to_string).unwrap_or_default();
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                if let Some(tab_id) = st.tab_of(browser_id)
                    && let Some(ui) = st.ui.as_mut()
                {
                    ui.set_url(tab_id, &url);
                }
            });
            schedule_pump(0);
        }
    }
}
