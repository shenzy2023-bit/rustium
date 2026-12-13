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

use crate::ui::{self, Ui};

struct AppState {
    ui: Option<Ui>,
    /// sekme kimliği -> CEF tarayıcısı
    browsers: HashMap<u64, Browser>,
    /// CEF tarayıcı kimliği -> sekme kimliği
    by_browser: HashMap<i32, u64>,
    cef_ready: bool,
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
        pending: None,
        pending_pos: (0, 0, 0, 0),
        pending_url: None,
        view: (1280, 800),
    });
}

/// Kalıcı depo (geçmiş, oturum). Tek bağlantı, kilitli.
static STORE: std::sync::OnceLock<std::sync::Mutex<rastium_store::Store>> =
    std::sync::OnceLock::new();

fn store() -> Option<&'static std::sync::Mutex<rastium_store::Store>> {
    STORE.get()
}

fn init_store() {
    let dir = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                .join(".local")
                .join("share")
        })
        .join("rastium");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("rastium.db");
    match rastium_store::Store::open(&path) {
        Ok(store) => {
            let _ = STORE.set(std::sync::Mutex::new(store));
        }
        Err(e) => eprintln!("depo açılamadı: {e}"),
    }
}

/// Açık sekmeleri oturuma yazar.
fn save_session() {
    let Some(store) = store() else { return };
    let tabs = STATE.with(|s| {
        let st = s.borrow();
        let Some(ui) = st.ui.as_ref() else {
            return Vec::new();
        };
        ui.tabs
            .iter()
            .enumerate()
            .map(|(i, t)| rastium_store::TabState {
                tab_id: i as i64,
                url: t.url.clone(),
                title: t.title.clone(),
                pinned: false,
                last_active: i as i64,
            })
            .collect::<Vec<_>>()
    });
    if tabs.is_empty() {
        return;
    }
    if let Ok(store) = store.lock() {
        let _ = store.save_session(&tabs);
    }
}

/// Önceki oturumdaki sekmeler.
fn load_session() -> Vec<(String, String)> {
    let Some(store) = store() else {
        return Vec::new();
    };
    let Ok(store) = store.lock() else {
        return Vec::new();
    };
    match store.load_session() {
        Ok(tabs) => tabs.into_iter().map(|t| (t.url, t.title)).collect(),
        Err(_) => Vec::new(),
    }
}

// ---------------------------------------------------------------- panel API

/// Son ziyaretler (menü/geçmiş paneli için).
pub fn history_recent(limit: usize) -> Vec<rastium_store::HistoryEntry> {
    store()
        .and_then(|s| s.lock().ok())
        .and_then(|s| s.recent(limit).ok())
        .unwrap_or_default()
}

/// Geçmişte arama.
pub fn history_search(query: &str, limit: usize) -> Vec<rastium_store::HistoryEntry> {
    store()
        .and_then(|s| s.lock().ok())
        .and_then(|s| s.search(query, limit).ok())
        .unwrap_or_default()
}

/// Yer imleri.
pub fn bookmarks(folder: Option<&str>) -> Vec<rastium_store::Bookmark> {
    store()
        .and_then(|s| s.lock().ok())
        .and_then(|s| s.bookmarks(folder).ok())
        .unwrap_or_default()
}

/// Yer imi ekler; başarılıysa true.
pub fn add_bookmark(url: &str, title: &str) -> bool {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    store()
        .and_then(|s| s.lock().ok())
        .map(|s| s.add_bookmark(url, title, "", now).is_ok())
        .unwrap_or(false)
}

/// Yer imini siler.
pub fn remove_bookmark(url: &str) -> bool {
    store()
        .and_then(|s| s.lock().ok())
        .map(|s| s.remove_bookmark(url).unwrap_or(false))
        .unwrap_or(false)
}

/// Aktif sekmenin adresi ve başlığı.
pub fn current_page() -> Option<(String, String)> {
    STATE.with(|s| {
        let st = s.borrow();
        let ui = st.ui.as_ref()?;
        let tab = ui.active_tab()?;
        Some((tab.url.clone(), tab.title.clone()))
    })
}

/// Adresi yeni sekmede açar.
pub fn open_in_new_tab(url: &str) {
    new_tab(Some(url));
}

/// Aktif sekmede adrese gider.
pub fn navigate_current(url: &str) {
    navigate_active(url);
}

/// Ziyareti geçmişe yazar.
fn record_visit(url: &str, title: &str) {
    let Some(store) = store() else { return };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    if let Ok(store) = store.lock() {
        let _ = store.record_visit(url, title, now);
    }
}

/// Reklam filtresi: arka planda güncellenebilir, tüm iş parçacıklarından okunur.
static FILTER: std::sync::OnceLock<
    std::sync::RwLock<Option<std::sync::Arc<rastium_adblock::FilterEngine>>>,
> = std::sync::OnceLock::new();

fn filter_slot() -> &'static std::sync::RwLock<Option<std::sync::Arc<rastium_adblock::FilterEngine>>>
{
    FILTER.get_or_init(|| {
        let initial = rastium_adblock::load_cached()
            .ok()
            .flatten()
            .map(std::sync::Arc::new);
        std::sync::RwLock::new(initial)
    })
}

fn adblock_engine() -> Option<std::sync::Arc<rastium_adblock::FilterEngine>> {
    filter_slot().read().ok().and_then(|g| g.clone())
}

/// Önbellekte liste yoksa EasyList'i arka planda indirir (curl varsa).
fn ensure_filters() {
    if adblock_engine().is_some() {
        return;
    }
    std::thread::spawn(|| {
        let dir = rastium_adblock::cache_dir();
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join("easylist.txt");
        let ok = std::process::Command::new("curl")
            .args([
                "-fsSL",
                "--max-time",
                "120",
                "https://easylist.to/easylist/easylist.txt",
                "-o",
            ])
            .arg(&out)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            eprintln!("[adblock] EasyList indirilemedi (curl yok veya ağ kapalı)");
            return;
        }
        match std::fs::read_to_string(&out) {
            Ok(text) => match rastium_adblock::FilterEngine::from_filter_lists(&[&text]) {
                Ok(engine) => {
                    if let Ok(mut slot) = filter_slot().write() {
                        *slot = Some(std::sync::Arc::new(engine));
                    }
                    eprintln!("[adblock] EasyList yüklendi");
                }
                Err(e) => eprintln!("[adblock] liste ayrıştırılamadı: {e}"),
            },
            Err(e) => eprintln!("[adblock] liste okunamadı: {e}"),
        }
    });
}

fn adblock_blocks(url: &str, source: Option<&str>) -> bool {
    let Some(engine) = adblock_engine() else {
        return false;
    };
    if !url.starts_with("http") {
        return false;
    }
    let blocked = engine.should_block(url, source, rastium_adblock::ResourceKind::Other);
    if blocked {
        eprintln!("[adblock] engellendi: {url}");
    }
    blocked
}

thread_local! {
    /// CEF OSR kareleri: sekme kimliği -> son kare (BGRA).
    static FRAMES: RefCell<HashMap<u64, OsrFrame>> = RefCell::new(HashMap::new());
}

/// CEF'in "iş var" bayrağı; CEF kendi iş parçacığından set edebilir.
static PUMP_REQUESTED: AtomicBool = AtomicBool::new(true);
/// Tanılama: saniyedeki OSR karesi.
static PAINTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Aktif sekmenin hedef fps'i: boşta düşük, etkileşimde yükselir.
static ACTIVE_FPS: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(3);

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

// CEF'in döngüsü içinden GTK olaylarını pompalar.
wrap_task! {
    struct GtkPump;

    impl Task {
        fn execute(&self) {
            for _ in 0..2 {
                let _ = gtk::main_iteration_do(false);
            }
            schedule_gtk_pump();
        }
    }
}

fn schedule_gtk_pump() {
    let mut task = GtkPump::new();
    post_delayed_task(ThreadId::UI, Some(&mut task), 16);
}

fn start_pump_timer() {
    if use_cef_loop() {
        return;
    }
    // CEF'in dış mesaj pompası: her turda bir iş çevir. Yalnızca bayrak
    // geldiğinde pompalamak, sayfa yüklemesini 100 kat yavaşlatıyordu.
    // Boşta CPU yakmamak için: yalnızca CEF iş istediğinde pompala.
    // Her turda koşulsuz çağırmak boşta %100 CPU'ya çıkıyordu.
    let disabled = std::env::var("RASTIUM_NO_PUMP").as_deref() == Ok("1");
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(8), move || {
        if !disabled && PUMP_REQUESTED.swap(false, Ordering::Relaxed) {
            cef::do_message_loop_work();
        }
        gtk::glib::ControlFlow::Continue
    });
}

/// CEF kendi mesaj döngüsünü mü sürsün (deney)?
/// CEF kendi mesaj döngüsünü sürer (varsayılan).
///
/// GLib döngüsüyle dışarıdan pompalama, CEF'in X11 kaynağını sürekli
/// tetikleyip boşta %100 CPU'ya çıkıyordu. Bu yüzden CEF döngüyü sürer,
/// GTK ise CEF görevleriyle pompalanır.
fn use_cef_loop() -> bool {
    std::env::var("RASTIUM_GTK_LOOP").as_deref() != Ok("1")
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
    init_store();
    ensure_filters();

    let mut start_urls: Vec<String> = std::env::args()
        .filter_map(|a| a.strip_prefix("--url=").map(str::to_owned))
        .collect();
    if start_urls.is_empty() {
        start_urls = load_session().into_iter().map(|(url, _)| url).collect();
    }
    if start_urls.is_empty() {
        start_urls.push(newtab_url());
    }

    // Sekmeler pencere görünür olduktan sonra kurulur: gizli GtkStack
    // sayfaları 1x1 yerleşim alıyor ve OSR görünümü boş kalıyordu.
    let window = STATE.with(|s| s.borrow().ui.as_ref().map(|u| u.window.clone()));
    if let Some(window) = window {
        window.show_all();
    }
    pump_now();
    for url in &start_urls {
        new_tab(Some(url));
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

// ---------------------------------------------------------------- sekmeler

/// Yeni sekme sayfası (yerel HTML): arama kutusu ve kısayollar.
const NEWTAB_HTML: &str = r#"<!doctype html>
<html lang="tr"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Yeni sekme</title>
<style>
  :root { color-scheme: dark; }
  * { box-sizing: border-box; }
  body { margin:0; min-height:100vh; display:flex; flex-direction:column;
         align-items:center; padding-top:17vh; gap:26px;
         background:#202124; color:#e8eaed;
         font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif; }
  h1 { font-size:42px; font-weight:600; letter-spacing:-1px; margin:0; }
  h1 span { color:#8ab4f8; }
  form { width:min(580px,84vw); position:relative; }
  .glass { position:absolute; left:20px; top:50%; transform:translateY(-50%);
           color:#9aa0a6; font-size:17px; pointer-events:none; }
  input { width:100%; padding:14px 20px 14px 48px; border-radius:9999px;
          border:1px solid #3c4043; background:#303134; color:#e8eaed;
          font-size:15px; outline:none; }
  input:hover { background:#3c4043; }
  input:focus { border-color:#8ab4f8; background:#303134;
                box-shadow:0 0 0 2px rgba(138,180,248,.18); }
  .links { display:flex; gap:10px; flex-wrap:wrap; justify-content:center;
           max-width:640px; }
  .card { position:relative; display:flex; flex-direction:column; align-items:center;
          gap:8px; width:96px; padding:12px 6px; border-radius:12px;
          background:transparent; color:#e8eaed; text-decoration:none;
          font-size:12px; cursor:pointer; border:none; font-family:inherit; }
  .card:hover { background:#2a2b2e; }
  .dot { width:32px; height:32px; border-radius:50%;
         display:grid; place-items:center; color:#fff;
         font-weight:700; font-size:14px; }
  .remove { position:absolute; top:4px; right:4px; width:18px; height:18px;
            border-radius:50%; background:#202124; color:#9aa0a6; border:none;
            font-size:12px; line-height:1; display:none; cursor:pointer; }
  .card:hover .remove { display:block; }
  .remove:hover { background:#4a4d51; color:#e8eaed; }
  .add .dot { background:#303134; color:#9aa0a6; font-weight:400; font-size:20px; }
</style></head>
<body>
  <h1>Ras<span>tium</span></h1>
  <form onsubmit="event.preventDefault();var q=this.q.value.trim();if(q)location.href='https://duckduckgo.com/?q='+encodeURIComponent(q);">
    <span class="glass">⌕</span>
    <input name="q" placeholder="Web'de ara veya adres yaz" autocomplete="off">
  </form>
  <div class="links" id="links"></div>
<script>
(function () {
  var KEY = 'rastium.shortcuts';
  var DEFAULTS = [
    { n: 'Vikipedi', u: 'https://tr.wikipedia.org', c: '#54595d', l: 'W' },
    { n: 'GitHub', u: 'https://github.com', c: '#24292f', l: 'G' },
    { n: 'Hacker News', u: 'https://news.ycombinator.com', c: '#ff6600', l: 'Y' },
    { n: 'YouTube', u: 'https://www.youtube.com', c: '#ff0033', l: '▶' }
  ];
  function load() {
    try {
      var v = JSON.parse(localStorage.getItem(KEY));
      return Array.isArray(v) && v.length ? v : DEFAULTS;
    } catch (e) { return DEFAULTS; }
  }
  function save(list) { localStorage.setItem(KEY, JSON.stringify(list)); }
  function host(u) { try { return new URL(u).hostname.replace(/^www\./, ''); } catch (e) { return u; } }
  function color(u) {
    var palette = ['#8ab4f8', '#81c995', '#f28b82', '#fdd663', '#c58af9', '#78d9e8'];
    var h = 0, s = host(u);
    for (var i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) >>> 0;
    return palette[h % palette.length];
  }
  function render() {
    var box = document.getElementById('links');
    box.textContent = '';
    load().forEach(function (item, idx) {
      var a = document.createElement('a');
      a.className = 'card';
      a.href = item.u;
      var dot = document.createElement('span');
      dot.className = 'dot';
      dot.style.background = item.c || color(item.u);
      dot.textContent = item.l || host(item.u).charAt(0).toUpperCase();
      var name = document.createElement('span');
      name.textContent = item.n || host(item.u);
      var x = document.createElement('button');
      x.className = 'remove';
      x.textContent = '×';
      x.title = 'Kısayolu kaldır';
      x.addEventListener('click', function (ev) {
        ev.preventDefault(); ev.stopPropagation();
        var list = load(); list.splice(idx, 1); save(list); render();
      });
      a.appendChild(x); a.appendChild(dot); a.appendChild(name);
      box.appendChild(a);
    });
    var add = document.createElement('button');
    add.className = 'card add';
    add.innerHTML = '<span class="dot">+</span><span>Kısayol ekle</span>';
    add.addEventListener('click', function () {
      var url = prompt('Adres (ör. https://ornek.com)');
      if (!url) return;
      if (!/^https?:\/\//i.test(url)) url = 'https://' + url;
      var name = prompt('Ad (boş bırakılabilir)') || host(url);
      var list = load();
      list.push({ n: name, u: url });
      save(list); render();
    });
    box.appendChild(add);
  }
  render();
})();
</script>
</body></html>"#;

fn newtab_url() -> String {
    let dir = std::env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        })
        .join("rastium");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("newtab.html");
    let _ = std::fs::write(&path, NEWTAB_HTML);
    format!("file://{}", path.display())
}

pub fn new_tab(url: Option<&str>) {
    let url = url.map(str::to_owned).unwrap_or_else(newtab_url);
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
    apply_frame_rates();
}

/// Arka plan sekmeleri saniyede 2 kare çizer: CPU ve bellek dalgalanması düşer.
fn apply_frame_rates() {
    let active = STATE.with(|s| s.borrow().ui.as_ref().and_then(|u| u.active));
    let browsers: Vec<(u64, Browser)> = STATE.with(|s| {
        s.borrow()
            .browsers
            .iter()
            .map(|(id, b)| (*id, b.clone()))
            .collect()
    });
    for (id, browser) in browsers {
        if let Some(host) = browser.host() {
            let rate = if Some(id) == active {
                ACTIVE_FPS.load(Ordering::Relaxed)
            } else {
                1
            };
            host.set_windowless_frame_rate(rate);
        }
    }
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

    // Gizli sekmenin alanı 1x1 olur; o boyutta tarayıcı kurmak anlamsız.
    // Sekme görünür olduğunda (select) yeniden denenecek.
    let is_active = STATE.with(|s| {
        s.borrow()
            .ui
            .as_ref()
            .is_some_and(|u| u.active == Some(tab_id))
    });
    if alloc.width() <= 1 || alloc.height() <= 1 {
        if is_active {
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(50), move || {
                ensure_browser(tab_id)
            });
        }
        return;
    }

    // OSR: pencere oluşturulmaz; çizim belleğe yapılır ve GTK üzerine basılır.
    let info = WindowInfo {
        runtime_style: RuntimeStyle::ALLOY,
        ..Default::default()
    }
    .set_as_windowless(xid);

    let mut client = RastiumClient::new();
    let fps: i32 = std::env::var("RASTIUM_FPS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(30);
    let settings = BrowserSettings {
        background_color: 0xFF20_2124,
        // OSR'de kare üretimi CPU'ya düşer; varsayılan 30 fps.
        windowless_frame_rate: fps,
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
        "[rastium] sekme {tab_id}: oluşturma istendi ata={xid} ({pos_x},{pos_y}) {}x{}",
        alloc.width(),
        alloc.height()
    );
}

pub fn navigate_active(url: &str) {
    let url = normalize_input(url);
    let tab_id = STATE.with(|s| {
        let mut st = s.borrow_mut();
        let ui = st.ui.as_mut()?;
        let id = ui.active?;
        ui.set_url(id, &url);
        Some(id)
    });
    let tab_id = match tab_id {
        Some(id) => id,
        None => return,
    };
    ensure_browser(tab_id);
    with_browser(tab_id, |browser| {
        if let Some(frame) = browser.main_frame() {
            frame.load_url(Some(&CefString::from(url.as_str())));
        }
    });
}

thread_local! {
    /// Son kapatılan sekmelerin adresleri (Ctrl+Shift+T ile geri açılır).
    static CLOSED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub fn close_tab(id: u64) {
    if let Some(url) = STATE.with(|s| {
        s.borrow()
            .ui
            .as_ref()
            .and_then(|u| u.tabs.iter().find(|t| t.id == id).map(|t| t.url.clone()))
    }) && !url.contains("/rastium/newtab.html")
    {
        CLOSED.with(|c| {
            let mut c = c.borrow_mut();
            c.push(url);
            if c.len() > 25 {
                c.remove(0);
            }
        });
    }
    close_tab_inner(id);
}

fn close_tab_inner(id: u64) {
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

fn env_u64(key: &str, default: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// Sekme politikası: boşta kalanları ve eşzamanlı sınırı aşanları askıya al.
fn apply_policy() {
    let idle_secs = env_u64("RASTIUM_IDLE_SECS", 300);
    let max_live = env_u64("RASTIUM_MAX_LIVE", 4) as usize;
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
        let idle_secs_ago = now.saturating_duration_since(last).as_secs();
        let idle = idle_secs_ago >= idle_secs;
        let over_capacity = remaining > max_live;
        if idle || over_capacity {
            eprintln!(
                "[askıya] sekme {id}: boşta={idle_secs_ago}s eşik={idle_secs}s kapasite={over_capacity}"
            );
            suspend_tab(id);
            remaining -= 1;
        }
    }
}

fn start_tab_timer() {
    gtk::glib::timeout_add_local(std::time::Duration::from_secs(5), || {
        apply_policy();
        let paints = PAINTS.swap(0, Ordering::Relaxed);
        if std::env::var("RASTIUM_DEBUG").as_deref() == Ok("1") {
            eprintln!("[tanı] 5 sn'de {paints} kare ({} fps)", paints / 5);
        }
        gtk::glib::ControlFlow::Continue
    });
}

fn cycle_tab(forward: bool) {
    let ids = STATE.with(|s| {
        s.borrow()
            .ui
            .as_ref()
            .map(|u| (u.tabs.iter().map(|t| t.id).collect::<Vec<_>>(), u.active))
    });
    let Some((ids, active)) = ids else { return };
    if ids.len() < 2 {
        return;
    }
    let pos = active
        .and_then(|a| ids.iter().position(|&x| x == a))
        .unwrap_or(0);
    let next = if forward {
        (pos + 1) % ids.len()
    } else {
        (pos + ids.len() - 1) % ids.len()
    };
    activate_tab(ids[next]);
}

fn wire_shortcuts() {
    let Some(window) = STATE.with(|s| s.borrow().ui.as_ref().map(|u| u.window.clone())) else {
        return;
    };
    window.connect_key_press_event(|_, event| {
        let state = event.state();
        let ctrl = state.contains(gtk::gdk::ModifierType::CONTROL_MASK);
        let shift = state.contains(gtk::gdk::ModifierType::SHIFT_MASK);
        let alt = state.contains(gtk::gdk::ModifierType::MOD1_MASK);
        let key = event.keyval().name().and_then(|n| n.chars().next());

        if ctrl && event.keyval() == gtk::gdk::keys::constants::Tab {
            cycle_tab(!shift);
            return gtk::glib::Propagation::Stop;
        }
        if (ctrl && key == Some('r')) || event.keyval() == gtk::gdk::keys::constants::F5 {
            with_active_browser(|browser| browser.reload());
            return gtk::glib::Propagation::Stop;
        }
        if alt {
            match key {
                Some('l') => {
                    with_active_browser(|browser| browser.go_back());
                    return gtk::glib::Propagation::Stop;
                }
                Some('r') => {
                    with_active_browser(|browser| browser.go_forward());
                    return gtk::glib::Propagation::Stop;
                }
                _ => {}
            }
        }
        if !ctrl {
            return gtk::glib::Propagation::Proceed;
        }
        match key {
            Some('t') | Some('T') if shift => {
                let url = CLOSED.with(|c| c.borrow_mut().pop());
                if let Some(url) = url {
                    new_tab(Some(&url));
                }
                gtk::glib::Propagation::Stop
            }
            Some('t') => {
                new_tab(None);
                gtk::glib::Propagation::Stop
            }
            Some('w') => {
                let active = STATE.with(|s| s.borrow().ui.as_ref().and_then(|u| u.active));
                if let Some(id) = active {
                    close_tab(id);
                }
                gtk::glib::Propagation::Stop
            }
            Some('l') => {
                let entry = STATE.with(|s| s.borrow().ui.as_ref().map(|u| u.url_entry.clone()));
                if let Some(entry) = entry {
                    entry.grab_focus();
                    entry.select_region(0, -1);
                }
                gtk::glib::Propagation::Stop
            }
            Some('d') => {
                if let Some((url, title)) = current_page() {
                    let _ = add_bookmark(&url, &title);
                }
                gtk::glib::Propagation::Stop
            }
            _ => gtk::glib::Propagation::Proceed,
        }
    });
}

/// Etkileşimde kare hızını yükselt, 1,5 sn sonra düşür.
fn boost_fps() {
    ACTIVE_FPS.store(30, Ordering::Relaxed);
    apply_frame_rates();
    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(1500), || {
        ACTIVE_FPS.store(3, Ordering::Relaxed);
        apply_frame_rates();
    });
}

/// Görünüm boyutu değişti: CEF'e yeni ölçüyü bildir (OSR yeniden çizer).
pub fn set_view_size(width: i32, height: i32) {
    if width <= 0 || height <= 0 {
        return;
    }
    if width <= 8 || height <= 8 {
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
    boost_fps();
    with_browser(tab_id, |browser| {
        if let Some(host) = browser.host() {
            let event = MouseEvent { x, y, modifiers: 0 };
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

/// GDK tuş olayını CEF'e çevirir (OSR'de pencere yok).
pub fn key_event(tab_id: u64, ev: &gtk::gdk::EventKey, down: bool) {
    boost_fps();
    let keyval = ev.keyval();
    let text = keyval.to_unicode();
    let vk = vk_for(keyval);
    let mods = modifiers(ev.state());

    let base = KeyEvent {
        size: std::mem::size_of::<KeyEvent>(),
        type_: if down {
            KeyEventType::KEYDOWN
        } else {
            KeyEventType::KEYUP
        },
        modifiers: mods,
        windows_key_code: vk,
        native_key_code: 0,
        is_system_key: 0,
        character: 0,
        unmodified_character: 0,
        focus_on_editable_field: 0,
    };

    with_browser(tab_id, |browser| {
        if let Some(host) = browser.host() {
            host.send_key_event(Some(&base));
            if down && let Some(ch) = text.filter(|c| !c.is_control()) {
                let mut char_event = base.clone();
                char_event.type_ = KeyEventType::CHAR;
                char_event.character = ch as u16;
                char_event.unmodified_character = ch as u16;
                host.send_key_event(Some(&char_event));
            }
        }
    });
}

fn modifiers(state: gtk::gdk::ModifierType) -> u32 {
    let mut out = 0u32;
    if state.contains(gtk::gdk::ModifierType::SHIFT_MASK) {
        out |= 1 << 1;
    }
    if state.contains(gtk::gdk::ModifierType::CONTROL_MASK) {
        out |= 1 << 2;
    }
    if state.contains(gtk::gdk::ModifierType::MOD1_MASK) {
        out |= 1 << 3;
    }
    out
}

/// GDK keyval -> Windows sanal tuş kodu (CEF bunu bekler).
fn vk_for(keyval: gtk::gdk::keys::Key) -> i32 {
    use gtk::gdk::keys::constants as kv;
    if keyval == kv::Return || keyval == kv::KP_Enter {
        return 13;
    }
    if keyval == kv::BackSpace {
        return 8;
    }
    if keyval == kv::Tab || keyval == kv::ISO_Left_Tab {
        return 9;
    }
    if keyval == kv::Escape {
        return 27;
    }
    if keyval == kv::space {
        return 32;
    }
    if keyval == kv::Home {
        return 36;
    }
    if keyval == kv::End {
        return 35;
    }
    if keyval == kv::Page_Up {
        return 33;
    }
    if keyval == kv::Page_Down {
        return 34;
    }
    if keyval == kv::Delete {
        return 46;
    }
    if keyval == kv::Left {
        return 37;
    }
    if keyval == kv::Up {
        return 38;
    }
    if keyval == kv::Right {
        return 39;
    }
    if keyval == kv::Down {
        return 40;
    }
    match keyval.to_unicode() {
        Some(c) if c.is_ascii_alphabetic() => c.to_ascii_uppercase() as i32,
        Some(c) if c.is_ascii_digit() => c as i32,
        _ => 0,
    }
}

pub fn wheel_event(tab_id: u64, x: i32, y: i32, delta_x: i32, delta_y: i32) {
    boost_fps();
    with_browser(tab_id, |browser| {
        if let Some(host) = browser.host() {
            let event = MouseEvent { x, y, modifiers: 0 };
            host.send_mouse_wheel_event(Some(&event), delta_x, delta_y);
        }
    });
}

/// Sağ paneli verilen sayfada açar (menü ve test kancası için).
pub fn open_panel(page: crate::panel::PanelPage) {
    STATE.with(|s| {
        if let Some(ui) = s.borrow().ui.as_ref() {
            ui.panel_view.open(page);
        }
    });
}

pub fn on_window_destroy(_window: &gtk::Window) {
    save_session();
    if use_cef_loop() {
        cef::quit_message_loop();
    } else {
        gtk::main_quit();
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_hosts_and_queries() {
        assert_eq!(normalize_input("example.org"), "https://example.org");
        assert_eq!(normalize_input("https://a.test/x"), "https://a.test/x");
        assert_eq!(normalize_input("about:blank"), "about:blank");
        assert!(normalize_input("rust tarayıcı").starts_with("https://duckduckgo.com/?q="));
        assert_eq!(normalize_input("  "), "about:blank");
    }

    #[test]
    fn urlencodes_turkish_text() {
        assert_eq!(urlencode("çok güzel"), "%C3%A7ok+g%C3%BCzel");
    }

    #[test]
    fn unique_path_appends_counter() {
        let dir = std::env::temp_dir().join(format!("rastium-dl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let first = unique_path(&dir, "dosya.txt");
        assert_eq!(first.file_name().unwrap(), "dosya.txt");
        std::fs::write(&first, b"x").unwrap();
        let second = unique_path(&dir, "dosya.txt");
        assert_eq!(second.file_name().unwrap(), "dosya (1).txt");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn vk_mapping_covers_common_keys() {
        use gtk::gdk::keys::constants as kv;
        assert_eq!(vk_for(kv::Return), 13);
        assert_eq!(vk_for(kv::BackSpace), 8);
        assert_eq!(vk_for(kv::space), 32);
        assert_eq!(vk_for(kv::Escape), 27);
        assert_eq!(vk_for(kv::Left), 37);
    }
}

wrap_app! {
    pub struct RastiumApp;

    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(RastiumBrowserProcessHandler::new())
        }
    }
}

wrap_browser_process_handler! {
    struct RastiumBrowserProcessHandler;

    impl BrowserProcessHandler {
        fn on_schedule_message_pump_work(&self, delay_ms: i64) {
            schedule_pump(delay_ms);
        }
    }
}

wrap_client! {
    struct RastiumClient;

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(RastiumLifeSpanHandler::new())
        }

        fn display_handler(&self) -> Option<DisplayHandler> {
            Some(RastiumDisplayHandler::new())
        }

        fn render_handler(&self) -> Option<RenderHandler> {
            Some(RastiumRenderHandler::new())
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(RastiumLoadHandler::new())
        }

        fn request_handler(&self) -> Option<RequestHandler> {
            Some(RastiumRequestHandler::new())
        }

        fn download_handler(&self) -> Option<DownloadHandler> {
            Some(RastiumDownloadHandler::new())
        }
    }
}

wrap_life_span_handler! {
    struct RastiumLifeSpanHandler;

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            let Some(browser) = browser else { return };
            let browser_id = browser.identifier();
            let (tab_id, _pos, url) = STATE.with(|s| {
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
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            // Popup yerine yeni sekmede aç; OSR'de ayrı pencere yok.
            let url = target_url.map(CefString::to_string).unwrap_or_default();
            if url.starts_with("http") {
                gtk::glib::idle_add_local_once(move || new_tab(Some(&url)));
                return 1;
            }
            0
        }

        fn do_close(&self, _browser: Option<&mut Browser>) -> i32 {
            0
        }

        fn on_before_close(&self, browser: Option<&mut Browser>) {
            let Some(browser) = browser else { return };
            let browser_id = browser.identifier();
            apply_frame_rates();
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

wrap_download_handler! {
    struct RastiumDownloadHandler;

    impl DownloadHandler {
        fn can_download(
            &self,
            _browser: Option<&mut Browser>,
            _url: Option<&CefString>,
            _request_method: Option<&CefString>,
        ) -> ::std::os::raw::c_int {
            1
        }

        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            _download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> ::std::os::raw::c_int {
            let name = suggested_name
                .map(CefString::to_string)
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "indirilen".to_owned());
            let dir = download_dir();
            let _ = std::fs::create_dir_all(&dir);
            let path = unique_path(&dir, &name);
            eprintln!("[indirme] {}", path.display());
            if let Some(callback) = callback {
                callback.cont(Some(&CefString::from(path.to_string_lossy().as_ref())), 0);
            }
            1
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            _callback: Option<&mut DownloadItemCallback>,
        ) {
            if let Some(item) = download_item
                && item.is_complete() == 1
            {
                eprintln!("[indirme] tamamlandı");
            }
        }
    }
}

fn download_dir() -> std::path::PathBuf {
    if let Some(dir) = std::env::var_os("XDG_DOWNLOAD_DIR") {
        return std::path::PathBuf::from(dir);
    }
    std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Downloads")
}

fn unique_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let path = std::path::Path::new(name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("indirilen");
    let ext = path.extension().and_then(|s| s.to_str());
    for i in 1..1000 {
        let file = match ext {
            Some(ext) => format!("{stem} ({i}).{ext}"),
            None => format!("{stem} ({i})"),
        };
        let candidate = dir.join(file);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(name)
}

wrap_request_handler! {
    struct RastiumRequestHandler;

    impl RequestHandler {
        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            _is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            Some(RastiumResourceHandler::new())
        }
    }
}

wrap_resource_request_handler! {
    struct RastiumResourceHandler;

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(request) = request else { return ReturnValue::CONTINUE };
            let url = CefString::from(&request.url()).to_string();
            let source = CefString::from(&request.referrer_url()).to_string();
            let source = (!source.is_empty()).then_some(source.as_str());
            if adblock_blocks(&url, source) {
                return ReturnValue::CANCEL;
            }
            ReturnValue::CONTINUE
        }
    }
}

wrap_load_handler! {
    struct RastiumLoadHandler;

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            _browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            _can_go_back: ::std::os::raw::c_int,
            _can_go_forward: ::std::os::raw::c_int,
        ) {
            if is_loading != 0 {
                boost_fps();
            } else {
                ACTIVE_FPS.store(3, Ordering::Relaxed);
                apply_frame_rates();
            }
        }

        fn on_load_end(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _http_status_code: ::std::os::raw::c_int,
        ) {
            let Some(frame) = frame else { return };
            let url = CefString::from(&frame.url()).to_string();
            let Some(engine) = adblock_engine() else { return };
            let selectors = engine.cosmetic_selectors(&url);
            if selectors.is_empty() {
                return;
            }
            let css = selectors
                .iter()
                .map(|s| format!("{s}{{display:none !important}}"))
                .collect::<Vec<_>>()
                .join("\n");
            let css = css.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', " ");
            let code = format!(
                "(function(){{var s=document.createElement('style');s.textContent=\"{css}\";document.documentElement.appendChild(s);}})();"
            );
            frame.execute_java_script(
                Some(&CefString::from(code.as_str())),
                Some(&CefString::from(url.as_str())),
                0,
            );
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
    struct RastiumRenderHandler;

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
            PAINTS.fetch_add(1, Ordering::Relaxed);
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
                    if frame.pixels.len() == pixels.len() {
                        frame.pixels.copy_from_slice(&pixels);
                    } else {
                        frame.pixels = pixels;
                    }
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
    struct RastiumDisplayHandler;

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
            if url.starts_with("http") {
                record_visit(&url, "");
            }
            schedule_pump(0);
        }
    }
}
