//! Kalıcı depo: geçmiş, oturum ve yer imleri (`rastium-store` / SQLite).

use super::STATE;

/// Kalıcı depo (geçmiş, oturum). Tek bağlantı, kilitli.
static STORE: std::sync::OnceLock<std::sync::Mutex<rastium_store::Store>> =
    std::sync::OnceLock::new();

fn store() -> Option<&'static std::sync::Mutex<rastium_store::Store>> {
    STORE.get()
}

pub(super) fn init_store() {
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

// ---------------------------------------------------------------- oturum

/// Açık sekmeleri oturuma yazar.
pub(super) fn save_session() {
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
                pinned: t.pinned,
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

/// Önceki oturumdaki sekmeler: (adres, başlık, sabitlendi).
///
/// Sabitlenme açılışta geri yüklenir; aksi hâlde kullanıcının elle
/// sabitlediği sekmeler her yeniden başlatmada sıradan sekmeye dönerdi.
pub(super) fn load_session() -> Vec<(String, String, bool)> {
    let Some(store) = store() else {
        return Vec::new();
    };
    let Ok(store) = store.lock() else {
        return Vec::new();
    };
    match store.load_session() {
        Ok(tabs) => tabs
            .into_iter()
            .map(|t| (t.url, t.title, t.pinned))
            .collect(),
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

/// Adres yer imlerinde kayıtlı mı? (yıldız düğmesi için)
pub fn is_bookmarked(url: &str) -> bool {
    store()
        .and_then(|s| s.lock().ok())
        .and_then(|s| s.is_bookmarked(url).ok())
        .unwrap_or(false)
}

/// Yer imini siler.
pub fn remove_bookmark(url: &str) -> bool {
    store()
        .and_then(|s| s.lock().ok())
        .map(|s| s.remove_bookmark(url).unwrap_or(false))
        .unwrap_or(false)
}

// ---------------------------------------------------------------- geçmiş

/// Ziyareti geçmişe yazar.
pub(super) fn record_visit(url: &str, title: &str) {
    let Some(store) = store() else { return };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    if let Ok(store) = store.lock() {
        let _ = store.record_visit(url, title, now);
    }
}

/// Sayfa başlığı sonradan geldiğinde geçmiş satırının unvanını tazeler.
///
/// Ziyaret sayılmaz: `record_visit` yalnızca gezinmede çağrılır, burada
/// `visit_count` ve `visited_at` bilinçli olarak dokunulmadan bırakılır.
pub(super) fn update_history_title(url: &str, title: &str) {
    let Some(store) = store() else { return };
    if let Ok(store) = store.lock() {
        let _ = store.update_title(url, title);
    }
}

// ---------------------------------------------------------------- indirmeler

/// İndirme satırının durumu (panel sözleşmesi).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadStatus {
    Completed,
    InProgress,
    Cancelled,
}

/// Panelin indirmeler sayfasında gösterdiği tek kayıt.
///
/// `dir` dosyanın bulunduğu dizindir: satıra tıklamak dosya yöneticisini
/// orada açar. `size_bytes` sunucunun bildirdiği toplam boyuttur; toplam
/// bilinmiyorsa o ana kadar alınan bayt sayısı gösterilir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadEntry {
    pub filename: String,
    pub url: String,
    pub dir: std::path::PathBuf,
    pub status: DownloadStatus,
    pub size_bytes: u64,
}

/// Son indirmeler (yeniden eskiye doğru en fazla `limit` kayıt).
pub fn downloads_recent(limit: usize) -> Vec<DownloadEntry> {
    store()
        .and_then(|s| s.lock().ok())
        .and_then(|s| s.recent_downloads(limit).ok())
        .unwrap_or_default()
        .into_iter()
        .map(download_entry)
        .collect()
}

/// Depo kaydını panelin beklediği biçime çevirir.
fn download_entry(rec: rastium_store::DownloadRecord) -> DownloadEntry {
    let path = std::path::PathBuf::from(&rec.path);
    let dir = path.parent().map(std::path::Path::to_path_buf);
    DownloadEntry {
        filename: rec.filename,
        url: rec.url,
        dir: dir.unwrap_or_default(),
        status: match rec.status.as_str() {
            "completed" => DownloadStatus::Completed,
            "cancelled" | "interrupted" => DownloadStatus::Cancelled,
            _ => DownloadStatus::InProgress,
        },
        // Toplam boyut bilinmiyorsa (0) alınan bayt sayısı gösterilir.
        size_bytes: if rec.total_bytes > 0 {
            rec.total_bytes as u64
        } else {
            rec.received_bytes.max(0) as u64
        },
    }
}

/// İndirme defterini temizler; silinen satır sayısını döndürür.
pub fn clear_downloads() -> usize {
    store()
        .and_then(|s| s.lock().ok())
        .and_then(|s| s.clear_downloads().ok())
        .unwrap_or(0)
}

/// İndirme kaydı açar ve satır kimliğini döndürür.
///
/// Satır `in_progress` durumunda, sıfır baytla başlar; ilerleme
/// `update_download` ile yazılır. Depo hazır değilse `None` döner.
pub(super) fn record_download(url: &str, path: &str, filename: &str) -> Option<i64> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let store = store()?;
    let store = store.lock().ok()?;
    store.record_download(url, path, filename, now).ok()
}

/// İndirmenin ilerlemesini ve durumunu tazeler.
pub(super) fn update_download(id: i64, received: i64, total: i64, status: &str) {
    let Some(store) = store() else { return };
    if let Ok(store) = store.lock() {
        let _ = store.update_download(id, received, total, status);
    }
}

// ---------------------------------------------------------- site tercihleri

/// Adresten küçük harfli ana makine adını (`host`) çıkarır.
///
/// Yalnızca `http`/`https` adresleri ayrıştırılır; kullanıcı bilgisi
/// (`kullanici@host`), port ve yol/sorgu/parça atılır. Şema tanınmıyorsa boş
/// dize döner: site tercihi yalnızca web adresleri için yazılmalıdır.
pub(super) fn url_host(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return String::new();
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return String::new();
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match authority.rsplit_once('@') {
        Some((_, host)) => host,
        None => authority,
    };
    // IPv6 köşeli parantezle yazılır; port ayrımı köşeli parantezin içindeki
    // iki nokta üst üsteyi bölmemeli.
    let host = match host.strip_prefix('[') {
        Some(rest) => rest.split_once(']').map_or(rest, |(inner, _)| inner),
        None => host.split(':').next().unwrap_or(host),
    };
    host.to_ascii_lowercase()
}

/// Sitenin kayıtlı yakınlaştırma oranı; kayıt yoksa `None`.
pub(super) fn get_site_zoom(host: &str) -> Option<f64> {
    if host.is_empty() {
        return None;
    }
    store()
        .and_then(|s| s.lock().ok())
        .and_then(|s| s.get_zoom_level(host).ok())
        .flatten()
}

/// Sitenin yakınlaştırma oranını yazar (0 satırı siler).
pub(super) fn set_site_zoom(host: &str, zoom: f64) {
    if host.is_empty() {
        return;
    }
    let Some(store) = store() else { return };
    if let Ok(store) = store.lock() {
        let _ = store.set_zoom_level(host, zoom);
    }
}

/// Kalkanı kapatılmış sitelerin listesi; depo yoksa boş.
///
/// Liste açılışta bir kez okunup kalkan önbelleğine aktarılır; CEF ağ iş
/// parçacığı bu işlevi çağırmaz.
pub(super) fn shield_disabled_hosts() -> Vec<String> {
    store()
        .and_then(|s| s.lock().ok())
        .and_then(|s| s.list_shield_disabled_hosts().ok())
        .unwrap_or_default()
}

/// Sitenin kalkan durumunu yazar (kalıcı).
pub(super) fn set_site_shield(host: &str, enabled: bool) {
    if host.is_empty() {
        return;
    }
    let Some(store) = store() else { return };
    if let Ok(store) = store.lock() {
        let _ = store.set_shield_enabled(host, enabled);
    }
}

// ---------------------------------------------------------- site izinleri

/// Sitenin belirli bir izin için kayıtlı kararı; kayıt yoksa `None`.
///
/// `None` "henüz sorulmadı" demektir: çağıran taraf kullanıcıya sorar. Boş
/// host (yerel sayfa) için erken dönülür, çünkü `about:blank` gibi adreslerin
/// izin kaydı olmaz.
pub(super) fn get_site_permission(
    host: &str,
    kind: rastium_store::PermissionKind,
) -> Option<rastium_store::PermissionDecision> {
    if host.is_empty() {
        return None;
    }
    store()
        .and_then(|s| s.lock().ok())
        .and_then(|s| s.get_permission(host, kind).ok())
        .flatten()
}

/// Sitenin izin kararını yazar (zaman damgası şimdiki an).
///
/// Boş host yok sayılır: izin kararı paylaşılacak bir "site" yoksa
/// veritabanına boş anahtar yazılmaz.
pub(super) fn set_site_permission(
    host: &str,
    kind: rastium_store::PermissionKind,
    decision: rastium_store::PermissionDecision,
) {
    if host.is_empty() {
        return;
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let Some(store) = store() else { return };
    if let Ok(store) = store.lock() {
        let _ = store.set_permission(host, kind, decision, now);
    }
}

/// Sitenin kayıtlı izinleri (kalkan paneli satırını besler).
///
/// Boş host ya da hazır olmayan depo boş liste döndürür; panel "Varsayılan"
/// yazarak bunu gösterir.
pub fn list_site_permissions(host: &str) -> Vec<rastium_store::SitePermission> {
    if host.is_empty() {
        return Vec::new();
    }
    store()
        .and_then(|s| s.lock().ok())
        .and_then(|s| s.list_permissions(Some(host)).ok())
        .unwrap_or_default()
}

/// Sitenin bütün izin kararlarını siler; silinen satır sayısını döndürür.
///
/// Sıfırlama kararları "henüz sorulmadı" durumuna geri döndürür: site bir
/// sonraki istekte yeniden sorar.
pub fn clear_site_permissions(host: &str) -> usize {
    if host.is_empty() {
        return 0;
    }
    store()
        .and_then(|s| s.lock().ok())
        .and_then(|s| s.clear_permissions_for_host(host).ok())
        .unwrap_or(0)
}
