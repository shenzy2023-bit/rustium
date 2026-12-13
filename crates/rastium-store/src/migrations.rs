//! Şema migrasyonları.
//!
//! Sürüm `PRAGMA user_version` alanında tutulur. Migrasyonlar yalnızca ileri
//! yönlüdür ve tekrar çalıştırılabilir: aynı sürümü gören açılış hiçbir şey
//! yapmadan döner.

use rusqlite::Connection;

use crate::error::{Result, StoreError};

/// Bu crate'in ürettiği şema sürümü.
pub const SCHEMA_VERSION: i64 = 1;

/// Sürüm 1: geçmiş, yer imleri ve oturum tabloları.
const V1: &str = "
CREATE TABLE IF NOT EXISTS history (
    id          INTEGER PRIMARY KEY,
    url         TEXT    NOT NULL,
    title       TEXT    NOT NULL DEFAULT '',
    visited_at  INTEGER NOT NULL,
    visit_count INTEGER NOT NULL DEFAULT 1
);
-- Benzersiz olması şart: record_visit UPSERT'i (ON CONFLICT(url)) SQLite'ta
-- yalnızca bir UNIQUE kısıtı/indeksi varsa çalışır; ayrıca adres başına tek
-- satır kuralını veritabanı seviyesinde zorunlu kılar.
CREATE UNIQUE INDEX IF NOT EXISTS idx_history_url ON history(url);
CREATE INDEX IF NOT EXISTS idx_history_time ON history(visited_at DESC);

CREATE TABLE IF NOT EXISTS bookmarks (
    id         INTEGER PRIMARY KEY,
    url        TEXT    NOT NULL UNIQUE,
    title      TEXT    NOT NULL DEFAULT '',
    folder     TEXT    NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS session (
    tab_id      INTEGER PRIMARY KEY,
    url         TEXT    NOT NULL,
    title       TEXT    NOT NULL DEFAULT '',
    pinned      INTEGER NOT NULL DEFAULT 0,
    last_active INTEGER NOT NULL,
    position    INTEGER NOT NULL
);
";

/// Veritabanını bilinen en yeni sürüme getirir.
///
/// Zaten güncel ise hiçbir tabloya dokunmaz; hatanın tek kaynağı, dosyanın bu
/// crate'ten yeni bir Rastium tarafından yazılmış olmasıdır.
pub(crate) fn migrate(conn: &mut Connection) -> Result<()> {
    let mevcut = schema_version(conn)?;
    if mevcut > SCHEMA_VERSION {
        return Err(StoreError::UnsupportedSchema {
            found: mevcut,
            supported: SCHEMA_VERSION,
        });
    }
    if mevcut == SCHEMA_VERSION {
        return Ok(());
    }

    // Tüm adımlar tek işlemde: yarısı uygulanmış bir şema kalmaz.
    let tx = conn.transaction()?;
    if mevcut < 1 {
        tx.execute_batch(V1)?;
    }
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(())
}

/// Veritabanının bildirdiği şema sürümü (0 = boş veritabanı).
pub(crate) fn schema_version(conn: &Connection) -> Result<i64> {
    Ok(conn.pragma_query_value(None, "user_version", |row| row.get(0))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bos_veritabani_sifirdan_birinci_surume_gider() {
        let mut conn = Connection::open_in_memory().unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 0);
        migrate(&mut conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn migrasyon_iki_kez_calistirilabilir() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        // İkinci çağrı: tablolar zaten var, hata beklenmiyor.
        migrate(&mut conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn tablolar_ve_indeksler_olusur() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        let mut tablolar: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(|satir| satir.unwrap())
            .collect();
        tablolar.retain(|ad| !ad.starts_with("sqlite_"));
        assert_eq!(tablolar, vec!["bookmarks", "history", "session"]);

        let indeks_sayisi: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'index' AND name LIKE 'idx_history_%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(indeks_sayisi, 2);
    }

    #[test]
    fn ileri_surum_reddedilir() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", SCHEMA_VERSION + 5)
            .unwrap();
        let hata = migrate(&mut conn).unwrap_err();
        assert!(matches!(
            hata,
            StoreError::UnsupportedSchema {
                found,
                supported
            } if found == SCHEMA_VERSION + 5 && supported == SCHEMA_VERSION
        ));
    }
}
