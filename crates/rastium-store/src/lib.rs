//! Rastium'nin kalıcı depolama katmanı: geçmiş, yer imleri ve oturum durumu.
//!
//! Hepsi tek bir SQLite dosyasında durur. Bağlantı `WAL` kipinde açılır: yazma
//! sırasında okumalar bloklanmaz ve beklenmedik kapanmada veritabanı bozulmaz.
//! Şema `PRAGMA user_version` ile sürümlenir; her açılışta ileri doğru migrate
//! edilir, geriye dönük migrasyon bilerek yoktur.

#![forbid(unsafe_code)]

pub mod bookmarks;
pub mod downloads;
pub mod error;
pub mod history;
pub mod migrations;
pub mod permissions;
pub mod session;
pub mod site_prefs;

use std::fs;
use std::path::Path;

use rusqlite::Connection;

pub use bookmarks::Bookmark;
pub use downloads::DownloadRecord;
pub use error::{Result, StoreError};
pub use history::HistoryEntry;
pub use permissions::{PermissionDecision, PermissionKind, SitePermission};
pub use session::TabState;

/// Açık bir depolama bağlantısı.
///
/// Tüm sorgular `&self` üzerinden çalışır; SQLite bağlantısı iç durumunu
/// kendisi yönetir, bu yüzden depoyu paylaşan taraf yalnızca sıralama
/// (serialization) konusunda dikkatli olmalıdır.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Depoyu verilen yolda açar; dosya ve eksik üst klasörler yoksa oluşturulur.
    ///
    /// Tarayıcı profili ilk açılışta henüz yoktur, bu yüzden klasör oluşturma
    /// açılışın parçasıdır.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            fs::create_dir_all(dir).map_err(|source| StoreError::Io {
                path: dir.to_path_buf(),
                source,
            })?;
        }
        Self::from_connection(Connection::open(path)?)
    }

    /// Yalnızca bellekte yaşayan bir depo açar (testler ve önizleme için).
    pub fn open_in_memory() -> Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(mut conn: Connection) -> Result<Self> {
        // WAL yalnızca dosya veritabanlarında gerçekten devreye girer; bellekte
        // SQLite sessizce `memory` döner, bu yüzden dönen değeri zorlamıyoruz.
        let _kip: String = conn.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrations::migrate(&mut conn)?;
        Ok(Self { conn })
    }

    /// Ham bağlantı; crate içindeki sorgu modülleri kullanır.
    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    /// Test başına benzersiz geçici veritabanı yolu.
    fn gecici_yol(etiket: &str) -> PathBuf {
        static SAYAC: AtomicU64 = AtomicU64::new(0);
        let sira = SAYAC.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "rastium-store-{etiket}-{}-{sira}.db",
            std::process::id()
        ))
    }

    /// Veritabanı dosyasını WAL/SHM yan dosyalarıyla birlikte siler.
    fn temizle(yol: &Path) {
        let _ = fs::remove_file(yol);
        let _ = fs::remove_file(yol.with_extension("db-wal"));
        let _ = fs::remove_file(yol.with_extension("db-shm"));
    }

    #[test]
    fn bellek_deposu_gecmis_ile_acilir() {
        let depo = Store::open_in_memory().unwrap();
        depo.record_visit("https://ornek.test/", "Örnek", 10)
            .unwrap();
        assert_eq!(depo.recent(10).unwrap().len(), 1);
    }

    #[test]
    fn dosya_deposu_wal_ve_yabanci_anahtar_ile_acilir() {
        let yol = gecici_yol("pragmalar");
        {
            let depo = Store::open(&yol).unwrap();
            let kip: String = depo
                .conn()
                .query_row("PRAGMA journal_mode", [], |row| row.get(0))
                .unwrap();
            assert_eq!(kip.to_lowercase(), "wal");

            let yabanci: i64 = depo
                .conn()
                .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
                .unwrap();
            assert_eq!(yabanci, 1);
        }
        temizle(&yol);
    }

    #[test]
    fn ayni_dosya_iki_kez_acilir_yani_migrasyon_idempotent() {
        let yol = gecici_yol("idempotent");
        let ilk = {
            let depo = Store::open(&yol).unwrap();
            depo.record_visit("https://ornek.test/", "Örnek", 1)
                .unwrap();
            migrations::schema_version(depo.conn()).unwrap()
        };
        // İkinci açılış şemayı yeniden kurmaya çalışıp hata vermemeli.
        let ikinci = {
            let depo = Store::open(&yol).unwrap();
            let surum = migrations::schema_version(depo.conn()).unwrap();
            assert_eq!(depo.recent(10).unwrap().len(), 1);
            surum
        };
        assert_eq!(ilk, migrations::SCHEMA_VERSION);
        assert_eq!(ikinci, migrations::SCHEMA_VERSION);
        temizle(&yol);
    }

    #[test]
    fn eksik_klasor_acilista_olusturulur() {
        let kok = gecici_yol("klasor");
        let yol = kok.join("alt").join("profil.db");
        {
            let _depo = Store::open(&yol).unwrap();
            assert!(yol.exists());
        }
        let _ = fs::remove_dir_all(&kok);
    }

    #[test]
    fn cok_yeni_sema_reddedilir() {
        let yol = gecici_yol("yeni-sema");
        {
            let depo = Store::open(&yol).unwrap();
            depo.conn()
                .pragma_update(None, "user_version", migrations::SCHEMA_VERSION + 1)
                .unwrap();
        }
        let sonuc = Store::open(&yol);
        assert!(matches!(sonuc, Err(StoreError::UnsupportedSchema { .. })));
        temizle(&yol);
    }
}
