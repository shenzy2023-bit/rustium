//! OSR kare önbelleği, GTK↔CEF mesaj pompası ve cairo çizimi.
//!
//! Kareler sekme başına yeniden kullanılan bir cairo yüzeyinde (BGRA)
//! tutulur; GTK `DrawingArea` çizim sinyali geldiğinde `draw_tab` yüzeyi
//! doğrudan basar, kopya çıkarmaz. CPU yolunda yalnızca CEF'in bildirdiği
//! kirli dikdörtgenler yazılır; Linux'ta paylaşımlı doku (DMA-BUF) varsa
//! `update_frame_dmabuf` kareyi eşleyip doğrudan yüzeye kopyalar. Kare hızı
//! etkileşimde yükselir (`boost_fps`, varsayılan 60 fps), boşta düşer.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};

use cef::*;
use gtk::prelude::*;

use super::STATE;

/// Sekme başına OSR karesi.
///
/// Kare, her GTK yeniden çiziminde `Vec<u8>` kopyalanmasın diye yeniden
/// kullanılan bir cairo yüzeyinde tutulur; `draw_tab` bu yüzeyi doğrudan
/// basar. Boyut alanları yüzeyin gerçek ölçüsüdür: askıya alınan sekmede
/// yüzey 1/4 ölçeğe indirildiği için alanlar da küçülür.
#[derive(Default)]
pub(super) struct OsrFrame {
    pub(super) surface: Option<gtk::cairo::ImageSurface>,
    pub(super) width: i32,
    pub(super) height: i32,
}

thread_local! {
    /// CEF OSR kareleri: sekme kimliği -> son kare (BGRA).
    pub(super) static FRAMES: RefCell<HashMap<u64, OsrFrame>> = RefCell::new(HashMap::new());
}

/// CEF'in "iş var" bayrağı; CEF kendi iş parçacığından set edebilir.
static PUMP_REQUESTED: AtomicBool = AtomicBool::new(true);
/// Tanılama: saniyedeki OSR karesi.
pub(super) static PAINTS: AtomicU64 = AtomicU64::new(0);
/// Aktif sekmenin hedef fps'i: boşta düşük, etkileşimde yükselir.
pub(super) static ACTIVE_FPS: AtomicI32 = AtomicI32::new(3);

thread_local! {
    /// Fps'i düşürecek tek zamanlayıcı: her etkileşimde yenisini kurmak
    /// yerine öncekini iptal eder, aksi hâlde zamanlayıcı fırtınası oluşur.
    static BOOST_TIMER: RefCell<Option<gtk::glib::SourceId>> = const { RefCell::new(None) };
}

// ---------------------------------------------------------------- pompa

/// CEF iş istediğinde işaretlenir.
///
/// `on_schedule_message_pump_work` CEF'in kendi iş parçacığından gelebilir;
/// GLib'e oradan dokunmak yasak olduğu için yalnızca atomik bayrak set edilir,
/// pompalamayı ana iş parçacığındaki zamanlayıcı yapar.
pub(super) fn schedule_pump(_delay_ms: i64) {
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

pub(super) fn schedule_gtk_pump() {
    let mut task = GtkPump::new();
    post_delayed_task(ThreadId::UI, Some(&mut task), 16);
}

pub(super) fn start_pump_timer() {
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
pub(super) fn use_cef_loop() -> bool {
    std::env::var("RASTIUM_GTK_LOOP").as_deref() != Ok("1")
}

pub(super) fn pump_now() {
    for _ in 0..8 {
        cef::do_message_loop_work();
    }
}

// ---------------------------------------------------------------- çizim

/// Arka plan sekmeleri saniyede 2 kare çizer: CPU ve bellek dalgalanması düşer.
pub(super) fn apply_frame_rates() {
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
            let is_active = Some(id) == active;
            let rate = if is_active {
                ACTIVE_FPS.load(Ordering::Relaxed)
            } else {
                1
            };
            // Gizli sekme CEF'e bildirilir: GPU kompozitör karoları hemen
            // bırakılır ve arka plan sekmesi görünmez iş çizmeyi bırakır.
            // Kare hızından önce çağrılır ki hız değişimi gizleme durumuyla
            // tutarlı olsun. Bilerek `invalidate` çağrılmaz: `boost_fps` ucuz
            // kalmalı, her etkileşimde yeniden çizim tetiklenmemeli.
            host.was_hidden(i32::from(!is_active));
            host.set_windowless_frame_rate(rate);
        }
    }
}

/// Sekme görünürlüğünü CEF'e bildirir.
///
/// `STATE` ödünç alması CEF çağrısından **önce** bırakılır: CEF geri
/// çağırmaları aynı iş parçacığında `STATE`'e dokunabilir ve ödünç açıkken
/// bu `RefCell` paniğine yol açar. Bu yüzden yalnızca tarayıcı klonu alınır.
pub(super) fn set_tab_visibility(tab_id: u64, visible: bool) {
    let browser = STATE.with(|s| s.borrow().browsers.get(&tab_id).cloned());
    if let Some(browser) = browser
        && let Some(host) = browser.host()
    {
        // 1 = gizli, 0 = görünür (cef 158: ::std::os::raw::c_int).
        host.was_hidden(i32::from(!visible));
        // Görünür sekme hemen çizilsin; gizli sekme için boşuna kare
        // üretilmesin.
        if visible {
            host.invalidate(PaintElementType::VIEW);
        }
    }
}

/// Etkileşim (yükseltilmiş) kare hızı: `RASTIUM_FPS` ile ayarlanır.
///
/// Varsayılan 60. Değer 15..=120 aralığına kırpılır; bozuk ya da eksik değer
/// varsayılana döner. Boşta hız (3) ve arka plan hızı (1) bu ayardan
/// etkilenmez: ayar yalnızca etkileşim penceresini büyütür.
pub(super) fn interactive_fps() -> i32 {
    std::env::var("RASTIUM_FPS")
        .ok()
        .and_then(|value| value.trim().parse::<i32>().ok())
        .map(|fps| fps.clamp(15, 120))
        .unwrap_or(60)
}

/// Etkileşimde kare hızını yükselt, 1,5 sn sonra düşür.
pub(super) fn boost_fps() {
    // Önceki geri sayımı iptal et: her fare/klavye olayında yeni zamanlayıcı
    // kurmak binlerce GLib kaynağı biriktiriyordu (zamanlayıcı fırtınası).
    if let Some(id) = BOOST_TIMER.with(|t| t.borrow_mut().take()) {
        id.remove();
    }
    // Hedef hız ortamdan okunur (`RASTIUM_FPS`, varsayılan 60). Zaten aynı
    // hızdaysak çerçeve hızlarını yeniden uygulamaya gerek yok.
    let fps = interactive_fps();
    if ACTIVE_FPS.swap(fps, Ordering::Relaxed) != fps {
        apply_frame_rates();
    }
    let id = gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(1500), || {
        // Süre doldu: elimizdeki kimliği unut ve boşta hıza dön.
        BOOST_TIMER.with(|t| t.borrow_mut().take());
        ACTIVE_FPS.store(3, Ordering::Relaxed);
        apply_frame_rates();
    });
    BOOST_TIMER.with(|t| *t.borrow_mut() = Some(id));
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

/// Saf yardımcı: BGRA kareyi hedef tampona kopyalar.
///
/// `full_copy` true ise (ya da kirli dikdörtgen listesi boşsa) karenin tamamı
/// satır satır kopyalanır. Aksi hâlde yalnızca CEF'in bildirdiği dikdörtgenlerin
/// yatay bayt aralıkları kopyalanır; dikdörtgenler `[0, width] x [0, height]`
/// aralığına kırpılır, böylece bozuk bir bildirim taşmaya yol açmaz. Hedef
/// satır adımı (`dst_stride`) cairo yüzeyinin hizalaması yüzünden kaynak
/// adımdan (`width * 4`) farklı olabilir.
fn copy_dirty_rects(
    dst: &mut [u8],
    dst_stride: usize,
    src: &[u8],
    width: i32,
    height: i32,
    dirty_rects: &[Rect],
    full_copy: bool,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let width = width as usize;
    let height = height as usize;
    let row_bytes = width * 4;
    let src_stride = row_bytes;
    if src.len() < src_stride * height {
        return;
    }
    if full_copy || dirty_rects.is_empty() {
        for y in 0..height {
            let s = y * src_stride;
            let d = y * dst_stride;
            if d + row_bytes > dst.len() {
                return;
            }
            dst[d..d + row_bytes].copy_from_slice(&src[s..s + row_bytes]);
        }
        return;
    }
    for rect in dirty_rects {
        // Kırpma: negatif köşe sıfıra, taşan kenar boyuta çekilir.
        let x0 = rect.x.max(0).min(width as i32) as usize;
        let y0 = rect.y.max(0).min(height as i32) as usize;
        let x1 = rect.x.saturating_add(rect.width).max(0).min(width as i32) as usize;
        let y1 = rect.y.saturating_add(rect.height).max(0).min(height as i32) as usize;
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let span = (x1 - x0) * 4;
        for y in y0..y1 {
            let s = y * src_stride + x0 * 4;
            let d = y * dst_stride + x0 * 4;
            if d + span > dst.len() || s + span > src.len() {
                continue;
            }
            dst[d..d + span].copy_from_slice(&src[s..s + span]);
        }
    }
}

/// Önbellek yüzeyini gerekiyorsa (yeniden) kurar.
///
/// Yüzey doğru ölçüdeyse dokunulmaz: kare boyutu değişmediği sürece aynı
/// yüzey kullanılır. Kurulum başarısızsa `false` döner ve kare yazılmaz.
fn ensure_frame_surface(frame: &mut OsrFrame, width: i32, height: i32) -> bool {
    if frame
        .surface
        .as_ref()
        .is_some_and(|surface| surface.width() == width && surface.height() == height)
    {
        return true;
    }
    match gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, width, height) {
        Ok(surface) => {
            frame.surface = Some(surface);
            frame.width = width;
            frame.height = height;
            true
        }
        Err(e) => {
            eprintln!("cairo yüzeyi kurulamadı: {e}");
            false
        }
    }
}

/// Kareyi yüzeyin veri ödüncüne yazar; ödünç `mark_dirty`'den önce bırakılır.
///
/// `data()` yüzey bir cairo desenine bağlıysa "NonExclusive" hatası verir; o
/// durumda `false` döner (bkz. `write_frame`).
fn paint_cpu_frame(
    frame: &mut OsrFrame,
    raw: &[u8],
    width: i32,
    height: i32,
    dirty_rects: &[Rect],
    full_copy: bool,
) -> bool {
    let Some(surface) = frame.surface.as_mut() else {
        return false;
    };
    let dst_stride = surface.stride() as usize;
    let Ok(mut data) = surface.data() else {
        return false;
    };
    copy_dirty_rects(
        &mut data,
        dst_stride,
        raw,
        width,
        height,
        dirty_rects,
        full_copy,
    );
    drop(data);
    surface.mark_dirty();
    true
}

/// Kareyi önbellek yüzeyine yazar; `data()` reddederse yüzeyi tazeler.
///
/// cairo yüzeyi hâlâ bir desene bağlıysa `data()` reddedilir. Bu durumda eski
/// yüzey bırakılır, yenisi kurulur ve karenin tamamı baştan yazılır; aksi
/// hâlde sekme donmuş bir görüntüde kalırdı.
fn write_frame(
    frame: &mut OsrFrame,
    raw: &[u8],
    width: i32,
    height: i32,
    dirty_rects: &[Rect],
    full_copy: bool,
) {
    let mut full_copy = full_copy;
    for _ in 0..2 {
        if full_copy && !ensure_frame_surface(frame, width, height) {
            return;
        }
        if paint_cpu_frame(frame, raw, width, height, dirty_rects, full_copy) {
            return;
        }
        frame.surface = None;
        full_copy = true;
    }
}

/// CPU OSR karesini önbellekteki cairo yüzeyine yazar.
///
/// Yüzey boyutu değişmediği sürece yeniden kullanılır ve yalnızca kirli
/// dikdörtgenler tazelenir (sıfır kopya hedefi: her karede yeni yüzey ya da
/// `Vec` ayırmak yok). Boyut değiştiğinde yeni yüzey kurulur ve karenin
/// tamamı kopyalanır.
pub(super) fn update_frame_cpu(
    tab_id: u64,
    raw: &[u8],
    width: i32,
    height: i32,
    dirty_rects: &[Rect],
) {
    if width <= 0 || height <= 0 || raw.len() < (width as usize) * (height as usize) * 4 {
        return;
    }
    FRAMES.with(|frames| {
        let mut frames = frames.borrow_mut();
        let frame = frames.entry(tab_id).or_default();
        let reuse = frame
            .surface
            .as_ref()
            .is_some_and(|surface| surface.width() == width && surface.height() == height);
        write_frame(frame, raw, width, height, dirty_rects, !reuse);
    });
}

/// Eşlenmiş doku satırlarını önbellek yüzeyine kopyalar.
///
/// Kaynak satır adımı (`stride`) GPU'nun verdiği adımdır, hedef adım cairo
/// yüzeyinindir; ikisi farklı olabilir. Satır taşarsa `false` döner ve hiçbir
/// şey yazılmaz (bkz. `update_frame_dmabuf`).
#[cfg(target_os = "linux")]
fn paint_dmabuf_frame(
    frame: &mut OsrFrame,
    src: &[u8],
    stride: usize,
    row_bytes: usize,
    height: i32,
) -> bool {
    let Some(surface) = frame.surface.as_mut() else {
        return false;
    };
    let dst_stride = surface.stride() as usize;
    let Ok(mut data) = surface.data() else {
        return false;
    };
    for y in 0..height as usize {
        let s = y * stride;
        let d = y * dst_stride;
        if s + row_bytes > src.len() || d + row_bytes > data.len() {
            return false;
        }
        data[d..d + row_bytes].copy_from_slice(&src[s..s + row_bytes]);
    }
    drop(data);
    surface.mark_dirty();
    true
}

/// Paylaşımlı doku (DMA-BUF) yolunu dener: kare doğrudan yüzeye okunur.
///
/// Yalnızca doğrusal (değiştirilmemiş, tek düzlemli) BGRA doku kabul edilir;
/// GPU'da sıkıştırılmış bir doku bu yoldan okunamaz, eşleme başarısız olursa
/// da `false` döner ve çağıran CPU yoluna düşer. Başarıda `PAINTS` artar.
#[cfg(target_os = "linux")]
pub(super) fn update_frame_dmabuf(tab_id: u64, info: &AcceleratedPaintInfo) -> bool {
    if info.plane_count < 1 {
        return false;
    }
    let plane = &info.planes[0];
    if plane.fd < 0 {
        return false;
    }
    let width = info.extra.coded_size.width;
    let height = info.extra.coded_size.height;
    if width <= 0 || height <= 0 {
        return false;
    }
    let row_bytes = (width as usize) * 4;
    let stride = plane.stride as usize;
    if plane.stride < (width as u32).saturating_mul(4) {
        return false;
    }
    // 0 ve 0x00ff_ffff_ffff_ffff (DRM_FORMAT_MOD_LINEAR) doğrusal demektir;
    // diğer değiştiriciler (sıkıştırılmış doku) satır satır okunamaz.
    if info.modifier != 0 && info.modifier != 0x00ff_ffff_ffff_ffff {
        return false;
    }
    let offset = plane.offset as usize;
    let map_len = offset.saturating_add(stride.saturating_mul(height as usize));
    if map_len == 0 {
        return false;
    }
    // SAFETY: fd CEF'in verdiği dmabuf tanıtıcısıdır; salt okunur paylaşımlı
    // eşleme yapılır ve tam olarak aynı uzunlukla `munmap` edilir.
    let mapped = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            map_len,
            libc::PROT_READ,
            libc::MAP_SHARED,
            plane.fd,
            0,
        )
    };
    if mapped == libc::MAP_FAILED {
        return false;
    }
    // SAFETY: eşleme en az `map_len` bayttır; kaynak `plane.offset`ten
    // başlar ve `height` satır `stride` baytlık yer kaplar.
    let src =
        unsafe { std::slice::from_raw_parts((mapped as *const u8).add(offset), map_len - offset) };
    let copied = FRAMES.with(|frames| {
        let mut frames = frames.borrow_mut();
        let frame = frames.entry(tab_id).or_default();
        let mut full_copy = !frame
            .surface
            .as_ref()
            .is_some_and(|surface| surface.width() == width && surface.height() == height);
        for _ in 0..2 {
            if full_copy && !ensure_frame_surface(frame, width, height) {
                return false;
            }
            if paint_dmabuf_frame(frame, src, stride, row_bytes, height) {
                return true;
            }
            // Yüzey bir desene bağlıysa (ya da satır taşıyorsa) yeni kur.
            frame.surface = None;
            full_copy = true;
        }
        false
    });
    // SAFETY: eşleme yukarıdaki `mmap` çağrısından gelir, uzunluğu aynıdır.
    unsafe { libc::munmap(mapped, map_len) };
    if !copied {
        return false;
    }
    PAINTS.fetch_add(1, Ordering::Relaxed);
    true
}

/// GTK'nın çizim sinyali: son OSR karesini cairo ile basar.
///
/// Kare doğrudan önbellekteki yüzeyden boyanır: her yeniden çizimde ne
/// `Vec<u8>` ne de yüzey kopyası çıkarılır. Görünüm alanı `STATE`'ten
/// `FRAMES` ödüncü alınmadan **önce** okunur; iki `thread_local` ödüncü iç
/// içe alınmaz.
pub fn draw_tab(tab_id: u64, cr: &gtk::cairo::Context) -> gtk::glib::Propagation {
    // Uyutulmuş sekmenin karesi küçültülmüş olabilir: alanın boyutuna
    // gerilerek çizilir, aksi hâlde önizleme sol üst köşede minik kalırdı.
    let (alloc_w, alloc_h) = STATE.with(|s| {
        s.borrow()
            .ui
            .as_ref()
            .and_then(|ui| ui.tabs.iter().find(|t| t.id == tab_id))
            .map(|tab| {
                let alloc = tab.area.allocation();
                (alloc.width(), alloc.height())
            })
            .unwrap_or((0, 0))
    });
    FRAMES.with(|frames| {
        let frames = frames.borrow();
        let Some(frame) = frames.get(&tab_id) else {
            return;
        };
        let Some(surface) = frame.surface.as_ref() else {
            return;
        };
        let (width, height) = (frame.width, frame.height);
        if width <= 0 || height <= 0 {
            return;
        }
        let stretch = alloc_w > 0 && alloc_h > 0 && (width < alloc_w || height < alloc_h);
        if stretch {
            let _ = cr.save();
            cr.scale(
                alloc_w as f64 / width as f64,
                alloc_h as f64 / height as f64,
            );
        }
        let _ = cr.set_source_surface(surface, 0.0, 0.0);
        let _ = cr.paint();
        if stretch {
            let _ = cr.restore();
        }
        // Kaynak deseni bırakılır: cairo deseni yüzeye referans tutmaya devam
        // ederse sonraki karede `data()` "NonExclusive" hatası verirdi.
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
    });
    gtk::glib::Propagation::Proceed
}

/// Saf yardımcı: BGRA kareyi factor pikselde bir örnekleyerek küçültür.
///
/// En yakın komşu yeterli: önizleme yalnızca askıya alınmış sekmenin ne
/// olduğunu hatırlatsın diye var, ölçekleme kalitesi önemli değil. Geçersiz
/// girdide boş vektör, factor <= 1 ise kopya döner.
fn downsample_bgra(src: &[u8], w: i32, h: i32, factor: i32) -> (Vec<u8>, i32, i32) {
    if w <= 0 || h <= 0 || factor <= 0 {
        return (Vec::new(), 0, 0);
    }
    if src.len() < (w as usize) * (h as usize) * 4 {
        return (Vec::new(), 0, 0);
    }
    if factor <= 1 {
        return (src.to_vec(), w, h);
    }
    let factor = factor as usize;
    let src_w = w as usize;
    let src_h = h as usize;
    let dst_w = (src_w / factor).max(1);
    let dst_h = (src_h / factor).max(1);
    let src_stride = src_w * 4;
    let mut out = vec![0u8; dst_w * dst_h * 4];
    for y in 0..dst_h {
        let src_row = (y * factor).min(src_h - 1) * src_stride;
        let dst_row = y * dst_w * 4;
        for x in 0..dst_w {
            let s = src_row + (x * factor).min(src_w - 1) * 4;
            let d = dst_row + x * 4;
            out[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
    (out, dst_w as i32, dst_h as i32)
}

/// Askıya alınan sekmenin karesini 1/4 ölçeğe indirir (bellek ~16 kat azalır).
///
/// Kare silinmiyor çünkü silinince sekme askıda olduğu sürece boş ekran
/// görünüyordu. Küçük kareler (<= 320 px) olduğu gibi bırakılır: daha fazla
/// küçültmek önizlemeyi okunamaz hâle getirirdi. Eski tam boy yüzey düşer,
/// yerine aynı pikselleri taşıyan 1/4 ölçekli yeni bir yüzey konur.
pub(super) fn shrink_frame(id: u64) {
    FRAMES.with(|frames| {
        let mut frames = frames.borrow_mut();
        let Some(frame) = frames.get_mut(&id) else {
            return;
        };
        if frame.width <= 320 || frame.height <= 0 {
            return;
        }
        // Küçültülmüş pikseller eski yüzeyin ödüncü açıkken okunur; ödünç
        // biter, sonra yüzey değiştirilir.
        let (pixels, width, height) = {
            let Some(surface) = frame.surface.as_mut() else {
                return;
            };
            surface.flush();
            let (surface_w, surface_h) = (surface.width(), surface.height());
            match surface.data() {
                Ok(data) => downsample_bgra(&data, surface_w, surface_h, 4),
                Err(_) => return,
            }
        };
        if pixels.is_empty() || width <= 0 || height <= 0 {
            return;
        }
        let Ok(mut surface) =
            gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, width, height)
        else {
            return;
        };
        let dst_stride = surface.stride() as usize;
        {
            let Ok(mut data) = surface.data() else {
                return;
            };
            // Küçültülmüş tampon sıkı paketli: tam kopya yolu kullanılır.
            copy_dirty_rects(&mut data, dst_stride, &pixels, width, height, &[], true);
        }
        surface.mark_dirty();
        frame.surface = Some(surface);
        frame.width = width;
        frame.height = height;
    });
}

/// GPU OSR (paylaşımlı doku) yolu isteğe bağlıdır.
///
/// Varsayılan CPU OSR'dir: `RASTIUM_GPU_OSR=1` verilmediği sürece kareler
/// CPU'da üretilip belleğe çizilir. Paylaşımlı doku yolu deneyseldir ve
/// `WindowInfo::shared_texture_enabled` alanını bu bayrak belirler.
pub(super) fn use_gpu_osr() -> bool {
    std::env::var("RASTIUM_GPU_OSR").as_deref() == Ok("1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kare_kucultme_dortte_bir_olcek_verir() {
        // 4x4 kare, her piksel farklı: her 4. piksel örneklenir.
        let mut src = Vec::new();
        for i in 0..16u8 {
            src.extend_from_slice(&[i, i, i, 255]);
        }
        let (out, w, h) = downsample_bgra(&src, 4, 4, 4);
        assert_eq!((w, h), (1, 1));
        assert_eq!(out, vec![0, 0, 0, 255]);
    }

    #[test]
    fn kare_kucultme_sinirlari_korur() {
        let src = vec![7u8; 8 * 8 * 4];
        // factor <= 1: kopya döner.
        let (out, w, h) = downsample_bgra(&src, 8, 8, 1);
        assert_eq!((w, h), (8, 8));
        assert_eq!(out, src);
        // Geçersiz boyut / eksik tampon: boş sonuç.
        assert_eq!(downsample_bgra(&src, 0, 8, 4), (Vec::new(), 0, 0));
        assert_eq!(downsample_bgra(&[], 8, 8, 4), (Vec::new(), 0, 0));
        // Küçük karede en az 1x1 kalır.
        let (out, w, h) = downsample_bgra(&[1u8; 16], 2, 2, 4);
        assert_eq!((w, h), (1, 1));
        assert_eq!(out.len(), 4);
    }

    /// Pikselin ilk baytını (BGRA'da mavi kanalı) okur.
    fn piksel(dst: &[u8], stride: usize, x: usize, y: usize) -> u8 {
        dst[y * stride + x * 4]
    }

    #[test]
    fn kirli_dikdortgen_kismi_kopya_diger_pikselleri_korur() {
        let (width, height) = (4i32, 3i32);
        let stride = width as usize * 4;
        // Hedef bilerek dolu: kopyalanmayan pikseller değişmemeli.
        let mut dst = vec![0xAAu8; stride * height as usize];
        let src: Vec<u8> = (0..(stride * height as usize) as u8).collect();
        // Yalnızca (1,1) ile (2,1) arası kirli.
        let rect = Rect {
            x: 1,
            y: 1,
            width: 2,
            height: 1,
        };
        copy_dirty_rects(&mut dst, stride, &src, width, height, &[rect], false);

        for x in 0..width as usize {
            let beklenen = if (1..3).contains(&x) {
                src[stride + x * 4]
            } else {
                0xAA
            };
            assert_eq!(piksel(&dst, stride, x, 1), beklenen, "x={x}, y=1");
        }
        // Komşu satırlar dokunulmadan kalır.
        for y in [0usize, 2] {
            for x in 0..width as usize {
                assert_eq!(piksel(&dst, stride, x, y), 0xAA, "x={x}, y={y}");
            }
        }
    }

    #[test]
    fn kirli_dikdortgen_sinir_disi_kesilir() {
        let (width, height) = (4i32, 3i32);
        let stride = width as usize * 4;
        let src: Vec<u8> = (0..(stride * height as usize) as u8).collect();
        // Taşan dikdörtgen tüm yüzeye kırpılır: tamamı kopyalanır.
        let mut dst = vec![0u8; stride * height as usize];
        let tasan = Rect {
            x: -3,
            y: -2,
            width: 100,
            height: 100,
        };
        copy_dirty_rects(&mut dst, stride, &src, width, height, &[tasan], false);
        assert_eq!(dst, src);
        // Tamamen dışarıdaki dikdörtgen hiçbir şey yazmaz.
        let mut dst = vec![0u8; stride * height as usize];
        let disarida = Rect {
            x: 10,
            y: 10,
            width: 5,
            height: 5,
        };
        copy_dirty_rects(&mut dst, stride, &src, width, height, &[disarida], false);
        assert!(dst.iter().all(|bayt| *bayt == 0));
    }

    #[test]
    fn etkilesim_fps_varsayilan_altmis() {
        // Ortam değişkeni verilmişse varsayılan sınanamaz; o durumda yalnızca
        // kırpma aralığı doğrulanır.
        if std::env::var_os("RASTIUM_FPS").is_some() {
            assert!((15..=120).contains(&interactive_fps()));
            return;
        }
        assert_eq!(interactive_fps(), 60);
    }
}
