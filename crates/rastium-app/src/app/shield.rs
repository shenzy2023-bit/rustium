//! Kalkan durumu: site bazlı açma/kapama, engel sayacı ve HTTPS-first.
//!
//! Bu modüldeki global önbelleklerin hepsi iş parçacığı güvenlidir: CEF ağ
//! (IO) iş parçacığından çağrılırlar, bu yüzden buradan ne SQLite'a ne de
//! `STATE`'e (`thread_local`) dokunulur. Kalıcı yazma yalnızca kullanıcı
//! eylemiyle (`set_site_shield_enabled`) yapılır; okuma tarafı tek bir
//! `HashSet` aramasıdır.
//!
//! Ana iş parçacığına geçiş gerektiren tek iş, rozet tazelemesidir:
//! `schedule_shield_refresh` `idle_add_once` ile ana bağlama tek bir görev
//! bırakır (yerel sürüm `Send` olmadığı için IO iş parçacığından kullanılamaz).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

use super::settings::settings;
use super::storage::{self, url_host};

// --------------------------------------------------------------- önbellekler

/// Kalkanı kapatılmış siteler (küçük harfli, normalleştirilmiş host).
static SHIELD_DISABLED: OnceLock<RwLock<HashSet<String>>> = OnceLock::new();

/// CEF tarayıcı kimliği -> o tarayıcının ana makine adı.
static BROWSER_HOSTS: OnceLock<RwLock<HashMap<i32, String>>> = OnceLock::new();

/// CEF tarayıcı kimliği -> o sayfada engellenen istek sayısı.
static BLOCKED_PER_BROWSER: OnceLock<Mutex<HashMap<i32, u64>>> = OnceLock::new();

/// HTTPS'e yükseltme başarısız olan siteler; bir daha yükseltilmez.
static HTTP_FALLBACK_HOSTS: OnceLock<RwLock<HashSet<String>>> = OnceLock::new();

/// Tarayıcı kimliği -> (yükseltilmiş https adresi, özgün http adresi).
static PENDING_UPGRADES: OnceLock<Mutex<HashMap<i32, (String, String)>>> = OnceLock::new();

/// Ana iş parçacığında rozet tazelemesi bekliyor mu?
static SHIELD_REFRESH_PENDING: AtomicBool = AtomicBool::new(false);

fn disabled_cache() -> &'static RwLock<HashSet<String>> {
    SHIELD_DISABLED.get_or_init(|| RwLock::new(HashSet::new()))
}

fn browser_hosts_cache() -> &'static RwLock<HashMap<i32, String>> {
    BROWSER_HOSTS.get_or_init(|| RwLock::new(HashMap::new()))
}

fn blocked_cache() -> &'static Mutex<HashMap<i32, u64>> {
    BLOCKED_PER_BROWSER.get_or_init(|| Mutex::new(HashMap::new()))
}

fn fallback_cache() -> &'static RwLock<HashSet<String>> {
    HTTP_FALLBACK_HOSTS.get_or_init(|| RwLock::new(HashSet::new()))
}

fn pending_cache() -> &'static Mutex<HashMap<i32, (String, String)>> {
    PENDING_UPGRADES.get_or_init(|| Mutex::new(HashMap::new()))
}

// Kilitler panik sonrası zehirlenebilir; kalkan bu yüzden susmamalı, zehirli
// kilitten içeriği kurtarıp devam ediyoruz.
fn read_lock<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn write_lock<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn mutex_lock<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

// --------------------------------------------------------------- yardımcılar

/// Ana makine adını karşılaştırma için sadeleştirir.
///
/// Baştaki/sondaki ASCII boşluklar ve sondaki kök noktası (`ornek.test.`)
/// atılır, harfler küçültülür. Böylece `" Example.COM. "` ile
/// `"example.com"` aynı site sayılır.
fn normalize_host(host: &str) -> String {
    host.trim_ascii().trim_end_matches('.').to_ascii_lowercase()
}

/// Adres `http://` ya da `https://` ile başlıyor mu (harf duyarsız)?
fn has_web_scheme(url: &str) -> bool {
    url.get(..8)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("https://"))
        || url
            .get(..7)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("http://"))
}

/// İki adresi sondaki eğik çizgi farkını yok sayarak karşılaştırır.
///
/// CEF başarısız yüklemeyi `https://ornek.test` diye bildirebilir, kayıtta
/// ise `https://ornek.test/` durur; bu iki biçim aynı sayılır.
fn same_url(a: &str, b: &str) -> bool {
    a == b || a.trim_end_matches('/') == b.trim_end_matches('/')
}

// ------------------------------------------------------------------ başlatma

/// Kalkan önbelleğini diskteki "kapalı siteler" listesiyle doldurur.
///
/// Açılışta bir kez çağrılır; boş ve yinelenen girdiler elenir.
pub(super) fn init_shield_cache(disabled_hosts: Vec<String>) {
    let mut cache = write_lock(disabled_cache());
    cache.clear();
    for raw in disabled_hosts {
        let host = normalize_host(&raw);
        if !host.is_empty() {
            cache.insert(host);
        }
    }
}

// ------------------------------------------------------------- site durumu

/// Sitenin kalkanı açık mı? Boş/kimliksiz host'ta (ör. `about:blank`) açık
/// sayılır; böylece kalkan yalnızca kullanıcı kapattığında susar.
pub(super) fn is_site_shield_enabled(host: &str) -> bool {
    let host = normalize_host(host);
    if host.is_empty() {
        return true;
    }
    !read_lock(disabled_cache()).contains(&host)
}

/// Genel ayar (`adblock`) ve site tercihi birlikte kalkanı açıyor mu?
pub(super) fn is_shield_active_for_host(host: &str) -> bool {
    settings().adblock && is_site_shield_enabled(host)
}

/// Adres için kalkan etkin mi?
///
/// Web dışı adreslerde (`about:blank`, `file://`, `rastium://`) site tercihi
/// yoktur; yalnızca genel ayar geçerlidir.
pub(super) fn is_shield_active_for_url(url: &str) -> bool {
    let host = if has_web_scheme(url) {
        url_host(url)
    } else {
        String::new()
    };
    if host.is_empty() {
        return settings().adblock;
    }
    is_shield_active_for_host(&host)
}

/// Sitenin kalkan durumunu değiştirir: önce önbellek, sonra disk.
///
/// Önbellek önce güncellenir ki ağ iş parçacığı bir sonraki istekte eski
/// değeri görüp engellemeye devam etmesin; disk yazımı başarısız olsa bile
/// oturum boyunca kullanıcının seçimi geçerli kalır.
pub(super) fn set_site_shield_enabled(host: &str, enabled: bool) {
    let host = normalize_host(host);
    if host.is_empty() {
        return;
    }
    {
        let mut cache = write_lock(disabled_cache());
        if enabled {
            cache.remove(&host);
        } else {
            cache.insert(host.clone());
        }
    }
    storage::set_site_shield(&host, enabled);
}

// ------------------------------------------------------------------ tarayıcı

/// Tarayıcının ana makine adını kaydeder; boş host kaydı siler.
pub(super) fn set_browser_host(browser_id: i32, host: &str) {
    let host = normalize_host(host);
    let mut hosts = write_lock(browser_hosts_cache());
    if host.is_empty() {
        hosts.remove(&browser_id);
    } else {
        hosts.insert(browser_id, host);
    }
}

/// Tarayıcının bilinen ana makine adı.
pub(super) fn browser_host(browser_id: i32) -> Option<String> {
    read_lock(browser_hosts_cache()).get(&browser_id).cloned()
}

/// Tarayıcı kapanınca sayaç, host ve bekleyen yükseltme kayıtlarını siler.
///
/// `HTTP_FALLBACK_HOSTS` site bazlıdır (tarayıcı bazlı değil); bu yüzden
/// burada temizlenmez.
pub(super) fn remove_browser(browser_id: i32) {
    write_lock(browser_hosts_cache()).remove(&browser_id);
    mutex_lock(blocked_cache()).remove(&browser_id);
    mutex_lock(pending_cache()).remove(&browser_id);
}

// ------------------------------------------------------------- rozet tazeleme

/// Rozet tazelemesini ana iş parçacığına erteler.
///
/// CEF ağ iş parçacığından çağrılır; bu yüzden `idle_add_local_once` değil,
/// `Send` gerektiren kapanışı kabul eden `idle_add_once` kullanılır. Aynı
/// anda birden çok istek engellendiğinde tek bir tazeleme yeterlidir.
pub(super) fn schedule_shield_refresh() {
    if SHIELD_REFRESH_PENDING.swap(true, Ordering::Relaxed) {
        return;
    }
    gtk::glib::idle_add_once(|| {
        SHIELD_REFRESH_PENDING.store(false, Ordering::Relaxed);
        super::refresh_shield_badge();
    });
}

// ------------------------------------------------------------------- sayaç

/// Bir engellenen isteği sayar ve o tarayıcının yeni toplamını döndürür.
pub(super) fn record_blocked(browser_id: i32) -> u64 {
    let total = {
        let mut counts = mutex_lock(blocked_cache());
        let count = counts.entry(browser_id).or_insert(0);
        *count = count.saturating_add(1);
        *count
    };
    schedule_shield_refresh();
    total
}

/// Tarayıcının sayacını sıfırlar (yeni sayfa yüklemesi).
pub(super) fn reset_blocked(browser_id: i32) {
    mutex_lock(blocked_cache()).insert(browser_id, 0);
    schedule_shield_refresh();
}

/// Tarayıcının engel sayısı; kayıt yoksa 0.
pub(super) fn blocked_count_for_browser(browser_id: i32) -> u64 {
    mutex_lock(blocked_cache())
        .get(&browser_id)
        .copied()
        .unwrap_or(0)
}

// ------------------------------------------------------------ HTTPS-first

/// Uygun HTTP adresini HTTPS'e yükseltir ve yükseltmeyi hatırlar.
///
/// `None` dönerse adres olduğu gibi yüklenmelidir: HTTPS-first kapalı,
/// site daha önce HTTPS'te başarısız olmuş ya da adres yükseltmeye uygun
/// değil (yerel/özel ağ, `80` dışı port, web dışı şema).
pub(super) fn try_https_upgrade(browser_id: i32, url: &str) -> Option<String> {
    if !settings().https_first {
        return None;
    }
    let host = url_host(url);
    if read_lock(fallback_cache()).contains(&host) {
        return None;
    }
    let upgraded = rastium_core::https_upgrade_url(url)?;
    mutex_lock(pending_cache()).insert(browser_id, (upgraded.clone(), url.to_owned()));
    Some(upgraded)
}

/// Başarısız bir yüklemede özgün HTTP adresine geri döner.
///
/// `is_aborted` (kullanıcı gezinmeyi iptal etti) gerçek bir HTTPS hatası
/// değildir; bu durumda geri dönüş yapılmaz. Eşleşen kayıt varsa site
/// `HTTP_FALLBACK_HOSTS`'a yazılır ve bir daha yükseltilmez.
pub(super) fn consume_https_fallback(
    browser_id: i32,
    failed_url: &str,
    is_aborted: bool,
) -> Option<String> {
    if is_aborted {
        return None;
    }
    let original = {
        let mut pending = mutex_lock(pending_cache());
        let (upgraded, original) = pending.get(&browser_id)?;
        if !same_url(upgraded, failed_url) {
            return None;
        }
        let original = original.clone();
        pending.remove(&browser_id);
        original
    };
    let host = url_host(&original);
    if !host.is_empty() {
        write_lock(fallback_cache()).insert(host);
    }
    Some(original)
}

/// Tarayıcının bekleyen yükseltme kaydını unutur (başka adrese geçiş).
pub(super) fn clear_pending_upgrade(browser_id: i32) {
    mutex_lock(pending_cache()).remove(&browser_id);
}

// -------------------------------------------------------------------- testler

#[cfg(test)]
mod tests {
    use super::*;

    // Testler aynı süreçte koştuğu için her senaryo kendi sahte host'unu ve
    // tarayıcı kimliğini kullanır; gerçek sitelerle çakışma olmaz.

    /// `record_blocked`/`reset_blocked` bir tazeleme zamanlar; GLib varsayılan
    /// ana bağlamı GTK başlatılmadan da vardır, bu yüzden `idle_add_once`
    /// paniklemez. Testte ana döngü çalışmadığı için kuyruktaki tazeleme hiç
    /// çalışmaz.
    #[test]
    fn site_kalkani_kapatilir_ve_acilir() {
        let host = "kalkan-test-900001.example";
        let url = "https://kalkan-test-900001.example/sayfa";
        let adblock = settings().adblock;

        assert!(is_site_shield_enabled(host));
        assert_eq!(is_shield_active_for_url(url), adblock);

        set_site_shield_enabled("  KALKAN-TEST-900001.Example.  ", false);
        assert!(!is_site_shield_enabled(host));
        assert!(!is_shield_active_for_url(url));
        assert!(is_shield_active_for_url("https://baska-900001.example/"));

        set_site_shield_enabled(host, true);
        assert!(is_site_shield_enabled(host));
        assert_eq!(is_shield_active_for_url(url), adblock);

        // Web dışı adreslerde yalnızca genel ayar geçerlidir.
        assert_eq!(is_shield_active_for_url("about:blank"), adblock);
        assert_eq!(is_shield_active_for_url("file:///tmp/sayfa.html"), adblock);
    }

    /// Sayaç artışı, sıfırlama ve tarayıcı kapanışında temizlik.
    #[test]
    fn engel_sayaci_artar_sifirlanir_ve_silinir() {
        const TARAYICI: i32 = 900_001;

        reset_blocked(TARAYICI);
        assert_eq!(blocked_count_for_browser(TARAYICI), 0);
        assert_eq!(record_blocked(TARAYICI), 1);
        assert_eq!(record_blocked(TARAYICI), 2);
        assert_eq!(blocked_count_for_browser(TARAYICI), 2);

        set_browser_host(TARAYICI, "kalkan-test-900001.example");
        assert_eq!(
            browser_host(TARAYICI).as_deref(),
            Some("kalkan-test-900001.example")
        );

        reset_blocked(TARAYICI);
        assert_eq!(blocked_count_for_browser(TARAYICI), 0);

        remove_browser(TARAYICI);
        assert_eq!(blocked_count_for_browser(TARAYICI), 0);
        assert!(browser_host(TARAYICI).is_none());
    }

    /// HTTPS-first: yükseltme, iptal edilen yükleme ve kalıcı geri dönüş.
    #[test]
    fn https_yukseltme_ve_geri_donus() {
        // Ortam ayarı HTTPS-first'i kapatmışsa senaryo kurulamaz.
        if !settings().https_first {
            return;
        }

        const TARAYICI: i32 = 900_002;
        let http = "http://kalkan-https-900002.example/yol";
        let yukseltilmis = try_https_upgrade(TARAYICI, http).expect("yükseltilmeliydi");
        assert_eq!(yukseltilmis, "https://kalkan-https-900002.example/yol");

        // İptal edilen yükleme geri dönüş tetiklemez, kayıt da durur.
        assert!(consume_https_fallback(TARAYICI, &yukseltilmis, true).is_none());
        // Gerçek başarısızlıkta özgün HTTP adresi döner.
        assert_eq!(
            consume_https_fallback(TARAYICI, &yukseltilmis, false).as_deref(),
            Some(http)
        );
        // Site bir daha yükseltilmez.
        assert!(try_https_upgrade(TARAYICI, http).is_none());

        // Sondaki eğik çizgi farkı eşleşmeyi bozmaz.
        const IKINCI: i32 = 900_003;
        let http_kok = "http://kalkan-https-900003.example";
        let yukseltilmis_kok = try_https_upgrade(IKINCI, http_kok).expect("yükseltilmeliydi");
        assert_eq!(yukseltilmis_kok, "https://kalkan-https-900003.example");
        assert_eq!(
            consume_https_fallback(IKINCI, "https://kalkan-https-900003.example/", false)
                .as_deref(),
            Some(http_kok)
        );
        assert!(try_https_upgrade(IKINCI, http_kok).is_none());

        clear_pending_upgrade(TARAYICI);
        clear_pending_upgrade(IKINCI);
        remove_browser(TARAYICI);
        remove_browser(IKINCI);
    }
}
