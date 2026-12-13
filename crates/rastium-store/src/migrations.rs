//! Şema migrasyonları.
//!
//! Sürüm `PRAGMA user_version` alanında tutulur. Migrasyonlar yalnızca ileri
//! yönlüdür ve tekrar çalıştırılabilir: aynı sürümü gören açılış hiçbir şey
//! yapmadan döner.

use rusqlite::Connection;

use crate::error::{Result, StoreError};

/// Bu crate'in ürettiği şema sürümü.
pub const SCHEMA_VERSION: i64 = 4;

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

/// Sürüm 2: indirme kayıtları ve site bazlı tercihler.
const V2: &str = "
CREATE TABLE IF NOT EXISTS downloads (
    id             INTEGER PRIMARY KEY,
    url            TEXT    NOT NULL,
    path           TEXT    NOT NULL,
    filename       TEXT    NOT NULL,
    total_bytes    INTEGER NOT NULL DEFAULT 0,
    received_bytes INTEGER NOT NULL DEFAULT 0,
    status         TEXT    NOT NULL DEFAULT 'in_progress',
    started_at     INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_downloads_started ON downloads(started_at DESC);

CREATE TABLE IF NOT EXISTS site_prefs (
    host       TEXT PRIMARY KEY,
    zoom_level REAL NOT NULL DEFAULT 0.0
);
";

/// Sürüm 3: site tercihlerine kalkan (reklam engelleme) anahtarı.
///
/// Sütun "yoksa ekle" biçiminde değil, V2'den hemen sonra çalıştığı için düz
/// `ALTER TABLE` olarak yazılır; migrasyon yalnızca sürüm 2'den 3'e geçerken
/// uygulanır ve tek işlem içinde çalışır.
const V3: &str = "
ALTER TABLE site_prefs ADD COLUMN shield_enabled INTEGER NOT NULL DEFAULT 1;
";

/// Sürüm 4: site bazlı izin kararları.
///
/// Bir satır, bir site için tek bir iznin son kararını tutar. Anahtar
/// (host, permission) çiftidir; aynı site için aynı izin yalnızca bir kez
/// kayıtlı olur ve yeni karar eskisinin üzerine yazılır. İndeks, "bu sitenin
/// tüm izinlerini listele/temizle" sorgularını destekler.
const V4: &str = "
CREATE TABLE IF NOT EXISTS site_permissions (
    host       TEXT    NOT NULL,
    permission TEXT    NOT NULL,
    decision   TEXT    NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (host, permission)
);
CREATE INDEX IF NOT EXISTS idx_site_permissions_host ON site_permissions(host);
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
    if mevcut < 2 {
        tx.execute_batch(V2)?;
    }
    if mevcut < 3 {
        tx.execute_batch(V3)?;
    }
    if mevcut < 4 {
        tx.execute_batch(V4)?;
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
        assert_eq!(
            tablolar,
            vec![
                "bookmarks",
                "downloads",
                "history",
                "session",
                "site_permissions",
                "site_prefs"
            ]
        );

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
    fn v1_den_v2_ye_migrasyon_mevcut_veriyi_korur() {
        let mut conn = Connection::open_in_memory().unwrap();
        // Eski bir Rastium'un bıraktığı dosya: yalnızca V1 şeması, sürüm 1.
        conn.execute_batch(V1).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute(
            "INSERT INTO history (url, title, visited_at, visit_count)
             VALUES ('https://ornek.test/', 'Örnek', 42, 3)",
            [],
        )
        .unwrap();

        migrate(&mut conn).unwrap();

        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let (unvan, zaman, sayac): (String, i64, i64) = conn
            .query_row(
                "SELECT title, visited_at, visit_count FROM history",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            (unvan.as_str(), zaman, sayac),
            ("Örnek", 42, 3),
            "V1 satırları migrasyonda korunmalı"
        );

        let yeni_tablolar: Vec<String> = conn
            .prepare(
                "SELECT name FROM sqlite_master
                 WHERE type = 'table' AND name IN ('downloads', 'site_prefs')
                 ORDER BY name",
            )
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(|satir| satir.unwrap())
            .collect();
        assert_eq!(yeni_tablolar, vec!["downloads", "site_prefs"]);
    }

    #[test]
    fn v2_den_v3_ye_migrasyon_mevcut_veriyi_korur() {
        let mut conn = Connection::open_in_memory().unwrap();
        // Eski bir Rastium'un bıraktığı dosya: yalnızca V1 + V2 şeması, sürüm 2.
        conn.execute_batch(V1).unwrap();
        conn.execute_batch(V2).unwrap();
        conn.pragma_update(None, "user_version", 2).unwrap();
        conn.execute(
            "INSERT INTO site_prefs (host, zoom_level) VALUES ('ornek.test', 1.5)",
            [],
        )
        .unwrap();

        migrate(&mut conn).unwrap();

        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        let (oran, kalkan): (f64, i64) = conn
            .query_row(
                "SELECT zoom_level, shield_enabled FROM site_prefs WHERE host = 'ornek.test'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(oran, 1.5, "V2 satırları migrasyonda korunmalı");
        assert_eq!(
            kalkan, 1,
            "yeni kalkan sütunu varsayılan olarak açık olmalı"
        );
    }

    #[test]
    fn v3_ten_v4_e_migrasyon() {
        let mut conn = Connection::open_in_memory().unwrap();
        // Eski bir Rastium'un bıraktığı dosya: V1 + V2 + V3 şeması, sürüm 3.
        conn.execute_batch(V1).unwrap();
        conn.execute_batch(V2).unwrap();
        conn.execute_batch(V3).unwrap();
        conn.pragma_update(None, "user_version", 3).unwrap();
        conn.execute(
            "INSERT INTO history (url, title, visited_at, visit_count)
             VALUES ('https://ornek.test/', 'Örnek', 7, 2)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO site_prefs (host, zoom_level, shield_enabled)
             VALUES ('ornek.test', 1.25, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO downloads (url, path, filename, started_at)
             VALUES ('https://ornek.test/a.bin', '/tmp/a.bin', 'a.bin', 11)",
            [],
        )
        .unwrap();

        migrate(&mut conn).unwrap();

        assert_eq!(
            schema_version(&conn).unwrap(),
            4,
            "migrasyon sürümü 4'e taşımalı"
        );

        // Eski tablolar ve satırları migrasyonda korunmalı.
        let (unvan, sayac): (String, i64) = conn
            .query_row("SELECT title, visit_count FROM history", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!((unvan.as_str(), sayac), ("Örnek", 2));

        let (oran, kalkan): (f64, i64) = conn
            .query_row(
                "SELECT zoom_level, shield_enabled FROM site_prefs WHERE host = 'ornek.test'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((oran, kalkan), (1.25, 0), "V3 satırları korunmalı");

        let indirme: String = conn
            .query_row("SELECT url FROM downloads", [], |row| row.get(0))
            .unwrap();
        assert_eq!(indirme, "https://ornek.test/a.bin");

        // Yeni tablo boş olarak açılmalı.
        let izin_sayisi: i64 = conn
            .query_row("SELECT count(*) FROM site_permissions", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(izin_sayisi, 0, "yeni izin tablosu boş başlamalı");

        // Birincil anahtar (host, permission) çiftini zorunlu kılmalı.
        conn.execute(
            "INSERT INTO site_permissions (host, permission, decision, updated_at)
             VALUES ('ornek.test', 'camera', 'allow', 5)",
            [],
        )
        .unwrap();
        let cakisma = conn.execute(
            "INSERT INTO site_permissions (host, permission, decision, updated_at)
             VALUES ('ornek.test', 'camera', 'deny', 6)",
            [],
        );
        assert!(cakisma.is_err(), "aynı (host, izin) ikinci kez eklenemez");

        // İndeks de oluşmuş olmalı.
        let indeks: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master
                 WHERE type = 'index' AND name = 'idx_site_permissions_host'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(indeks, 1);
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
