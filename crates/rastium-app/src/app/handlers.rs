//! CEF geri çağırmaları (`wrap_*` sarmalayıcıları) ve sayfa durumu yoklaması.
//!
//! Sayfa durumu probu (medya oynuyor mu, form kirli mi, kaydırma konumu)
//! askıya alma kararını besler; konsola yazılan satır display handler'da
//! yakalanıp günlüğe düşmeden yutulur. Aynı yerde sekiz iş daha yürür: kalkan
//! durumuna göre istek engelleme ve sekme başına sayaç, kozmetik (görsel)
//! filtreleme, HTTPS-first yükseltmesi, izleme parametrelerinin temizlenmesi,
//! içerik frenleri (uzak yazı tipi ve üçüncü taraf medya engelleme), üçüncü
//! taraf çerezlerin engellenmesi, site izin istemleri (kamera, mikrofon,
//! konum, bildirim, pano) ve işleyici süreci çöktüğünde bilgilendirme
//! sayfasının gösterilmesi.
//!
//! İki iş parçacığı kuralı dosyanın tamamını biçimlendirir: CEF ağ (IO)
//! iş parçacığından çağrılan kancalar (`on_before_resource_load`,
//! `allow_cookie`) ne `STATE`'e ne `idle_add_local_once`'a dokunur; GTK
//! nesneleri yalnızca ana iş parçacığında kullanılır.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use cef::*;
use gtk::prelude::*;

use super::STATE;
use super::adblock::{adblock_blocks, adblock_engine, map_resource_type};
use super::render::{
    ACTIVE_FPS, PAINTS, apply_frame_rates, boost_fps, schedule_pump, shrink_frame,
};
use super::settings::{apply_memory_switches, settings};
use super::shield;
use super::storage::{
    get_site_permission, get_site_zoom, record_download, record_visit, set_site_permission,
    update_download, update_history_title, url_host,
};
use super::tabs::{RESUME_SCROLL, new_tab};

// ----------------------------------------------- sayfa durumu yoklaması

/// Probun konsola yazdığı satırın imzası (bkz. PAGE_STATE_PROBE_JS).
const PAGE_STATE_PREFIX: &str = "__RUSTIUM_STATE__:";

/// Konsol satırını (medya, kirli form, kaydırma x, kaydırma y) olarak çözer.
///
/// Beklenen biçim: media=0|1;dirty=0|1;sx=<i32>;sy=<i32>. Eksik ya da bozuk
/// alan varsa None: prob dışından gelen satırları yanlışlıkla işlemeyelim.
fn parse_page_state(msg: &str) -> Option<(bool, bool, i32, i32)> {
    let rest = msg.strip_prefix(PAGE_STATE_PREFIX)?;
    let mut media = None;
    let mut dirty = None;
    let mut sx = None;
    let mut sy = None;
    for part in rest.trim().split(';') {
        let (key, value) = part.split_once('=')?;
        match key.trim() {
            "media" => media = Some(value.trim() == "1"),
            "dirty" => dirty = Some(value.trim() == "1"),
            "sx" => sx = value.trim().parse::<i32>().ok(),
            "sy" => sy = value.trim().parse::<i32>().ok(),
            _ => return None,
        }
    }
    Some((media?, dirty?, sx?, sy?))
}

/// Öğe gizleyicinin (zapper) konsola yazdığı satırın imzası.
const ZAP_PREFIX: &str = "__RUSTIUM_ZAP__:";

/// Konsol satırından gizlenecek öğenin CSS seçicisini çıkarır.
///
/// Beklenen biçim: `__RUSTIUM_ZAP__:<seçici>`. Seçici kırpılır; boş seçici ya
/// da imzasız satır `None` döner, böylece sıradan konsol satırları siteye özel
/// kural sanılmaz.
fn parse_zapper_selector(msg: &str) -> Option<&str> {
    let selector = msg.strip_prefix(ZAP_PREFIX)?.trim();
    (!selector.is_empty()).then_some(selector)
}

/// Hafif sayfa durumu yoklayıcısı (yalnızca http/https ana çerçevede).
///
/// Üç bilgi askıya alma kararı için yeterli: ses/video oynuyor mu, form
/// kirli mi, sayfa nerede kaydırılmış. Prob window.__rustiumProbe ile bir kez
/// kurulur; her yüklemede yeniden çalıştırmak dinleyicileri çoğaltırdı.
/// Konsola yazılan satırı display handler yutar, günlüğe düşmez.
const PAGE_STATE_PROBE_JS: &str = r#"(function(){
  if (window.__rustiumProbe) { return; }
  window.__rustiumProbe = true;
  window.__rustiumDirty = false;
  function report() {
    var media = 0;
    var nodes = document.querySelectorAll('video,audio');
    for (var i = 0; i < nodes.length; i++) {
      if (!nodes[i].paused && !nodes[i].ended) { media = 1; break; }
    }
    console.log("__RUSTIUM_STATE__:media=" + media
      + ";dirty=" + (window.__rustiumDirty ? 1 : 0)
      + ";sx=" + (window.scrollX | 0)
      + ";sy=" + (window.scrollY | 0));
  }
  function onEdit(event) {
    var target = event.target;
    if (!target) { return; }
    var name = (target.tagName || '').toLowerCase();
    if (name === 'input' || name === 'textarea' || name === 'select'
        || target.isContentEditable) {
      window.__rustiumDirty = true;
    }
    report();
  }
  document.addEventListener('input', onEdit, true);
  document.addEventListener('change', onEdit, true);
  document.addEventListener('play', report, true);
  document.addEventListener('pause', report, true);
  document.addEventListener('ended', report, true);
  var pending = 0;
  window.addEventListener('scroll', function(){
    if (pending) { return; }
    pending = setTimeout(function(){ pending = 0; report(); }, 250);
  }, { capture: true, passive: true });
  report();
})();"#;

// ------------------------------------------- parmak izi ve GPC koruması

/// Parmak izi koruması betiği: GPC ve DNT sinyallerini sayfaya bildirir.
///
/// `Sec-GPC`/`DNT` başlıkları isteklerde taşınır; JavaScript tarafında da aynı
/// sinyaller görünmeli ki siteler bunları okuyabilsin. Değerler yalnızca tanım
/// değilse eklenir: sayfanın kendi tanımı varsa dokunulmaz. Betik her yüklemede
/// bir kez çalışır (`window.__rustiumAntiFingerprint` bekçisi).
const ANTI_FINGERPRINT_JS: &str = r#"(function(){
  if (window.__rustiumAntiFingerprint) { return; }
  window.__rustiumAntiFingerprint = true;
  // Tanımsız özellikleri yalnızca okunabilir erişimci olarak ekler.
  function tanimla(hedef, ad, deger) {
    if (!hedef) { return; }
    try {
      if (hedef[ad] !== undefined) { return; }
      Object.defineProperty(hedef, ad, {
        get: function () { return deger; },
        configurable: true,
        enumerable: true
      });
    } catch (e) { /* bazı çerçeveler tanıma izin vermez */ }
  }
  tanimla(navigator, 'globalPrivacyControl', true);
  tanimla(navigator, 'doNotTrack', '1');
})();"#;

// ------------------------------------------- kozmetik (görsel) filtreleme

/// Kozmetik DOM taramasının konsola yazdığı satırın imzası.
///
/// Satır `__RUSTIUM_DOM__:` ile başlar; display handler bu satırları günlüğe
/// düşürmeden yakalar (bkz. `RastiumDisplayHandler::on_console_message`).
const COSMETIC_SCAN_PREFIX: &str = "__RUSTIUM_DOM__:";

/// Sayfadaki sınıf ve kimlik değerlerini toplayan tarayıcı betiği.
///
/// Genel (`##.reklam`) kurallar ancak sayfada hangi sınıf/kimlik değerlerinin
/// bulunduğu bilinince seçiciye çevrilebilir; bu betik o listeyi toplayıp
/// konsola yazar. `window.__rustiumCosmetic` bekçisi betiğin aynı belgeye iki
/// kez kurulmasını engeller. İlk tarama hemen yapılır, sonrakiler 400 ms
/// geciktirilmiş `MutationObserver` ile gelir; toplam altı taramadan sonra
/// gözlemci kendini kapatır (sürekli değişen DOM tarayıcıyı yormasın).
const COSMETIC_DOM_SCAN_JS: &str = r#"(function(){
  if (window.__rustiumCosmetic) { return; }
  var MAX_SCANS = 6;
  var MAX_CLASS = 512;
  var MAX_ID = 256;
  var state = {
    scanned: 0,
    timer: 0,
    observer: null,
    stopped: false,
    seenClass: Object.create(null),
    seenId: Object.create(null)
  };
  window.__rustiumCosmetic = state;
  function stop() {
    state.stopped = true;
    if (state.observer) { state.observer.disconnect(); state.observer = null; }
  }
  function scan() {
    state.scanned += 1;
    var classes = [];
    var ids = [];
    var nodes = document.querySelectorAll('[class],[id]');
    for (var i = 0; i < nodes.length; i++) {
      var node = nodes[i];
      if (node.classList && classes.length < MAX_CLASS) {
        for (var j = 0; j < node.classList.length; j++) {
          var token = node.classList[j];
          if (token && !state.seenClass[token]) {
            state.seenClass[token] = 1;
            classes.push(token);
            if (classes.length >= MAX_CLASS) { break; }
          }
        }
      }
      if (node.getAttribute && ids.length < MAX_ID) {
        var kimlik = node.getAttribute('id');
        if (kimlik && !state.seenId[kimlik]) {
          state.seenId[kimlik] = 1;
          ids.push(kimlik);
        }
      }
    }
    if (classes.length > 0 || ids.length > 0) {
      console.log("__RUSTIUM_DOM__:" + JSON.stringify({ c: classes, i: ids }));
    }
    if (state.scanned >= MAX_SCANS) { stop(); }
  }
  function schedule() {
    if (state.stopped || state.timer) { return; }
    state.timer = setTimeout(function(){ state.timer = 0; scan(); }, 400);
  }
  scan();
  if (typeof MutationObserver === 'function' && document.documentElement) {
    state.observer = new MutationObserver(schedule);
    state.observer.observe(document.documentElement, { childList: true, subtree: true });
  }
})();"#;

/// DOM tarama satırını (sınıflar, kimlikler) olarak çözer.
///
/// Beklenen biçim: `__RUSTIUM_DOM__:{"c":[...],"i":[...]}`. Eksik alan boş
/// liste sayılır (`#[serde(default)]` karşılığı), boş dizeler atılır. JSON
/// bozuksa ya da dizi dışı/tür tutmayan bir değer varsa satırın tamamı
/// reddedilir: yabancı konsol satırları kozmetik kural sanılmasın.
///
/// Not: `rastium-app` doğrudan `serde` türetme bağımlılığı taşımadığı için
/// ayrıştırma `serde_json::Value` üzerinden yapılır; alanların varsayılanı ve
/// tür denetimi elle uygulanır.
fn parse_dom_tokens(msg: &str) -> Option<(Vec<String>, Vec<String>)> {
    let payload = msg.strip_prefix(COSMETIC_SCAN_PREFIX)?.trim();
    if payload.is_empty() {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(payload).ok()?;
    let object = value.as_object()?;
    let classes = dom_token_list(object.get("c"))?;
    let ids = dom_token_list(object.get("i"))?;
    Some((classes, ids))
}

/// JSON dizisini kırpılmış, boş olmayan dizelere çevirir.
///
/// Alan yoksa boş liste döner; değer dizi değilse veya bir öğe dize değilse
/// `None`: tür tutmayan tarama satırı bütünüyle geçersiz sayılır.
fn dom_token_list(value: Option<&serde_json::Value>) -> Option<Vec<String>> {
    let Some(value) = value else {
        return Some(Vec::new());
    };
    let items = value.as_array()?;
    let mut tokens = Vec::with_capacity(items.len().min(1024));
    for item in items {
        let token = item.as_str()?.trim();
        if !token.is_empty() {
            tokens.push(token.to_owned());
        }
    }
    Some(tokens)
}

/// Kozmetik seçicileri sayfaya `display: none !important` olarak enjekte eder.
///
/// Sayfada `id` ile eşleşen bir `<style>` varsa yeniden kullanılır, yoksa
/// `document.documentElement` altına oluşturulur. `append` true ise (DOM
/// taramasından gelen sonraki partiler) yeni CSS mevcut içeriğe bir satır
/// atlayarak eklenir; false ise (yükleme sonundaki alan adına özel seçiciler)
/// içerik baştan yazılır.
///
/// CSS elle kaçışlanmaz, JSON'a bırakılır: tırnak, ters bölü ve satır sonları
/// doğru kaçışlanır. U+2028/U+2029 geçerli JSON olduğu hâlde JS dizesini
/// bozduğu için ayrıca kaçışlanır.
fn inject_cosmetic_css(
    frame: &Frame,
    url: &str,
    selectors: &[String],
    style_id: &str,
    append: bool,
) {
    if selectors.is_empty() {
        return;
    }
    let css = selectors
        .iter()
        .map(|selector| format!("{selector}{{display:none !important}}"))
        .collect::<Vec<_>>()
        .join("\n");
    let Ok(css) = serde_json::to_string(&css) else {
        return;
    };
    let css = css
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    let Ok(style_id) = serde_json::to_string(style_id) else {
        return;
    };
    let append_flag = if append { 1 } else { 0 };
    // Betik bilerek tek satırda tutulur (`\` sürekliliği kaynakta satır
    // böler, JS tarafında boşluk bırakmaz): satır sonu kaçışı JS dizesini
    // bozmasın.
    let code = format!(
        "(function(){{var id={style_id};var css={css};\
         var s=document.getElementById(id);\
         if(!s){{s=document.createElement('style');s.id=id;document.documentElement.appendChild(s);}}\
         if({append_flag}){{s.textContent=s.textContent+'\\n'+css;}}else{{s.textContent=css;}}}})();"
    );
    frame.execute_java_script(
        Some(&CefString::from(code.as_str())),
        Some(&CefString::from(url)),
        0,
    );
}

// ------------------------------------------------------- CEF callbacks

wrap_app! {
    pub(super) struct RastiumApp;

    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(RastiumBrowserProcessHandler::new())
        }

        /// Alt süreçler kurulmadan önce komut satırı düzenlenebilir.
        ///
        /// Chromium anahtarları erken okuduğu için bu kanca, CEF başlatılırken
        /// (`initialize`) çağrılır; anahtarları başka yerde eklemek etkisizdir.
        fn on_before_command_line_processing(
            &self,
            _process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            let Some(command_line) = command_line else { return };
            apply_memory_switches(command_line);
        }
    }
}

wrap_browser_process_handler! {
    struct RastiumBrowserProcessHandler;

    impl BrowserProcessHandler {
        /// CEF bağlamı kuruldu: DNS ve proxy tercihleri ilk gezinmeden önce
        /// yazılır.
        ///
        /// Komut satırı anahtarları yalnızca başlangıçta okunur; kullanıcı
        /// ayarlarından gelen DNS/proxy modu burada tercih olarak da uygulanır.
        /// Global istek bağlamı bu noktada hazırdır.
        fn on_context_initialized(&self) {
            super::settings::apply_network_preferences(&settings());
        }

        fn on_schedule_message_pump_work(&self, delay_ms: i64) {
            schedule_pump(delay_ms);
        }
    }
}

wrap_client! {
    pub(super) struct RastiumClient;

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

        fn find_handler(&self) -> Option<FindHandler> {
            Some(RastiumFindHandler::new())
        }

        fn context_menu_handler(&self) -> Option<ContextMenuHandler> {
            Some(RastiumContextMenuHandler::new())
        }

        /// Sayfa izin istemleri (kamera, mikrofon, konum, bildirim, pano).
        fn permission_handler(&self) -> Option<PermissionHandler> {
            Some(RastiumPermissionHandler::new())
        }
    }
}

wrap_life_span_handler! {
    struct RastiumLifeSpanHandler;

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            let Some(browser) = browser else { return };
            let browser_id = browser.identifier();
            // İlk URL tarayıcı oluşturulurken verildi; burada yeniden
            // yüklemek ilk gezinmeyi iptal ediyor (ERR_ABORTED).
            let tab_id = STATE.with(|s| {
                let mut st = s.borrow_mut();
                let tab = st.pending_queue.pop_front();
                if let Some(id) = tab {
                    st.pending_set.remove(&id);
                }
                tab
            });
            let Some(tab_id) = tab_id else { return };
            // Sekme yeni canlandı: sessizlik durumu tarayıcıya uygulanmalı,
            // aksi hâlde askıdan dönen sekme sesi geri açıyordu. Askıdan
            // dönüş ayrıca kaydırma konumunun geri verileceği anlamına gelir.
            let (muted, resumed) = STATE.with(|s| {
                s.borrow()
                    .ui
                    .as_ref()
                    .and_then(|ui| ui.tabs.iter().find(|t| t.id == tab_id))
                    .map_or((false, false), |t| (t.muted, t.suspended))
            });
            if resumed {
                RESUME_SCROLL.with(|r| r.borrow_mut().insert(tab_id));
            }
            if let Some(host) = browser.host() {
                host.set_focus(1);
                host.was_resized();
                host.invalidate(PaintElementType::VIEW);
                if muted {
                    host.set_audio_muted(1);
                }
            }
            let browser = browser.clone();
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.by_browser.insert(browser_id, tab_id);
                st.browsers.insert(tab_id, browser);
                if let Some(ui) = st.ui.as_mut() {
                    ui.set_tab_suspended(tab_id, false);
                }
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
            // Tarayıcı gitti: host, engel sayacı ve bekleyen yükseltme
            // kayıtları da ölmeli, yoksa kimlik yeniden kullanılırsa eski
            // sayı rozete sızar.
            shield::remove_browser(browser_id);
            apply_frame_rates();
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                if let Some(tab_id) = st.by_browser.remove(&browser_id) {
                    st.browsers.remove(&tab_id);
                    if let Some(ui) = st.ui.as_mut() {
                        ui.set_tab_suspended(tab_id, true);
                    }
                    // Tarayıcı gitti ama kare küçültülerek tutulur: sekme
                    // askıda olduğu sürece boş ekran değil önizleme görünür.
                    // (Kapatılan sekmenin karesi close_tab_inner'da silinir.)
                    shrink_frame(tab_id);
                }
            });
        }
    }
}

// -------------------------------------------------------------- sayfada ara

wrap_find_handler! {
    struct RastiumFindHandler;

    impl FindHandler {
        /// Eşleşme sayacı yalnızca etkin sekmede tazelenir.
        ///
        /// CEF her sonuçta toplam eşleşme sayısını ve etkin sırayı verir;
        /// arka plan sekmesinde süren bir arama kullanıcının baktığı sayacı
        /// oynatmamalı.
        fn on_find_result(
            &self,
            browser: Option<&mut Browser>,
            _identifier: ::std::os::raw::c_int,
            count: ::std::os::raw::c_int,
            _selection_rect: Option<&Rect>,
            active_match_ordinal: ::std::os::raw::c_int,
            _final_update: ::std::os::raw::c_int,
        ) {
            let Some(browser) = browser else { return };
            let browser_id = browser.identifier();
            STATE.with(|s| {
                let st = s.borrow();
                let Some(tab_id) = st.tab_of(browser_id) else {
                    return;
                };
                let Some(ui) = st.ui.as_ref() else { return };
                if ui.active != Some(tab_id) {
                    return;
                }
                ui.set_find_result(active_match_ordinal, count);
            });
        }
    }
}

// ------------------------------------------------------------ bağlam menüsü

wrap_context_menu_handler! {
    struct RastiumContextMenuHandler;

    impl ContextMenuHandler {
        /// Varsayılan CEF menüsü yerine GTK menüsü kurar.
        ///
        /// 1 döndürmek "menüyü ben yönettim" demektir; CEF kendi menüsünü
        /// çizmez. Menü öğeleri tıklanana kadar yaşadığı için tarayıcı ve
        /// çerçeve referansları klonlanır (CEF referansları sayaca dayalıdır,
        /// kopya ucuzdur).
        fn run_context_menu(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            _model: Option<&mut MenuModel>,
            callback: Option<&mut RunContextMenuCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(browser) = browser else { return 0 };
            let Some(params) = params else { return 0 };
            let link_url = CefString::from(&params.link_url()).to_string();
            let selection_text = CefString::from(&params.selection_text()).to_string();
            let editable = params.is_editable() != 0;
            let browser = browser.clone();
            let frame = frame.cloned();

            let menu = gtk::Menu::new();
            let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);

            let nav = browser.clone();
            menu_item(&menu, "Geri", move || nav.go_back());
            let nav = browser.clone();
            menu_item(&menu, "İleri", move || nav.go_forward());
            let nav = browser.clone();
            menu_item(&menu, "Yenile", move || nav.reload());

            if !link_url.is_empty() {
                let url = link_url.clone();
                menu_item(&menu, "Bağlantıyı yeni sekmede aç", move || {
                    new_tab(Some(url.as_str()));
                });
                let url = link_url.clone();
                let copy = clipboard.clone();
                menu_item(&menu, "Bağlantı adresini kopyala", move || {
                    copy.set_text(&url);
                });
            }
            if !selection_text.is_empty() {
                let text = selection_text.clone();
                let copy = clipboard.clone();
                menu_item(&menu, "Kopyala", move || copy.set_text(&text));
            }
            // Yapıştırma sayfanın kendi çerçevesine gider: GTK panosundaki
            // metin odaklı alana CEF tarafından bırakılır.
            if editable && let Some(frame) = frame {
                menu_item(&menu, "Yapıştır", move || frame.paste());
            }
            menu.append(&gtk::SeparatorMenuItem::new());
            menu_item(&menu, "Öğeyi incele", super::open_dev_tools);

            menu.show_all();
            menu.popup_at_pointer(None::<&gtk::gdk::Event>);
            // Komutları GTK menüsü yürütür; CEF'in bekleyen menü çağrısı
            // serbest bırakılır, aksi hâlde CEF menüyü açık sanır.
            if let Some(callback) = callback {
                callback.cancel();
            }
            1
        }
    }
}

/// Menüye tek bir komut ekler.
fn menu_item(menu: &gtk::Menu, label: &str, action: impl Fn() + 'static) {
    let item = gtk::MenuItem::with_label(label);
    item.connect_activate(move |_| action());
    menu.append(&item);
}

// ---------------------------------------------------------------- indirmeler

/// Başlamış indirmelerin CEF kimliği → depo satırı eşlemesi.
///
/// `on_before_download` satırı açar, `on_download_updated` ilerlemeyi aynı
/// satıra yazar; eşleme olmadan ikinci geri çağrı hangi satırı tazeleyeceğini
/// bilemezdi. İndirme bitince kayıt silinir, eşleme sınırsız büyümez.
static DOWNLOAD_IDS: OnceLock<Mutex<HashMap<u32, i64>>> = OnceLock::new();

/// Panel tazeleme isteği havada mı?
///
/// İlerleme geri çağırması saniyede birkaç kez gelir; istekler tek bir boşta
/// diliminde birleştirilmezse panel her pakette yeniden kurulurdu.
static PANEL_REFRESH_PENDING: AtomicBool = AtomicBool::new(false);

/// İndirme eşlemesi (ilk kullanımda kurulur).
fn download_ids() -> &'static Mutex<HashMap<u32, i64>> {
    DOWNLOAD_IDS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Paneli bir sonraki boşta dilimde tazeler (istekler birleştirilir).
fn schedule_panel_refresh() {
    if PANEL_REFRESH_PENDING.swap(true, Ordering::Relaxed) {
        return;
    }
    gtk::glib::idle_add_local_once(|| {
        PANEL_REFRESH_PENDING.store(false, Ordering::Relaxed);
        STATE.with(|s| {
            if let Some(ui) = s.borrow().ui.as_ref() {
                ui.panel_view.refresh();
            }
        });
    });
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
            download_item: Option<&mut DownloadItem>,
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
            let path_text = path.to_string_lossy().to_string();
            // Kayıt indirme başlamadan açılır: ilk ilerleme geri çağırması
            // satır kimliğini buradan okur.
            if let Some(item) = download_item.as_ref() {
                let cef_id = item.id();
                let url = CefString::from(&item.url()).to_string();
                if let Some(row) = record_download(&url, path_text.as_str(), name.as_str())
                    && let Ok(mut ids) = download_ids().lock()
                {
                    ids.insert(cef_id, row);
                }
            }
            eprintln!("[indirme] {}", path.display());
            if let Some(callback) = callback {
                callback.cont(Some(&CefString::from(path_text.as_str())), 0);
            }
            1
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            _callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = download_item else { return };
            let cef_id = item.id();
            let received = item.received_bytes();
            let total = item.total_bytes();
            // Kesinti de iptal sayılır: yarım dosya "tamamlandı" görünmemeli.
            let final_status = if item.is_canceled() != 0 || item.is_interrupted() != 0 {
                Some("cancelled")
            } else if item.is_complete() != 0 {
                Some("completed")
            } else {
                None
            };
            let row = download_ids()
                .lock()
                .ok()
                .and_then(|ids| ids.get(&cef_id).copied());
            let Some(row) = row else { return };
            update_download(row, received, total, final_status.unwrap_or("in_progress"));
            if let Some(status) = final_status {
                if let Ok(mut ids) = download_ids().lock() {
                    ids.remove(&cef_id);
                }
                eprintln!("[indirme] {status}");
            }
            schedule_panel_refresh();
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

// ------------------------------------------------------ işleyici çökme kurtarma

/// Çökme sayfasının `<body>` işareti.
///
/// Adres çubuğu ve geçmiş bu işareti görünce data: adresini yok sayar;
/// kullanıcı çöken sayfanın adresini görmeye devam eder.
const CRASH_PAGE_MARKER: &str = "rustium-crash-page";

/// Sonlandırma durumunu kullanıcıya gösterilecek Türkçe nedene çevirir.
fn termination_reason_tr(status: TerminationStatus) -> &'static str {
    match status {
        TerminationStatus::PROCESS_OOM | TerminationStatus::EVICTED_FOR_MEMORY => {
            "Bellek sınırı aşıldı"
        }
        TerminationStatus::PROCESS_CRASHED => "İşleyici süreci beklenmedik biçimde çöktü",
        TerminationStatus::PROCESS_WAS_KILLED => "İşleyici süreci sistem tarafından sonlandırıldı",
        TerminationStatus::LAUNCH_FAILED => "İşleyici süreci başlatılamadı",
        _ => "İşleyici süreci olağan dışı sonlandı",
    }
}

/// HTML metninde özel anlam taşıyan beş karakteri varlığa çevirir.
///
/// Kaçış hem metin düğümleri hem de öznitelik değerleri için yeterlidir:
/// tırnak kaçışlandığı için adres bir öznitelikten kaçamaz.
fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Metni `data:` adresine gömülebilecek biçimde yüzde kodlar.
///
/// ASCII harf, rakam ve `- _ . ~` dışındaki her bayt `%XX` olarak yazılır
/// (UTF-8 baytları tek tek kodlanır, yani Türkçe karakterler de bozulmaz).
fn percent_encode_utf8(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for byte in s.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// İşleyici çöktüğünde gösterilecek bilgilendirme sayfasını üretir.
///
/// Sayfa `data:text/html` adresi olarak yüklenir; ağ erişimi ve harici
/// kaynak yoktur, bu yüzden çökmüş bir işleyici sürecinin ardından da açılır.
/// Yeniden yükleme düğmesi yalnızca `http://`/`https://` adresleri için
/// kurulur: `javascript:` gibi bir hedef düğmeye gömülürse adres çubuğundan
/// gelen kötü niyetli bir değer betik çalıştırabilirdi.
fn crash_recovery_data_url(original_url: &str, reason: &str) -> String {
    let reloadable = original_url.starts_with("http://") || original_url.starts_with("https://");
    let button = if reloadable {
        // JSON, adresi JS dizesi olarak güvenle kaçışlar; U+2028/U+2029
        // geçerli JSON olduğu hâlde JS dizesini bozduğu için ayrıca
        // kaçışlanır. Varlık kaçışı, JSON'un çift tırnaklarının HTML
        // özniteliğinden kaçmasını engeller.
        let target = serde_json::to_string(original_url)
            .unwrap_or_else(|_| String::from("\"\""))
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029");
        format!(
            "<button type=\"button\" onclick=\"location.href={}\">Sekmeyi yeniden yükle</button>",
            escape_html(&target)
        )
    } else {
        String::new()
    };
    let html = format!(
        "<!DOCTYPE html><html lang=\"tr\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>Sayfa yüklenemedi</title>\
         <style>\
         html,body{{margin:0;height:100%;background:#202124;color:#e8eaed;\
         font-family:system-ui,-apple-system,'Segoe UI',Roboto,sans-serif;}}\
         body{{display:flex;align-items:center;justify-content:center;padding:24px;}}\
         .kart{{max-width:520px;width:100%;background:#292a2d;border-radius:12px;\
         padding:32px;box-shadow:0 8px 24px rgba(0,0,0,0.4);}}\
         h1{{margin:0 0 12px;font-size:20px;font-weight:600;}}\
         p{{margin:0 0 8px;line-height:1.5;}}\
         .solgun{{color:#9aa0a6;font-size:13px;word-break:break-all;}}\
         button{{margin-top:24px;background:#8ab4f8;color:#202124;border:0;\
         border-radius:8px;padding:10px 18px;font-size:14px;font-weight:600;\
         cursor:pointer;}}\
         button:hover{{background:#a4c7fa;}}\
         </style></head>\
         <body data-page=\"{CRASH_PAGE_MARKER}\">\
         <main class=\"kart\">\
         <h1>Bu sayfa açılamadı</h1>\
         <p>{}</p>\
         <p class=\"solgun\">{}</p>\
         {button}\
         </main></body></html>",
        escape_html(reason),
        escape_html(original_url)
    );
    format!(
        "data:text/html;charset=utf-8,{}",
        percent_encode_utf8(&html)
    )
}

wrap_request_handler! {
    struct RastiumRequestHandler;

    impl RequestHandler {
        /// İzleme parametrelerini temizler ve HTTPS-first yükseltmesi yapar.
        ///
        /// CEF gezinmeyi başlatmadan çağrılır. 1 döndürmek "gezinmeyi ben
        /// yönettim" demektir; bu durumda temizlenmiş/yükseltilmiş adres boşta
        /// (idle) yüklenir. Hiçbir değişiklik yapılmazsa 0 dönüp CEF'in kendi
        /// akışına bırakılır. Geri dönüş (`on_load_error`) için yükseltme
        /// kaydı `shield` tarafında tutulur; yönlendirmelerde ne temizlik ne
        /// yükseltme yapılır, yoksa zincir kendi kendini beslerdi.
        ///
        /// Sıra önemlidir: önce izleme parametreleri kaldırılır, sonra HTTP
        /// adresi HTTPS'e yükseltilir. Böylece `?utm_source=...` gibi
        /// parametreler yükseltilmiş adrese taşınmaz.
        fn on_before_browse(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: ::std::os::raw::c_int,
            is_redirect: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let (Some(browser), Some(frame), Some(request)) = (browser, frame, request) else {
                return 0;
            };
            // Alt çerçeveler (iframe) yükseltilmez: adres çubuğuyla ilgisi yok.
            if frame.is_main() == 0 {
                return 0;
            }
            let url = CefString::from(&request.url()).to_string();
            let browser_id = browser.identifier();
            // Yeni ana çerçeve gezinmesi: engel sayacı sıfırlanır ve sekmenin
            // site adresi hemen kaydedilir (istek engelleme bunu okur).
            shield::reset_blocked(browser_id);
            shield::set_browser_host(browser_id, &url_host(&url));

            let s = settings();
            // İzleme parametreleri yalnızca gerçek bir gezinmede (yönlendirme
            // değil) ve site kalkanı açıkken kaldırılır: yönlendirmede adresi
            // değiştirmek zinciri bozardı, kalkan kapalıyken de siteye
            // dokunulmaz.
            let cleaned = (is_redirect == 0
                && s.strip_tracking_params
                && shield::is_shield_active_for_url(&url))
            .then(|| rastium_core::strip_tracking_params(&url))
            .flatten();
            let candidate = cleaned.as_deref().unwrap_or(&url);
            let upgraded = (is_redirect == 0)
                .then(|| shield::try_https_upgrade(browser_id, candidate))
                .flatten();
            if let Some(next_url) = upgraded.or(cleaned) {
                // Yeni gezinme bu geri çağırmanın içinden başlatılmaz: boşta
                // dilimine bırakılır, aksi hâlde CEF çağrıyı iptal eder.
                let frame = frame.clone();
                gtk::glib::idle_add_local_once(move || {
                    frame.load_url(Some(&CefString::from(next_url.as_str())));
                });
                return 1;
            }
            0
        }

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

        /// İşleyici süreci sonlandığında sekmeye bilgilendirme sayfası yükler.
        ///
        /// Çöken sekme boş bir kare bırakmasın diye neden ve son adres
        /// gösterilir. Sekme kimliği ve son adres `STATE`'ten tek bir ödünç
        /// içinde okunup ödünç hemen bırakılır: CEF geri çağırması sürerken
        /// durumu tutmak diğer geri çağırmalarda paniğe yol açardı. Sayfa
        /// boşta (idle) yüklenir, çünkü CEF geri çağırması içinden
        /// `load_url` çağırmak güvenli değildir.
        fn on_render_process_terminated(
            &self,
            browser: Option<&mut Browser>,
            status: TerminationStatus,
            error_code: ::std::os::raw::c_int,
            _error_string: Option<&CefString>,
        ) {
            let Some(browser) = browser else { return };
            let browser_id = browser.identifier();
            let reason = termination_reason_tr(status);
            let (tab_id, original_url) = STATE.with(|s| {
                let st = s.borrow();
                let tab_id = st.tab_of(browser_id);
                let original_url = tab_id
                    .and_then(|tab_id| {
                        st.ui
                            .as_ref()
                            .and_then(|ui| ui.tabs.iter().find(|tab| tab.id == tab_id))
                            .map(|tab| tab.url.clone())
                    })
                    .unwrap_or_default();
                (tab_id, original_url)
            });
            eprintln!(
                "[kurtarma] sekme {tab_id:?} işleyici sonlandı ({status:?}, kod={error_code}): {reason}"
            );
            // Yalnızca web adresleri yeniden yüklenebilir; data: veya
            // javascript: için sayfa yine gösterilir ama düğme kurulmaz.
            if original_url.starts_with("http://") || original_url.starts_with("https://") {
                let Some(frame) = browser.main_frame() else {
                    return;
                };
                let data_url = crash_recovery_data_url(&original_url, reason);
                gtk::glib::idle_add_local_once(move || {
                    frame.load_url(Some(&CefString::from(data_url.as_str())));
                });
            }
        }
    }
}

// ------------------------------------------------------- içerik frenleri

/// İçerik freni: uzak yazı tipleri ve üçüncü taraf medya engellenmeli mi?
///
/// Yalnızca saf yardımcı: CEF'in ağ (IO) iş parçacığından çağrılır, bu yüzden
/// `STATE`'e ve GTK nesnelerine dokunmaz. Karar iki ayardan beslenir
/// (`block_remote_fonts`, `block_third_party_media`). Medya yalnızca sayfa
/// host'u ile istek host'u biliniyorken ve iki host aynı siteye ait değilken
/// engellenir; böylece sitenin kendi alt alan adından gelen medya oynamaya
/// devam eder ve bilinmeyen host yüzünden sayfa bozulmaz.
fn content_brake_blocks(
    rt: ResourceType,
    req_url: &str,
    page_host: &str,
    block_remote_fonts: bool,
    block_third_party_media: bool,
) -> bool {
    if block_remote_fonts && rt == ResourceType::FONT_RESOURCE {
        return true;
    }
    if block_third_party_media && rt == ResourceType::MEDIA {
        let req_host = url_host(req_url);
        return !page_host.is_empty()
            && !req_host.is_empty()
            && !rastium_core::is_same_site(page_host, &req_host);
    }
    false
}

wrap_resource_request_handler! {
    struct RastiumResourceHandler;

    impl ResourceRequestHandler {
        fn on_before_resource_load(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            let Some(request) = request else {
                return ReturnValue::CONTINUE;
            };
            let browser_id = browser.as_ref().map(|browser| browser.identifier());
            let url = CefString::from(&request.url()).to_string();
            let source = CefString::from(&request.referrer_url()).to_string();
            let source = (!source.is_empty()).then_some(source.as_str());
            let resource_type = request.resource_type();

            // Ana makine adı CEF ağ (IO) iş parçacığında çözülür: buradan
            // `STATE`'e dokunmak yasak, `shield` önbelleği ise kilitli ve
            // iş parçacığı güvenlidir. Ana çerçeve isteği gezindiğimiz
            // adresin kendisidir; diğer isteklerde sekmenin bilinen adresi,
            // yoksa çerez birinci tarafı, o da yoksa kaynak adresi kullanılır.
            let page_host = if resource_type == ResourceType::MAIN_FRAME {
                url_host(&url)
            } else {
                browser_id
                    .and_then(shield::browser_host)
                    .filter(|host| !host.is_empty())
                    .unwrap_or_else(|| {
                        let first_party = url_host(
                            &CefString::from(&request.first_party_for_cookies()).to_string(),
                        );
                        if !first_party.is_empty() {
                            first_party
                        } else {
                            source
                                .map(url_host)
                                .filter(|host| !host.is_empty())
                                .unwrap_or_else(|| url_host(&url))
                        }
                    })
            };

            // Site kalkanı kapalıysa hiçbir istek engellenmez.
            if !shield::is_shield_active_for_host(&page_host) {
                return ReturnValue::CONTINUE;
            }

            let s = settings();

            // Parmak izi koruması: kalkan açıkken GPC ve DNT başlıkları
            // eklenir. Kalkan kapalıysa siteye hiçbir ek sinyal gönderilmez.
            if s.anti_fingerprint {
                request.set_header_by_name(
                    Some(&CefString::from("Sec-GPC")),
                    Some(&CefString::from("1")),
                    1,
                );
                request.set_header_by_name(
                    Some(&CefString::from("DNT")),
                    Some(&CefString::from("1")),
                    1,
                );
            }

            // İçerik frenleri kalkanla birlikte açılır: sitede kalkan
            // duraklatıldıysa uzak yazı tipleri ve üçüncü taraf medya da
            // serbest kalır (yukarıdaki erken dönüş bunu sağlar).
            if content_brake_blocks(
                resource_type,
                &url,
                &page_host,
                s.block_remote_fonts,
                s.block_third_party_media,
            ) {
                // Fren de sayaca yazılır: rozet kullanıcıya gerçek sayıyı
                // gösterir.
                if let Some(browser_id) = browser_id {
                    shield::record_blocked(browser_id);
                }
                return ReturnValue::CANCEL;
            }

            // İzleme parametreleri alt kaynaklarda da kaldırılır (ör. piksel
            // ve betik adresleri). Ana çerçeve gezinmesi zaten
            // `on_before_browse` içinde temizlenir; burada yeniden yazmak
            // yönlendirmeyi bozardı. Adres değişirse engel denetimi de
            // temizlenmiş adres üzerinden yapılır.
            let mut cleaned_url: Option<String> = None;
            if resource_type != ResourceType::MAIN_FRAME
                && s.strip_tracking_params
                && let Some(clean) = rastium_core::strip_tracking_params(&url)
            {
                request.set_url(Some(&CefString::from(clean.as_str())));
                cleaned_url = Some(clean);
            }
            let target = cleaned_url.as_deref().unwrap_or(&url);

            if adblock_blocks(target, source, map_resource_type(resource_type)) {
                // Engel sekme başına sayılır; sayaç rozeti besler.
                if let Some(browser_id) = browser_id {
                    shield::record_blocked(browser_id);
                }
                return ReturnValue::CANCEL;
            }
            ReturnValue::CONTINUE
        }

        /// Üçüncü taraf çerez filtresi: ayar açıksa her istek için bir filtre
        /// kurulur, kapalıysa CEF'in kendi davranışı geçerli olur.
        fn cookie_access_filter(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
        ) -> Option<CookieAccessFilter> {
            settings()
                .block_third_party_cookies
                .then(RastiumCookieAccessFilter::new)
        }
    }
}

// ------------------------------------------------------ üçüncü taraf çerezler

/// Çerez erişim kararı: 1 izin verir, 0 engeller.
///
/// Yalnızca saf yardımcı: CEF'in ağ (IO) iş parçacığından çağrılır, bu yüzden
/// burada `STATE`'e ve `idle_add_local_once`'a asla dokunulmaz (GTK ana
/// iş parçacığına ait nesneler IO iş parçacığından kullanılamaz). `shield`
/// önbelleği kilitli ve iş parçacığı güvenlidir; `settings()` de salt okuma
/// yapar.
///
/// Karar "aynı site" kuralına dayanır: sayfa host'u ile istek host'u aynı
/// kayıt alanına (registrable site) aitse çerez serbesttir, değilse engellenir.
/// Kalkanı kapatılmış sitede filtre susar; bilinmeyen host engellemeye yol
/// açmaz.
fn allow_cookie(
    browser: Option<&mut Browser>,
    request: Option<&mut Request>,
) -> ::std::os::raw::c_int {
    if !settings().block_third_party_cookies {
        return 1;
    }
    let Some(request) = request else { return 1 };
    let req_url = CefString::from(&request.url()).to_string();
    let req_host = url_host(&req_url);
    let browser_id = browser.as_ref().map(|browser| browser.identifier());
    // Sayfanın host'u bilinmiyorsa çerez birinci tarafına düşülür; o da
    // boşsa engellemek yerine izin verilir (muhafazakâr yol: siteyi bozma).
    let page_host = browser_id
        .and_then(shield::browser_host)
        .filter(|host| !host.is_empty())
        .unwrap_or_else(|| {
            url_host(&CefString::from(&request.first_party_for_cookies()).to_string())
        });
    if page_host.is_empty() || !shield::is_shield_active_for_host(&page_host) {
        return 1;
    }
    i32::from(rastium_core::is_same_site(&page_host, &req_host))
}

wrap_cookie_access_filter! {
    struct RastiumCookieAccessFilter;

    impl CookieAccessFilter {
        /// İstek çerez gönderebilir mi?
        fn can_send_cookie(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _cookie: Option<&Cookie>,
        ) -> ::std::os::raw::c_int {
            allow_cookie(browser, request)
        }

        /// Yanıttan çerez kaydedilebilir mi?
        fn can_save_cookie(
            &self,
            browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _response: Option<&mut Response>,
            _cookie: Option<&Cookie>,
        ) -> ::std::os::raw::c_int {
            allow_cookie(browser, request)
        }
    }
}

// ------------------------------------------------------------ site izinleri

/// CEF izin bit maskesini depo izin türlerine çevirir.
///
/// Yalnızca bu tarayıcının yönettiği beş tür eşlenir; maskede tanınmayan bir
/// bit varsa (ileri bir CEF sürümünden gelen izin) yok sayılır, böylece
/// işleyici bilmediği bir izin için karar uydurmaz.
fn map_permission_types(mask: u32) -> Vec<rastium_store::PermissionKind> {
    let eslemeler = [
        (
            PermissionRequestTypes::CAMERA_STREAM.get_raw(),
            rastium_store::PermissionKind::Camera,
        ),
        (
            PermissionRequestTypes::MIC_STREAM.get_raw(),
            rastium_store::PermissionKind::Microphone,
        ),
        (
            PermissionRequestTypes::GEOLOCATION.get_raw(),
            rastium_store::PermissionKind::Geolocation,
        ),
        (
            PermissionRequestTypes::NOTIFICATIONS.get_raw(),
            rastium_store::PermissionKind::Notifications,
        ),
        (
            PermissionRequestTypes::CLIPBOARD.get_raw(),
            rastium_store::PermissionKind::Clipboard,
        ),
    ];
    let mut turler = Vec::new();
    for (bit, tur) in eslemeler {
        if mask & bit != 0 {
            turler.push(tur);
        }
    }
    turler
}

/// Medya erişim bit maskesini kameraya ve mikrofona ayırır.
///
/// Masaüstü yakalama bitleri (ekran paylaşımı) eşlenmez: bu izinler site
/// bazında saklanmaz, her istekte sorulur.
fn map_media_permissions(mask: u32) -> Vec<rastium_store::PermissionKind> {
    let eslemeler = [
        (
            MediaAccessPermissionTypes::DEVICE_VIDEO_CAPTURE.get_raw(),
            rastium_store::PermissionKind::Camera,
        ),
        (
            MediaAccessPermissionTypes::DEVICE_AUDIO_CAPTURE.get_raw(),
            rastium_store::PermissionKind::Microphone,
        ),
    ];
    let mut turler = Vec::new();
    for (bit, tur) in eslemeler {
        if mask & bit != 0 {
            turler.push(tur);
        }
    }
    turler
}

/// İzin istemini GTK diyaloğu olarak gösterir: (izin verildi, hatırla).
///
/// Ana iş parçacığında çağrılır. Üst pencere `STATE`'ten klonlanır ve ödünç
/// **diyalog kurulmadan hemen bırakılır**: `dialog.run()` kendi döngüsünü
/// çalıştırır, ödünç açık kalsaydı içeride tetiklenen CEF/GTK geri çağırmaları
/// `RefCell` paniğine yol açardı.
fn prompt_site_permission(host: &str, kinds: &[rastium_store::PermissionKind]) -> (bool, bool) {
    let parent = STATE.with(|s| s.borrow().ui.as_ref().map(|ui| ui.window.clone()));

    let dialog = gtk::Dialog::with_buttons(
        Some("Site İzni İsteği"),
        parent.as_ref(),
        gtk::DialogFlags::MODAL,
        &[
            ("Reddet", gtk::ResponseType::Reject),
            ("İzin Ver", gtk::ResponseType::Accept),
        ],
    );
    if let Some(parent) = parent.as_ref() {
        dialog.set_transient_for(Some(parent));
    }
    dialog.set_modal(true);
    dialog.set_default_response(gtk::ResponseType::Accept);

    let site = if host.is_empty() { "Bu site" } else { host };
    let liste = kinds
        .iter()
        .map(|tur| tur.label_tr())
        .collect::<Vec<_>>()
        .join(", ");
    let aciklama = gtk::Label::new(Some(&format!(
        "{site} şu izinleri kullanmak istiyor: {liste}"
    )));
    aciklama.set_xalign(0.0);
    aciklama.set_line_wrap(true);
    aciklama.set_max_width_chars(48);

    let remember = gtk::CheckButton::with_label("Bu site için kararı hatırla");
    remember.set_active(true);

    let icerik = gtk::Box::new(gtk::Orientation::Vertical, 12);
    icerik.set_margin_top(16);
    icerik.set_margin_bottom(16);
    icerik.set_margin_start(16);
    icerik.set_margin_end(16);
    icerik.pack_start(&aciklama, false, false, 0);
    icerik.pack_start(&remember, false, false, 0);
    dialog.content_area().pack_start(&icerik, true, true, 0);

    dialog.show_all();
    let response = dialog.run();
    dialog.close();
    (response == gtk::ResponseType::Accept, remember.is_active())
}

/// Kayıtlı kararlar isteği tek başına yanıtlıyor mu?
///
/// `Some(Some(izin))` "kayıtlı karar var", `Some(None)` "henüz sorulmadı"
/// demektir. Tek bir `Deny` varsa istek tümüyle reddedilir; tüm türler
/// `Allow` ise istek sorulmadan kabul edilir. Arada kalan durumda (`None`
/// karışık) kullanıcıya sorulur.
fn saved_permission_decision(
    host: &str,
    kinds: &[rastium_store::PermissionKind],
) -> Option<rastium_store::PermissionDecision> {
    let kararlar = kinds
        .iter()
        .map(|tur| get_site_permission(host, *tur))
        .collect::<Vec<_>>();
    if kararlar.contains(&Some(rastium_store::PermissionDecision::Deny)) {
        return Some(rastium_store::PermissionDecision::Deny);
    }
    if kararlar
        .iter()
        .all(|karar| *karar == Some(rastium_store::PermissionDecision::Allow))
    {
        return Some(rastium_store::PermissionDecision::Allow);
    }
    None
}

/// Kullanıcıya izin istemini gösterir ve kararı (istenirse) kalıcı yazar.
///
/// Kayıtlı karar yoksa her tür için tek bir toplu soru sorulur; sonuç
/// "hatırla" işaretliyse site ve tür başına yazılır. Boş host'ta (yerel
/// sayfa) karar saklanmaz, yalnızca o anki istek yanıtlanır.
fn ask_site_permission(host: &str, kinds: &[rastium_store::PermissionKind]) -> bool {
    let (allowed, remember) = prompt_site_permission(host, kinds);
    if remember && !host.is_empty() {
        let decision = if allowed {
            rastium_store::PermissionDecision::Allow
        } else {
            rastium_store::PermissionDecision::Deny
        };
        for tur in kinds {
            set_site_permission(host, *tur, decision);
        }
    }
    allowed
}

wrap_permission_handler! {
    struct RastiumPermissionHandler;

    impl PermissionHandler {
        /// Sayfanın izin istemi (kamera, mikrofon, konum, bildirim, pano).
        ///
        /// Kayıtlı karar varsa kullanıcıya sorulmaz: `Deny` istek anında
        /// reddedilir, tüm türler `Allow` ise kabul edilir. Aksi hâlde GTK
        /// diyaloğu açılır ve karar (hatırla işaretliyse) site için saklanır.
        /// 1 döndürmek "isteği ben yanıtladım" demektir.
        fn on_show_permission_prompt(
            &self,
            _browser: Option<&mut Browser>,
            _prompt_id: u64,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut PermissionPromptCallback>,
        ) -> ::std::os::raw::c_int {
            let origin = requesting_origin
                .map(CefString::to_string)
                .unwrap_or_default();
            let host = url_host(&origin);
            let kinds = map_permission_types(requested_permissions);
            if kinds.is_empty() {
                return 0;
            }
            if let Some(decision) = saved_permission_decision(&host, &kinds) {
                let result = match decision {
                    rastium_store::PermissionDecision::Allow => {
                        PermissionRequestResult::ACCEPT
                    }
                    rastium_store::PermissionDecision::Deny => PermissionRequestResult::DENY,
                };
                if let Some(callback) = callback {
                    callback.cont(result);
                }
                return 1;
            }
            let allowed = ask_site_permission(&host, &kinds);
            if let Some(callback) = callback {
                callback.cont(if allowed {
                    PermissionRequestResult::ACCEPT
                } else {
                    PermissionRequestResult::DENY
                });
            }
            1
        }

        /// Mikrofon/kamera erişim isteği.
        ///
        /// Medya isteği `on_show_permission_prompt`tan ayrı bir kancadır;
        /// aynı kayıtlı kararlar burada da geçerlidir. İzin verilirse istenen
        /// bit maskesi olduğu gibi geri verilir, aksi hâlde istek iptal edilir.
        fn on_request_media_access_permission(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut MediaAccessCallback>,
        ) -> ::std::os::raw::c_int {
            let origin = requesting_origin
                .map(CefString::to_string)
                .unwrap_or_default();
            let host = url_host(&origin);
            let kinds = map_media_permissions(requested_permissions);
            if kinds.is_empty() {
                return 0;
            }
            let allowed = match saved_permission_decision(&host, &kinds) {
                Some(rastium_store::PermissionDecision::Allow) => true,
                Some(rastium_store::PermissionDecision::Deny) => false,
                None => ask_site_permission(&host, &kinds),
            };
            if let Some(callback) = callback {
                if allowed {
                    callback.cont(requested_permissions);
                } else {
                    callback.cancel();
                }
            }
            1
        }
    }
}

wrap_load_handler! {
    struct RastiumLoadHandler;

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            can_go_back: ::std::os::raw::c_int,
            can_go_forward: ::std::os::raw::c_int,
        ) {
            if is_loading != 0 {
                boost_fps();
            } else {
                ACTIVE_FPS.store(3, Ordering::Relaxed);
                apply_frame_rates();
            }

            // Düğmeler yalnızca aktif sekmenin geçmişini yansıtsın: arka plan
            // sekmesinin yüklemesi araç çubuğunu oynatmamalı.
            let Some(browser) = browser else { return };
            let browser_id = browser.identifier();
            let is_active = STATE.with(|s| {
                let st = s.borrow();
                st.tab_of(browser_id)
                    .is_some_and(|tab_id| st.ui.as_ref().is_some_and(|u| u.active == Some(tab_id)))
            });
            if !is_active {
                return;
            }
            STATE.with(|s| {
                if let Some(ui) = s.borrow().ui.as_ref() {
                    ui.set_nav_state(can_go_back != 0, can_go_forward != 0);
                }
            });
        }

        fn on_load_end(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _http_status_code: ::std::os::raw::c_int,
        ) {
            let Some(frame) = frame else { return };
            // Yalnızca ana çerçeve: alt çerçevelerde (reklam iframe'leri)
            // prob kurmak boşuna iş ve yanlış durum bildirimi demek.
            if frame.is_main() == 0 {
                return;
            }
            // Yükleme tamamlandı: bekleyen yükseltme kaydı artık anlamsız,
            // sonraki gezinmede yanlış geri dönüşe yol açmasın.
            if let Some(browser) = browser.as_ref() {
                shield::clear_pending_upgrade(browser.identifier());
            }
            let url = CefString::from(&frame.url()).to_string();
            // Yerel sayfalarda (about:, file:, data:) kozmetik kural uygulanmaz.
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return;
            }
            // Site bazlı yakınlaştırma: kayıtlı oran varsa yeni sayfaya
            // uygulanır. Tercih ana makineye bağlı olduğu için aynı sitenin
            // tüm sayfaları aynı oranda açılır.
            if let Some(zoom) = get_site_zoom(&url_host(&url))
                && let Some(browser) = browser.as_ref()
                && let Some(host) = browser.host()
            {
                host.set_zoom_level(zoom);
            }
            let tab_id = browser
                .as_ref()
                .map(|browser| browser.identifier())
                .and_then(|browser_id| STATE.with(|s| s.borrow().tab_of(browser_id)));
            // Sayfa durumu yoklaması: askıya alma kararı için medya/form/
            // kaydırma bilgisi toplanır, konsol satırı aşağıda yakalanır.
            frame.execute_java_script(
                Some(&CefString::from(PAGE_STATE_PROBE_JS)),
                Some(&CefString::from(url.as_str())),
                0,
            );
            // Askıya alınmış sekmenin kaydırma konumu geri yüklenir: sayfa
            // baştan yüklendiğinde kullanıcı en üstte kalmasın. Yalnızca
            // askıdan dönen ilk yüklemede (bkz. RESUME_SCROLL).
            let resumed = tab_id.is_some_and(|tab_id| {
                RESUME_SCROLL.with(|r| r.borrow_mut().remove(&tab_id))
            });
            let scroll = tab_id.and_then(|tab_id| {
                STATE.with(|s| {
                    s.borrow()
                        .ui
                        .as_ref()
                        .and_then(|ui| ui.tabs.iter().find(|t| t.id == tab_id))
                        .map(|t| t.scroll_pos)
                })
            });
            if resumed
                && let Some((sx, sy)) = scroll
                && (sx, sy) != (0, 0)
            {
                let code = format!("window.scrollTo({sx}, {sy});");
                frame.execute_java_script(
                    Some(&CefString::from(code.as_str())),
                    Some(&CefString::from(url.as_str())),
                    0,
                );
            }
            // Parmak izi koruması: kalkan açıkken GPC ve DNT sinyalleri
            // JavaScript'ten de bildirilir. Kalkan kapalıyken betik
            // çalıştırılmaz; siteye ek sinyal gönderilmez.
            if shield::is_shield_active_for_url(&url) && settings().anti_fingerprint {
                frame.execute_java_script(
                    Some(&CefString::from(ANTI_FINGERPRINT_JS)),
                    Some(&CefString::from(url.as_str())),
                    0,
                );
            }
            // Kalkan kapalıysa ne istek ne kozmetik filtre uygulanır; genel
            // ayar ile site tercihi tek yerde (kalkan) sorgulanır.
            if !shield::is_shield_active_for_url(&url) {
                return;
            }
            let Some(engine) = adblock_engine() else { return };
            let plan = engine.cosmetic_plan(&url);
            if !plan.hide_selectors.is_empty() {
                inject_cosmetic_css(
                    frame,
                    &url,
                    &plan.hide_selectors,
                    "rustium-cosmetic-url",
                    false,
                );
            }
            // Alan adına özel kurallar `$generichide` istisnası yoksa sınıf/
            // kimlik taramasıyla tamamlanır: sayfada görülen değerler partiler
            // hâlinde toplanıp konsoldan geri gelir.
            if !plan.generichide && settings().cosmetic_filtering {
                frame.execute_java_script(
                    Some(&CefString::from(COSMETIC_DOM_SCAN_JS)),
                    Some(&CefString::from(url.as_str())),
                    0,
                );
            }
        }

        /// Yükleme hatasını bildirir ve HTTPS-first geri dönüşünü yürütür.
        ///
        /// HTTPS'e yükseltilmiş bir gezinme başarısız olduysa site bir daha
        /// yükseltilmez (`shield` tarafında kalıcı) ve özgün HTTP adresi
        /// yüklenir. Kullanıcının iptal ettiği gezinme (ABORTED) gerçek bir
        /// HTTPS hatası değildir; o durumda geri dönüş yapılmaz.
        fn on_load_error(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            _error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            eprintln!(
                "yükleme hatası {error_code:?}: {:?}",
                failed_url.map(CefString::to_string)
            );
            if let (Some(browser), Some(frame), Some(failed_url)) = (browser, frame, failed_url)
                && frame.is_main() != 0
            {
                let failed = failed_url.to_string();
                let is_aborted = error_code == Errorcode::ABORTED;
                if let Some(original_http) =
                    shield::consume_https_fallback(browser.identifier(), &failed, is_aborted)
                {
                    eprintln!(
                        "[https-first] HTTPS başarısız ({error_code:?}), HTTP'ye dönülüyor: {original_http}"
                    );
                    // Geri dönüş boşta yapılır: CEF geri çağırması içinden
                    // yeniden yükleme başlatmak bu çağrıyı bozardı.
                    let frame = frame.clone();
                    gtk::glib::idle_add_local_once(move || {
                        frame.load_url(Some(&CefString::from(original_http.as_str())));
                    });
                }
            }
        }
    }
}

/// Paylaşımlı doku (GPU OSR) geri çağırmasının geldiğini bir kez bildirir.
static ACCELERATED_PAINT_SEEN: AtomicBool = AtomicBool::new(false);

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

        /// GPU OSR yolu: paylaşımlı doku (DMA-BUF) doğrudan kareye okunur.
        ///
        /// Linux'ta tek düzlemli, doğrusal bir doku eşlenip önbellekteki
        /// cairo yüzeyine kopyalanır ve sekme yeniden çizilir. Doku
        /// sıkıştırılmışsa, eşleme başarısızsa ya da sekme kimliği
        /// çözülemezse `false` dönülür; bu durumda tanı için bir kez
        /// günlüğe yazılır ve kare `on_paint` (CPU) yolundan gelir.
        fn on_accelerated_paint(
            &self,
            _browser: Option<&mut Browser>,
            _type_: PaintElementType,
            _dirty_rects: Option<&[Rect]>,
            _info: Option<&AcceleratedPaintInfo>,
        ) {
            #[cfg(target_os = "linux")]
            if let (Some(browser), Some(info)) = (_browser, _info) {
                let browser_id = browser.identifier();
                let tab_id = STATE.with(|s| s.borrow().tab_of(browser_id));
                if let Some(tab_id) = tab_id
                    && super::render::update_frame_dmabuf(tab_id, info)
                {
                    STATE.with(|s| {
                        let st = s.borrow();
                        if let Some(ui) = st.ui.as_ref()
                            && let Some(tab) = ui.tabs.iter().find(|t| t.id == tab_id)
                        {
                            tab.area.queue_draw();
                        }
                    });
                    return;
                }
            }
            if std::env::var("RASTIUM_DEBUG").as_deref() == Ok("1")
                && !ACCELERATED_PAINT_SEEN.swap(true, Ordering::Relaxed)
            {
                eprintln!(
                    "[tanı] GPU OSR geri çağırması geldi (paylaşımlı doku); CPU OSR yolu etkin"
                );
            }
        }

        fn on_paint(
            &self,
            browser: Option<&mut Browser>,
            _type_: PaintElementType,
            dirty_rects: Option<&[Rect]>,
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
            // Araya Vec koymadan doğrudan kare yüzeyine yazılır: her karede ek
            // ayırma yapmak OSR'de en pahalı adımdı.
            let raw = unsafe { std::slice::from_raw_parts(buffer, len) };

            let Some(tab_id) = STATE.with(|s| s.borrow().tab_of(browser_id)) else {
                return;
            };
            // Yüzey yeniden kullanılır; boyut aynıysa yalnızca CEF'in
            // bildirdiği kirli dikdörtgenler kopyalanır.
            super::render::update_frame_cpu(tab_id, raw, width, height, dirty_rects.unwrap_or(&[]));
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

// --------------------------------------------------------------- imleç

/// CEF imleç türünü GDK imleç adına çevirir.
///
/// OSR'de imleç sayfadan gelir; pencereye uygulanabilmesi için GDK'nın
/// tanıdığı ada çevrilmesi gerekir. CEF türü sabit bir yapıdır (enum değil),
/// bu yüzden eşleme `match` sabit desenleriyle yapılır. Tanınmayan türler
/// `"default"` olur; sayfa bilinmeyen bir imleç isterse ok imleci kalır.
/// Yeniden boyutlandırma türleri yönlerine göre dört gruba ayrılır; GDK'nın
/// karşılık gelen adları (`ew-resize`, `ns-resize`, `nesw-resize`,
/// `nwse-resize`) imleci doğru yönde gösterir.
fn cursor_name_for(type_: CursorType) -> &'static str {
    match type_ {
        CursorType::HAND => "pointer",
        CursorType::IBEAM => "text",
        CursorType::WAIT => "wait",
        CursorType::CROSS => "crosshair",
        CursorType::HELP => "help",
        CursorType::MOVE => "move",
        CursorType::GRAB => "grab",
        CursorType::GRABBING => "grabbing",
        CursorType::NOTALLOWED => "not-allowed",
        CursorType::PROGRESS => "progress",
        CursorType::EASTRESIZE | CursorType::WESTRESIZE | CursorType::EASTWESTRESIZE => "ew-resize",
        CursorType::NORTHRESIZE | CursorType::SOUTHRESIZE | CursorType::NORTHSOUTHRESIZE => {
            "ns-resize"
        }
        CursorType::NORTHEASTRESIZE
        | CursorType::SOUTHWESTRESIZE
        | CursorType::NORTHEASTSOUTHWESTRESIZE => "nesw-resize",
        CursorType::NORTHWESTRESIZE
        | CursorType::SOUTHEASTRESIZE
        | CursorType::NORTHWESTSOUTHEASTRESIZE => "nwse-resize",
        CursorType::COLUMNRESIZE => "col-resize",
        CursorType::ROWRESIZE => "row-resize",
        CursorType::ZOOMIN => "zoom-in",
        CursorType::ZOOMOUT => "zoom-out",
        CursorType::NONE => "none",
        _ => "default",
    }
}

wrap_display_handler! {
    struct RastiumDisplayHandler;

    impl DisplayHandler {
        /// Sayfa durumu satırlarını yutar: konfor satırı günlüğe düşmez.
        ///
        /// 1 döndürmek CEF'e "bu mesajı işleme" demektir; diğer tüm konsol
        /// mesajları eskisi gibi CEF'in günlüğüne gider.
        fn on_console_message(
            &self,
            browser: Option<&mut Browser>,
            _level: LogSeverity,
            message: Option<&CefString>,
            _source: Option<&CefString>,
            _line: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let Some(message) = message.map(CefString::to_string) else {
                return 0;
            };
            // Öğe gizleyici satırı: seçici siteye özel gizleme kuralına
            // çevrilip özel kural dosyasına yazılır. Adres ana çerçeveden
            // okunur; host boşsa (yerel sayfa) kural yazılmaz. Satır her
            // durumda yutulur, konsola düşmez.
            if let Some(selector) = parse_zapper_selector(&message) {
                let url = browser
                    .and_then(|browser| browser.main_frame())
                    .map(|frame| CefString::from(&frame.url()).to_string())
                    .unwrap_or_default();
                let host = url_host(&url);
                if !host.is_empty() {
                    let rule = format!("{host}##{selector}");
                    super::adblock::append_custom_rule_and_reload(&rule);
                }
                return 1;
            }
            if message.starts_with(COSMETIC_SCAN_PREFIX) {
                // Kozmetik tarama satırı: her durumda yutulur (1), günlüğe
                // düşmez. Çözülemeyen satır sessizce atlanır.
                let Some((classes, ids)) = parse_dom_tokens(&message) else {
                    return 1;
                };
                let Some(main_frame) = browser.and_then(|browser| browser.main_frame()) else {
                    return 1;
                };
                let url = CefString::from(&main_frame.url()).to_string();
                if !url.starts_with("http://") && !url.starts_with("https://") {
                    return 1;
                }
                // Tarama sırasında site kalkanı kapatılmış veya kozmetik
                // filtre devre dışı bırakılmış olabilir: karar burada tazelenir.
                if !shield::is_shield_active_for_url(&url) || !settings().cosmetic_filtering {
                    return 1;
                }
                let Some(engine) = adblock_engine() else {
                    return 1;
                };
                let plan = engine.cosmetic_plan(&url);
                if !plan.generichide {
                    let selectors =
                        engine.hidden_class_id_selectors(&classes, &ids, &plan.exceptions);
                    if !selectors.is_empty() {
                        inject_cosmetic_css(
                            &main_frame,
                            &url,
                            &selectors,
                            "rustium-cosmetic-dom",
                            true,
                        );
                    }
                }
                return 1;
            }
            if !message.starts_with(PAGE_STATE_PREFIX) {
                return 0;
            }
            let Some((media, dirty, sx, sy)) = parse_page_state(&message) else {
                return 0;
            };
            let Some(browser) = browser else { return 0 };
            let browser_id = browser.identifier();
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                let Some(tab_id) = st.tab_of(browser_id) else {
                    return;
                };
                let Some(ui) = st.ui.as_mut() else { return };
                if let Some(tab) = ui.tabs.iter_mut().find(|t| t.id == tab_id) {
                    tab.playing_media = media;
                    tab.form_dirty = dirty;
                    tab.scroll_pos = (sx, sy);
                }
                ui.set_tab_media(tab_id, media);
            });
            1
        }

        /// İmleci sayfanın istediği biçime çevirir (OSR'de imleç bizim işimiz).
        ///
        /// Pencere referansı `STATE` ödüncü içinde klonlanıp ödünç hemen
        /// bırakılır: GDK çağrıları geri çağırma tetikleyebilir ve açık bir
        /// `RefCell` ödüncü paniğe yol açardı. Pencere yoksa (sekme askıda)
        /// imleç değiştirilmez. 1 döndürmek "imleci ben ayarladım" demektir.
        fn on_cursor_change(
            &self,
            browser: Option<&mut Browser>,
            _cursor: ::std::os::raw::c_ulong,
            type_: CursorType,
            _custom_cursor_info: Option<&CursorInfo>,
        ) -> ::std::os::raw::c_int {
            let Some(browser) = browser else { return 0 };
            let browser_id = browser.identifier();
            let window = STATE.with(|s| {
                let st = s.borrow();
                let tab_id = st.tab_of(browser_id)?;
                let tab = st.ui.as_ref()?.tabs.iter().find(|tab| tab.id == tab_id)?;
                tab.area.window()
            });
            let Some(window) = window else { return 0 };
            let display = window.display();
            let cursor = gtk::gdk::Cursor::from_name(&display, cursor_name_for(type_));
            window.set_cursor(cursor.as_ref());
            1
        }

        fn on_title_change(&self, browser: Option<&mut Browser>, title: Option<&CefString>) {
            let Some(browser) = browser else { return };
            let browser_id = browser.identifier();
            let title = title.map(CefString::to_string).unwrap_or_default();
            // Sekmenin adresi de aynı ödünç içinde okunur; CEF başlığı çoğu
            // zaman gezinmeden sonra bildirdiği için geçmiş satırı burada
            // tazelenir (yeni ziyaret sayılmaz).
            let url = STATE.with(|s| {
                let mut st = s.borrow_mut();
                let Some(tab_id) = st.tab_of(browser_id) else {
                    return String::new();
                };
                let Some(ui) = st.ui.as_mut() else {
                    return String::new();
                };
                ui.set_title(tab_id, &title);
                ui.tabs
                    .iter()
                    .find(|tab| tab.id == tab_id)
                    .map(|tab| tab.url.clone())
                    .unwrap_or_default()
            });
            let title = title.trim();
            if !title.is_empty() && url.starts_with("http") {
                update_history_title(&url, title);
            }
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
            // Çökme sayfası (data: adresi) adres çubuğuna ve geçmişe yazılmaz:
            // kullanıcı çöken sayfanın adresini görmeye devam eder, geçmişte
            // de anlamsız bir data: satırı birikmez.
            if url.starts_with("data:text/html;charset=utf-8,") && url.contains(CRASH_PAGE_MARKER) {
                schedule_pump(0);
                return;
            }
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                if let Some(tab_id) = st.tab_of(browser_id)
                    && let Some(ui) = st.ui.as_mut()
                {
                    ui.set_url(tab_id, &url);
                }
            });
            // Kalkan rozeti adres değişiminde tazelenir; istekleri engelleyen
            // ağ iş parçacığı site adresini buradan okur.
            shield::set_browser_host(browser_id, &url_host(&url));
            super::refresh_shield_badge();
            if url.starts_with("http") {
                record_visit(&url, "");
            }
            schedule_pump(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kamera + konum + pano bitleri üç türe çevrilir; bilinmeyen bit ve boş
    /// maske tür üretmez.
    #[test]
    fn izin_bitmaskesi_dogru_turlere_eslenir() {
        let maske = PermissionRequestTypes::CAMERA_STREAM.get_raw()
            | PermissionRequestTypes::GEOLOCATION.get_raw()
            | PermissionRequestTypes::CLIPBOARD.get_raw();
        assert_eq!(
            map_permission_types(maske),
            vec![
                rastium_store::PermissionKind::Camera,
                rastium_store::PermissionKind::Geolocation,
                rastium_store::PermissionKind::Clipboard,
            ]
        );

        // Tek bit tek tür verir.
        assert_eq!(
            map_permission_types(PermissionRequestTypes::NOTIFICATIONS.get_raw()),
            vec![rastium_store::PermissionKind::Notifications]
        );

        // Boş maske ve tanınmayan bit yok sayılır.
        assert!(map_permission_types(PermissionRequestTypes::NONE.get_raw()).is_empty());
        assert!(map_permission_types(!hak_verilen_bits()).is_empty());
    }

    /// Ses ve görüntü bitleri ayrı ayrı kamera/mikrofona düşer.
    #[test]
    fn medya_izin_bitmaskesi_kamera_ve_mikrofonu_ayirir() {
        let kamera = MediaAccessPermissionTypes::DEVICE_VIDEO_CAPTURE.get_raw();
        let mikrofon = MediaAccessPermissionTypes::DEVICE_AUDIO_CAPTURE.get_raw();

        assert_eq!(
            map_media_permissions(kamera),
            vec![rastium_store::PermissionKind::Camera]
        );
        assert_eq!(
            map_media_permissions(mikrofon),
            vec![rastium_store::PermissionKind::Microphone]
        );
        // İkisi birlikte istenirse sıra kamera, mikrofon olur.
        assert_eq!(
            map_media_permissions(kamera | mikrofon),
            vec![
                rastium_store::PermissionKind::Camera,
                rastium_store::PermissionKind::Microphone,
            ]
        );
        // Masaüstü yakalama bitleri site izni değildir; boş maske de boştur.
        assert!(map_media_permissions(MediaAccessPermissionTypes::NONE.get_raw()).is_empty());
        assert!(
            map_media_permissions(MediaAccessPermissionTypes::DESKTOP_VIDEO_CAPTURE.get_raw())
                .is_empty()
        );
    }

    /// Yönetilen beş izin bitinin birleşimi (test yardımcısı).
    fn hak_verilen_bits() -> u32 {
        PermissionRequestTypes::CAMERA_STREAM.get_raw()
            | PermissionRequestTypes::MIC_STREAM.get_raw()
            | PermissionRequestTypes::GEOLOCATION.get_raw()
            | PermissionRequestTypes::NOTIFICATIONS.get_raw()
            | PermissionRequestTypes::CLIPBOARD.get_raw()
    }

    #[test]
    fn icerik_freni_uzak_yazi_tipi_ve_ucuncu_taraf_medyayi_engeller() {
        // Uzak yazı tipleri: ayar açıkken yazı tipi isteği engellenir.
        assert!(content_brake_blocks(
            ResourceType::FONT_RESOURCE,
            "https://fonts.example.net/a.woff2",
            "ornek.test",
            true,
            false
        ));
        // Ayar kapalıyken aynı istek serbesttir.
        assert!(!content_brake_blocks(
            ResourceType::FONT_RESOURCE,
            "https://fonts.example.net/a.woff2",
            "ornek.test",
            false,
            false
        ));

        // Üçüncü taraf medya: başka sitedeki CDN engellenir.
        assert!(content_brake_blocks(
            ResourceType::MEDIA,
            "https://cdn.reklam.test/v.mp4",
            "ornek.test",
            false,
            true
        ));
        // Alt alan adı aynı site sayılır: sayfanın kendi medyası oynar.
        assert!(!content_brake_blocks(
            ResourceType::MEDIA,
            "https://media.ornek.test/v.mp4",
            "ornek.test",
            false,
            true
        ));
        // Ayar kapalıyken üçüncü taraf medya da serbesttir.
        assert!(!content_brake_blocks(
            ResourceType::MEDIA,
            "https://cdn.reklam.test/v.mp4",
            "ornek.test",
            false,
            false
        ));

        // Yazı tipi/medya dışındaki türler frenlerden etkilenmez.
        assert!(!content_brake_blocks(
            ResourceType::SCRIPT,
            "https://cdn.reklam.test/a.js",
            "ornek.test",
            true,
            true
        ));
    }

    #[test]
    fn sayfa_durumu_satiri_cozulur() {
        assert_eq!(
            parse_page_state("__RUSTIUM_STATE__:media=1;dirty=0;sx=12;sy=-40"),
            Some((true, false, 12, -40))
        );
        assert_eq!(
            parse_page_state("__RUSTIUM_STATE__:media=0;dirty=1;sx=0;sy=0"),
            Some((false, true, 0, 0))
        );
    }

    #[test]
    fn sayfa_durumu_gecersiz_satirlari_reddeder() {
        // İmza yok: prob dışı konsol satırı.
        assert_eq!(parse_page_state("merhaba dünya"), None);
        // Eksik alan.
        assert_eq!(parse_page_state("__RUSTIUM_STATE__:media=1;dirty=1"), None);
        // Sayı olmayan kaydırma.
        assert_eq!(
            parse_page_state("__RUSTIUM_STATE__:media=1;dirty=1;sx=a;sy=0"),
            None
        );
        // Tanınmayan alan.
        assert_eq!(
            parse_page_state("__RUSTIUM_STATE__:media=1;dirty=1;sx=0;sy=0;zz=9"),
            None
        );
    }

    #[test]
    fn dom_token_satiri_cozulur() {
        let (classes, ids) = parse_dom_tokens(
            "__RUSTIUM_DOM__:{\"c\":[\"reklam\",\" banner \"],\"i\":[\"ust-bant\"]}",
        )
        .expect("satır çözülmeliydi");
        assert_eq!(classes, vec!["reklam".to_owned(), "banner".to_owned()]);
        assert_eq!(ids, vec!["ust-bant".to_owned()]);

        // Boş dizeler kırpılıp atılır; eksik alan boş liste sayılır.
        let (classes, ids) =
            parse_dom_tokens("__RUSTIUM_DOM__:{\"c\":[\" \",\"\"]}").expect("satır çözülmeliydi");
        assert!(classes.is_empty());
        assert!(ids.is_empty());
        let (classes, ids) = parse_dom_tokens("__RUSTIUM_DOM__:{}").expect("satır çözülmeliydi");
        assert!(classes.is_empty());
        assert!(ids.is_empty());
    }

    #[test]
    fn dom_token_gecersiz_satirlari_reddeder() {
        // İmza yok: tarama dışı konsol satırı.
        assert!(parse_dom_tokens("merhaba dünya").is_none());
        // İmza var ama gövde yok.
        assert!(parse_dom_tokens("__RUSTIUM_DOM__:").is_none());
        // Bozuk JSON.
        assert!(parse_dom_tokens("__RUSTIUM_DOM__:{bozuk").is_none());
        // Dizi olmayan alan.
        assert!(parse_dom_tokens("__RUSTIUM_DOM__:{\"c\":\"reklam\"}").is_none());
        // Dize olmayan öğe.
        assert!(parse_dom_tokens("__RUSTIUM_DOM__:{\"c\":[1,2]}").is_none());
        // JSON nesnesi değil dizi.
        assert!(parse_dom_tokens("__RUSTIUM_DOM__:[1,2]").is_none());
    }

    /// İmleç türleri GDK imleç adlarına eşlenir.
    #[test]
    fn imlec_turleri_dogru_gdk_adlarina_eslenir() {
        assert_eq!(cursor_name_for(CursorType::HAND), "pointer");
        assert_eq!(cursor_name_for(CursorType::IBEAM), "text");
        assert_eq!(cursor_name_for(CursorType::WAIT), "wait");
        assert_eq!(cursor_name_for(CursorType::CROSS), "crosshair");
        assert_eq!(cursor_name_for(CursorType::HELP), "help");
        assert_eq!(cursor_name_for(CursorType::MOVE), "move");
        assert_eq!(cursor_name_for(CursorType::GRAB), "grab");
        assert_eq!(cursor_name_for(CursorType::GRABBING), "grabbing");
        assert_eq!(cursor_name_for(CursorType::NOTALLOWED), "not-allowed");
        assert_eq!(cursor_name_for(CursorType::PROGRESS), "progress");

        // Yeniden boyutlandırma türleri yönlerine göre dört gruba ayrılır.
        for tur in [
            CursorType::EASTRESIZE,
            CursorType::WESTRESIZE,
            CursorType::EASTWESTRESIZE,
        ] {
            assert_eq!(cursor_name_for(tur), "ew-resize");
        }
        for tur in [
            CursorType::NORTHRESIZE,
            CursorType::SOUTHRESIZE,
            CursorType::NORTHSOUTHRESIZE,
        ] {
            assert_eq!(cursor_name_for(tur), "ns-resize");
        }
        for tur in [
            CursorType::NORTHEASTRESIZE,
            CursorType::SOUTHWESTRESIZE,
            CursorType::NORTHEASTSOUTHWESTRESIZE,
        ] {
            assert_eq!(cursor_name_for(tur), "nesw-resize");
        }
        for tur in [
            CursorType::NORTHWESTRESIZE,
            CursorType::SOUTHEASTRESIZE,
            CursorType::NORTHWESTSOUTHEASTRESIZE,
        ] {
            assert_eq!(cursor_name_for(tur), "nwse-resize");
        }

        assert_eq!(cursor_name_for(CursorType::COLUMNRESIZE), "col-resize");
        assert_eq!(cursor_name_for(CursorType::ROWRESIZE), "row-resize");
        assert_eq!(cursor_name_for(CursorType::ZOOMIN), "zoom-in");
        assert_eq!(cursor_name_for(CursorType::ZOOMOUT), "zoom-out");
        assert_eq!(cursor_name_for(CursorType::NONE), "none");

        // Tanınmayan türler ok imleciyle kalır.
        assert_eq!(cursor_name_for(CursorType::CONTEXTMENU), "default");
        assert_eq!(cursor_name_for(CursorType::CUSTOM), "default");
    }

    /// Zapper satırı seçiciye çözülür; imzasız ve boş satırlar reddedilir.
    #[test]
    fn zapper_satiri_cozulur_ve_gecersizleri_reddeder() {
        assert_eq!(
            parse_zapper_selector("__RUSTIUM_ZAP__:#reklam"),
            Some("#reklam")
        );
        assert_eq!(
            parse_zapper_selector("__RUSTIUM_ZAP__:  div.banner  "),
            Some("div.banner"),
            "seçici kırpılmalı"
        );
        assert_eq!(
            parse_zapper_selector("__RUSTIUM_ZAP__:main > article:nth-child(2)"),
            Some("main > article:nth-child(2)")
        );

        // Boş seçici, imzasız satır ve başka prob satırları reddedilir.
        assert_eq!(parse_zapper_selector("__RUSTIUM_ZAP__:"), None);
        assert_eq!(parse_zapper_selector("__RUSTIUM_ZAP__:   "), None);
        assert_eq!(parse_zapper_selector("#reklam"), None);
        assert_eq!(
            parse_zapper_selector("__RUSTIUM_STATE__:media=0;dirty=0;sx=0;sy=0"),
            None
        );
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

    /// Yüzde kodlu metni çözer (`%XX` baytları geri okunur).
    fn yuzde_kodunu_coz(encoded: &str) -> String {
        let bytes = encoded.as_bytes();
        let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                let high = (bytes[i + 1] as char).to_digit(16);
                let low = (bytes[i + 2] as char).to_digit(16);
                if let (Some(high), Some(low)) = (high, low) {
                    out.push((high * 16 + low) as u8);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8(out).unwrap_or_default()
    }

    #[test]
    fn cokme_kurtarma_sayfasi_uretilir_ve_html_kacislar() {
        let prefix = "data:text/html;charset=utf-8,";
        let data = crash_recovery_data_url(
            "https://ornek.test/sayfa?x=1",
            "neden <script>alert(1)</script>",
        );
        assert!(data.starts_with(prefix), "data: adresi beklenirdi: {data}");
        let govde = &data[prefix.len()..];
        assert!(
            govde.contains(CRASH_PAGE_MARKER),
            "sayfa işareti gövdede yok"
        );
        // Gövde yüzde kodludur: ham açılı parantez taşımaz.
        assert!(
            !govde.contains('<') && !govde.contains('>'),
            "ham açılı parantez kalmamalı"
        );

        let html = yuzde_kodunu_coz(govde);
        // Neden metni kaçışlanır: betik çalışmaz, yalnızca yazı olarak görünür.
        assert!(
            html.contains("neden &lt;script&gt;alert(1)&lt;/script&gt;"),
            "{html}"
        );
        assert!(
            !html.contains("<script>"),
            "betik etiketi ham kaldı: {html}"
        );
        // Geçerli web adresinde yeniden yükleme düğmesi ve JS hedefi bulunur.
        assert!(
            html.contains("location.href="),
            "yeniden yükleme hedefi beklenirdi: {html}"
        );
        assert!(html.contains("https://ornek.test/sayfa?x=1"));

        // Web dışı adres: JS yeniden yükleme hedefi hiç üretilmez.
        let kotu = yuzde_kodunu_coz(
            crash_recovery_data_url("javascript:alert(1)", "deneme")
                .strip_prefix(prefix)
                .expect("data: adresi beklenirdi"),
        );
        assert!(kotu.contains(CRASH_PAGE_MARKER));
        assert!(!kotu.contains("onclick"), "düğme kurulmamalıydı: {kotu}");
        assert!(
            !kotu.contains("location.href"),
            "JS hedefi kurulmamalıydı: {kotu}"
        );
        // Adres yine de bilgi olarak (etkisiz metin) gösterilir.
        assert!(kotu.contains("javascript:alert(1)"));
    }
}
