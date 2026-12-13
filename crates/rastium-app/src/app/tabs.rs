//! Sekme ↔ CEF tarayıcısı eşlemesi, gezinme ve askıya alma politikası.
//!
//! Tarayıcı oluşturma iki aşamalıdır: sekme önce kuyruğa girer (`pending_*`),
//! CEF `on_after_created` geri çağırmasında kimliği bağlar. Askıya alınan
//! sekmenin tarayıcısı kapatılır, karesi küçültülerek önizleme korunur.

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::atomic::Ordering;

use cef::*;
use gtk::prelude::*;

use super::handlers::RastiumClient;
use super::render::{FRAMES, PAINTS, apply_frame_rates, shrink_frame, use_gpu_osr};
use super::settings::settings;
use super::{STATE, quit_app, with_browser};

// ---------------------------------------------------------------- sekmeler

/// Yeni sekme sayfasında gösterilen gömülü Rustium logosu (`128x128` PNG).
const NEWTAB_LOGO_PNG: &[u8] = include_bytes!("../../../../packaging/linux/rastium-128.png");

/// Yeni sekme sayfası (yerel HTML): arama kutusu ve kısayollar.
const NEWTAB_HTML: &str = r#"<!doctype html>
<html lang="tr"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<link rel="icon" type="image/png" href="logo.png">
<title>Yeni sekme</title>
<style>
  :root { color-scheme: dark; }
  * { box-sizing: border-box; }
  body { margin:0; min-height:100vh; display:flex; flex-direction:column;
         align-items:center; padding-top:14vh; gap:24px;
         background:#202124; color:#e8eaed;
         font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif; }
  .brand { display:flex; flex-direction:column; align-items:center; gap:12px; }
  .brand img { width:92px; height:92px; display:block; }
  h1 { font-size:40px; font-weight:600; letter-spacing:-1px; margin:0; }
  h1 span { color:#e06c75; }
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
  <div class="brand">
    <img src="logo.png" alt="Rustium" width="92" height="92">
    <h1>Rus<span>tium</span></h1>
  </div>
  <form onsubmit="event.preventDefault();var q=this.q.value.trim();if(!q)return;var addr=q.indexOf('://')>=0||q.indexOf('localhost')===0||(!/\s/.test(q)&&q.indexOf('.')>=0);if(addr){location.href=/^[a-z][a-z0-9+.-]*:\/\//i.test(q)?q:'https://'+q;}else{location.href='https://duckduckgo.com/?q='+encodeURIComponent(q);}">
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

pub(super) fn newtab_url() -> String {
    // Yeni sekme sayfası süreç başına bir kez yazılır.
    static NEWTAB_URL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NEWTAB_URL
        .get_or_init(|| {
            let dir = std::env::var_os("XDG_CACHE_HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| {
                    std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                        .join(".cache")
                })
                .join("rastium");
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join("logo.png"), NEWTAB_LOGO_PNG);
            let path = dir.join("newtab.html");
            let _ = std::fs::write(&path, NEWTAB_HTML);
            format!("file://{}", path.display())
        })
        .clone()
}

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
        // Arama motoru ayardan gelir; `{query}` yer tutucusu yoksa
        // DuckDuckGo'ya düşülür.
        let engine = settings().search_engine;
        if engine.contains("{query}") {
            engine.replace("{query}", &urlencode(text))
        } else {
            format!("https://duckduckgo.com/?q={}", urlencode(text))
        }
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

thread_local! {
    /// Son kapatılan sekmelerin adresleri (Ctrl+Shift+T ile geri açılır).
    pub(super) static CLOSED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

thread_local! {
    /// Askıdan dönen sekmeler: kaydırma konumu yalnızca bu ilk yüklemede geri
    /// verilir. Her gezinmede geri vermek, yeni sayfayı eski sayfanın
    /// kaydırma konumunda açardı.
    pub(super) static RESUME_SCROLL: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
}

// ---------------------------------------------------------------- gezinme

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
    // Önceki etkin sekme: yeni sekme öne geçtikten sonra belleği kırpılır.
    let prev_active = STATE.with(|s| s.borrow().ui.as_ref().and_then(|u| u.active));
    STATE.with(|s| {
        if let Some(ui) = s.borrow_mut().ui.as_mut() {
            ui.select(id);
        }
    });
    ensure_browser(id);
    // Gezinme düğmeleri seçilen sekmenin geçmişini göstersin. Tarayıcı
    // askıdaysa (veya henüz kurulmadıysa) ikisi de pasif kalır; canlı
    // tarayıcı geldiğinde yükleme durumu geri çağırması düzeltir.
    let browser = STATE.with(|s| s.borrow().browsers.get(&id).cloned());
    let (back, forward) = match browser {
        Some(browser) => (browser.can_go_back() != 0, browser.can_go_forward() != 0),
        None => (false, false),
    };
    STATE.with(|s| {
        if let Some(ui) = s.borrow().ui.as_ref() {
            ui.set_nav_state(back, forward);
        }
    });
    apply_frame_rates();
    // Arkada kalan sekme artık çizmiyor: CEF'e görünmez olduğu hemen
    // bildirilir (GPU kompozitör karoları derhal düşer), OSR karesi askıya
    // alınmayı beklemeden ~250 KB'a indirilir ve agresif kırpma açıksa
    // renderer'ında çöp toplama / bellek baskısı bildirimi tetiklenir.
    if let Some(prev) = prev_active
        && prev != id
    {
        super::render::set_tab_visibility(prev, false);
        shrink_frame(prev);
        trim_background_tab(prev);
    }
    // Yeni etkin sekme hemen görünür yapılır ve geçersiz kılınır: odak
    // değişiminde kare temiz biçimde yeniden çizilir. Burada hiçbir STATE
    // ödüncü açık değil; tarayıcı yoksa çağrı sessizce atlanır.
    super::render::set_tab_visibility(id, true);
    // Rozet yeni etkin sekmeyi göstersin; burada hiçbir STATE ödüncü açık
    // değil, tazeleme kendi ödünçlerini kendisi alır.
    super::refresh_shield_badge();
}

/// Sekmenin CEF tarayıcısı yoksa kurar (askıdan dönüş de buradan geçer).
pub fn ensure_browser(tab_id: u64) {
    let ready = STATE.with(|s| s.borrow().cef_ready);
    if !ready {
        return;
    }

    let (area, url, exists) = STATE.with(|s| {
        let st = s.borrow();
        // Oluşturma isteği verilmiş ama tarayıcı henüz gelmemiş olabilir:
        // iki kez istemek aynı sekme için iki tarayıcı üretiyordu.
        let exists = st.browsers.contains_key(&tab_id) || st.pending_set.contains(&tab_id);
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
    // Paylaşımlı doku yolu yalnızca RASTIUM_GPU_OSR=1 iken denenir; varsayılan
    // yol CPU OSR'dir (kareler on_paint ile belleğe çizilir).
    let info = WindowInfo {
        runtime_style: RuntimeStyle::ALLOY,
        shared_texture_enabled: i32::from(use_gpu_osr()),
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
        st.pending_queue.push_back(tab_id);
        st.pending_set.insert(tab_id);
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
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.pending_set.remove(&tab_id);
            st.pending_queue.retain(|&id| id != tab_id);
        });
        return;
    }
    eprintln!(
        "[rustium] sekme {tab_id}: oluşturma istendi ata={xid} ({pos_x},{pos_y}) {}x{}",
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

// ------------------------------------------------------- sekme bağlam menüsü

/// Sekme bağlam menüsü için anlık durum: (sabitlendi, sessiz, uyutuldu, etkin).
///
/// Menü etiketleri ve etkinliği buradan türetilir; ui.rs GTK tarafını
/// bilmek zorunda kalmadan doğru metni gösterir. Sekme yoksa None.
pub fn tab_context_info(id: u64) -> Option<(bool, bool, bool, bool)> {
    STATE.with(|s| {
        let st = s.borrow();
        let ui = st.ui.as_ref()?;
        let tab = ui.tabs.iter().find(|t| t.id == id)?;
        Some((tab.pinned, tab.muted, tab.suspended, ui.active == Some(id)))
    })
}

/// Sekmenin sabitlenme durumunu çevirir.
pub fn toggle_pin_tab(id: u64) {
    let pinned = STATE.with(|s| {
        s.borrow()
            .ui
            .as_ref()
            .and_then(|ui| ui.tabs.iter().find(|t| t.id == id))
            .map(|t| t.pinned)
    });
    let Some(pinned) = pinned else { return };
    STATE.with(|s| {
        if let Some(ui) = s.borrow_mut().ui.as_mut() {
            ui.set_tab_pinned(id, !pinned);
        }
    });
}

/// Sekmenin sesini kısar/açar.
///
/// Durum STATE içinde okunur, yeni değer STATE ödüncü bırakıldıktan sonra
/// CEF'e bildirilir: CEF çağrısı geri çağırma tetiklerse aynı RefCell
/// ödüncü panik üretirdi.
pub fn toggle_mute_tab(id: u64) {
    let muted = STATE.with(|s| {
        s.borrow()
            .ui
            .as_ref()
            .and_then(|ui| ui.tabs.iter().find(|t| t.id == id))
            .map(|t| t.muted)
    });
    let Some(muted) = muted else { return };
    let new_muted = !muted;
    STATE.with(|s| {
        if let Some(ui) = s.borrow_mut().ui.as_mut() {
            ui.set_tab_muted(id, new_muted);
        }
    });
    with_browser(id, |browser| {
        if let Some(host) = browser.host() {
            host.set_audio_muted(i32::from(new_muted));
        }
    });
}

/// Etkin olmayan, sabitlenmemiş ve canlı bir sekmeyi elle uyutur.
pub fn suspend_tab_manual(id: u64) {
    let eligible = STATE.with(|s| {
        let st = s.borrow();
        let Some(ui) = st.ui.as_ref() else {
            return false;
        };
        let Some(tab) = ui.tabs.iter().find(|t| t.id == id) else {
            return false;
        };
        // Etkin sekme görünürken boşaltılırsa ekran boşalır; sabitlenmiş
        // sekme de kullanıcı sözüyle korunuyor.
        ui.active != Some(id) && !tab.pinned && st.browsers.contains_key(&id)
    });
    if eligible {
        suspend_tab(id);
    }
}

/// Sabitlenmemiş sekmeyi kapatır (orta tık; sabitlenmiş sekme korunur).
pub fn close_tab_if_unpinned(id: u64) {
    let unpinned = STATE.with(|s| {
        s.borrow()
            .ui
            .as_ref()
            .and_then(|ui| ui.tabs.iter().find(|t| t.id == id))
            .is_some_and(|t| !t.pinned)
    });
    if unpinned {
        close_tab(id);
    }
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
        st.pending_set.remove(&id);
        st.pending_queue.retain(|&x| x != id);
        if let Some(ui) = st.ui.as_mut() {
            ui.remove_tab(id);
        }
    });
    // Kapanan sekmenin OSR karesini bırak: aksi hâlde bellek sızar.
    FRAMES.with(|f| f.borrow_mut().remove(&id));
    RESUME_SCROLL.with(|r| {
        r.borrow_mut().remove(&id);
    });
    // Hiç sekme kalmadıysa uygulamadan çık.
    let empty = STATE.with(|s| s.borrow().ui.as_ref().is_some_and(|u| u.tabs.is_empty()));
    if empty {
        quit_app();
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
        if let Some(ui) = st.ui.as_mut() {
            ui.set_tab_suspended(id, true);
        }
    });
    // Kare bellekte kalır ama küçültülür: sekme boş ekran yerine son
    // görüntüsünün önizlemesini gösterir, bellek ise ~16 kat düşer.
    shrink_frame(id);
}

// ------------------------------------------------------- askıya alma politikası

/// Sekme politikası: rastium-core'un askıya alma sırasını birebir izler.
///
/// Sıra: (1) boşta kalanlar, (2) bellek bütçesi, (3) eşzamanlı canlı sınırı.
/// Aktif sekme aday değildir; adaylar en eski `last_active` önce olacak
/// biçimde sıralanır.
fn apply_policy() {
    let mut policy = settings().suspend_policy();
    // RASTIUM_AUTO_BUDGET=1: bütçe ayarlanmadıysa makinenin toplam RAM'inden
    // makul bir bütçe türet. Açıkça verilen bütçe her zaman kazanır.
    if policy.memory_budget.is_none() && std::env::var("RASTIUM_AUTO_BUDGET").as_deref() == Ok("1")
    {
        policy.memory_budget = rastium_core::memory::system_total_ram_bytes()
            .map(rastium_core::memory::recommended_memory_budget_mb)
            .map(|mb| mb * 1024 * 1024);
    }
    let now = std::time::Instant::now();

    let (mut live, active_live, protected) = STATE.with(|s| {
        let st = s.borrow();
        let Some(ui) = st.ui.as_ref() else {
            return (Vec::new(), false, 0);
        };
        let mut live: Vec<(u64, std::time::Instant)> = Vec::new();
        let mut active_live = false;
        let mut protected = 0usize;
        for tab in &ui.tabs {
            if !st.browsers.contains_key(&tab.id) {
                continue;
            }
            if Some(tab.id) == ui.active {
                active_live = true;
            } else if tab.pinned || tab.playing_media || tab.form_dirty {
                // Kullanıcı sözü ve sayfa durumu korunur: sabitlenmiş sekme,
                // ses/video oynatan sekme ve kaydedilmemiş formu olan sekme.
                protected += 1;
            } else if settings().is_domain_protected(&tab.url) {
                // never_suspend_domains: alan adı bazlı koruma listesi.
                protected += 1;
            } else {
                live.push((tab.id, tab.last_active));
            }
        }
        (live, active_live, protected)
    });

    // Adaylar: en önce eski olanlar (kalanlar da bu sırayla kalır).
    live.sort_by_key(|(_, last)| *last);
    // Korunan sekmeler aday değildir ama canlı sayılır: kapasite ve bütçe
    // hesabı gerçek canlı sekme sayısını görsün.
    let total_live = live.len() + protected + usize::from(active_live);
    let mut remaining = total_live;
    let mut candidates: Vec<u64> = Vec::new();

    // 1) Boşta kalanlar.
    for (id, last) in live {
        let idle_secs_ago = now.saturating_duration_since(last);
        if idle_secs_ago >= policy.idle {
            eprintln!(
                "[askıya] sekme {id}: boşta={}s eşik={}s",
                idle_secs_ago.as_secs(),
                policy.idle.as_secs()
            );
            suspend_tab(id);
            remaining -= 1;
        } else {
            candidates.push(id);
        }
    }

    // 2) Bellek bütçesi. Sekme başına pay, ölçülen toplam PSS'in canlı sekme
    //    sayısına bölünmesiyle kaba biçimde tahmin edilir.
    if let Some(budget) = policy.memory_budget
        && !candidates.is_empty()
        && let Some(pss) = rastium_core::measure_tree(std::process::id())
            .ok()
            .map(|r| r.pss_bytes)
    {
        let per_tab = (pss / total_live.max(1) as u64).max(1);
        let mut estimate = pss;
        while estimate > budget && !candidates.is_empty() {
            let id = candidates.remove(0);
            eprintln!(
                "[askıya] sekme {id}: bütçe aşıldı ~{} MB / {} MB",
                estimate / (1024 * 1024),
                budget / (1024 * 1024)
            );
            suspend_tab(id);
            remaining -= 1;
            estimate = estimate.saturating_sub(per_tab);
        }
    }

    // 3) Eşzamanlı canlı sekme sınırı.
    while remaining > policy.max_live && !candidates.is_empty() {
        let id = candidates.remove(0);
        eprintln!(
            "[askıya] sekme {id}: kapasite (canlı={remaining}, sınır={})",
            policy.max_live
        );
        suspend_tab(id);
        remaining -= 1;
    }
}

pub(super) fn start_tab_timer() {
    gtk::glib::timeout_add_local(std::time::Duration::from_secs(5), || {
        apply_policy();
        let paints = PAINTS.swap(0, Ordering::Relaxed);
        if std::env::var("RASTIUM_DEBUG").as_deref() == Ok("1") {
            eprintln!("[tanı] 5 sn'de {paints} kare ({} fps)", paints / 5);
        }
        gtk::glib::ControlFlow::Continue
    });
}

pub(super) fn cycle_tab(forward: bool) {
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

/// Arka planda kalan sekmenin renderer'ında belleği kırpar.
///
/// Yalnızca `aggressive_background_trim` açıkken çalışır: DevTools üzerinden
/// V8 çöp toplama tetiklenir ve bellek baskısı bildirilir. Tarayıcı yoksa
/// (sekme askıda veya henüz kurulmadı) sessizce atlanır.
pub(super) fn trim_background_tab(id: u64) {
    if !settings().aggressive_background_trim {
        return;
    }
    with_browser(id, |browser| {
        if let Some(host) = browser.host() {
            let _ = host.send_dev_tools_message(Some(
                b"{\"id\":1,\"method\":\"HeapProfiler.collectGarbage\"}",
            ));
            let _ = host.send_dev_tools_message(Some(
                b"{\"id\":2,\"method\":\"Memory.simulatePressureNotification\",\"params\":{\"level\":\"moderate\"}}",
            ));
        }
    });
}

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
}
