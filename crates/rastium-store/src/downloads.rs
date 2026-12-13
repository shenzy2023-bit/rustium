//! İndirme kayıtları.
//!
//! Her indirme tek satır olarak tutulur: başlangıçta `in_progress` durumunda
//! açılır, ilerledikçe `update_download` ile tazelenir. Böylece uygulama
//! yeniden açıldığında yarım kalan indirmeler listelenip sürdürülebilir.

use rusqlite::{Row, params};

use crate::Store;
use crate::error::Result;

/// İndirme listesinde gösterilen tek kayıt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadRecord {
    pub id: i64,
    pub url: String,
    /// Dosyanın diske yazıldığı tam yol.
    pub path: String,
    pub filename: String,
    /// Sunucunun bildirdiği toplam boyut; bilinmiyorsa 0.
    pub total_bytes: i64,
    pub received_bytes: i64,
    /// `in_progress`, `completed`, `failed` ya da `cancelled`.
    pub status: String,
    /// Unix zaman damgası (saniye); yazan taraf belirler.
    pub started_at: i64,
}

/// Tüm indirme sorgularının ortak seçimi.
const SECIM: &str = "SELECT id, url, path, filename, total_bytes, received_bytes, status, started_at FROM downloads";

impl Store {
    /// Yeni bir indirme satırı açar ve satır kimliğini döndürür.
    ///
    /// Satır `in_progress` durumunda, sıfır baytla başlar; ilerleme
    /// `update_download` ile yazılır.
    pub fn record_download(
        &self,
        url: &str,
        path: &str,
        filename: &str,
        started_at: i64,
    ) -> Result<i64> {
        self.conn().execute(
            "INSERT INTO downloads (url, path, filename, started_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![url, path, filename, started_at],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    /// İndirmenin ilerlemesini ve durumunu tazeler.
    ///
    /// Satır yoksa sessizce hiçbir şey yapmaz: indirme kaydı sonradan
    /// silinmişse süren aktarım hata üretmemeli.
    pub fn update_download(
        &self,
        id: i64,
        received_bytes: i64,
        total_bytes: i64,
        status: &str,
    ) -> Result<()> {
        self.conn().execute(
            "UPDATE downloads
             SET received_bytes = ?2, total_bytes = ?3, status = ?4
             WHERE id = ?1",
            params![id, received_bytes, total_bytes, status],
        )?;
        Ok(())
    }

    /// En son başlayanlardan geriye doğru `limit` kayıt döndürür.
    pub fn recent_downloads(&self, limit: usize) -> Result<Vec<DownloadRecord>> {
        let mut stmt = self.conn().prepare(&format!(
            "{SECIM} ORDER BY started_at DESC, id DESC LIMIT ?1"
        ))?;
        let kayitlar = stmt
            .query_map([limit_siniri(limit)], satir_oku)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(kayitlar)
    }

    /// İndirme defterinin tamamını siler ve silinen kayıt sayısını döndürür.
    pub fn clear_downloads(&self) -> Result<usize> {
        Ok(self.conn().execute("DELETE FROM downloads", [])?)
    }
}

/// `usize` sınırını SQLite'ın anladığı `i64`'e indirger.
fn limit_siniri(limit: usize) -> i64 {
    i64::try_from(limit).unwrap_or(i64::MAX)
}

/// Satırı `DownloadRecord`'a çevirir.
fn satir_oku(row: &Row<'_>) -> rusqlite::Result<DownloadRecord> {
    Ok(DownloadRecord {
        id: row.get(0)?,
        url: row.get(1)?,
        path: row.get(2)?,
        filename: row.get(3)?,
        total_bytes: row.get(4)?,
        received_bytes: row.get(5)?,
        status: row.get(6)?,
        started_at: row.get(7)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn depo() -> Store {
        Store::open_in_memory().unwrap()
    }

    #[test]
    fn indirme_kaydi_acilir_ve_okunur() {
        let depo = depo();
        let id = depo
            .record_download(
                "https://ornek.test/dosya.zip",
                "/tmp/dosya.zip",
                "dosya.zip",
                100,
            )
            .unwrap();
        assert!(id > 0, "satır kimliği dönmeli");

        let kayitlar = depo.recent_downloads(10).unwrap();
        assert_eq!(kayitlar.len(), 1);
        assert_eq!(
            kayitlar[0],
            DownloadRecord {
                id,
                url: "https://ornek.test/dosya.zip".into(),
                path: "/tmp/dosya.zip".into(),
                filename: "dosya.zip".into(),
                total_bytes: 0,
                received_bytes: 0,
                status: "in_progress".into(),
                started_at: 100,
            }
        );
    }

    #[test]
    fn ilerleme_ve_durum_guncellenir() {
        let depo = depo();
        let id = depo
            .record_download("https://ornek.test/a.bin", "/tmp/a.bin", "a.bin", 100)
            .unwrap();

        depo.update_download(id, 512, 1024, "in_progress").unwrap();
        let kayit = depo.recent_downloads(10).unwrap().remove(0);
        assert_eq!(kayit.received_bytes, 512);
        assert_eq!(kayit.total_bytes, 1024);
        assert_eq!(kayit.status, "in_progress");

        // Bitişte toplam boyut da kesinleşir.
        depo.update_download(id, 1024, 1024, "completed").unwrap();
        let kayit = depo.recent_downloads(10).unwrap().remove(0);
        assert_eq!(kayit.received_bytes, 1024);
        assert_eq!(kayit.total_bytes, 1024);
        assert_eq!(kayit.status, "completed");
    }

    #[test]
    fn olmayan_indirmeyi_guncellemek_hata_vermez() {
        let depo = depo();
        depo.update_download(999, 1, 2, "completed").unwrap();
        assert!(depo.recent_downloads(10).unwrap().is_empty());
    }

    #[test]
    fn recent_en_son_baslayandan_geriye_siralar() {
        let depo = depo();
        depo.record_download("https://a.test/", "/tmp/a", "a", 10)
            .unwrap();
        depo.record_download("https://b.test/", "/tmp/b", "b", 30)
            .unwrap();
        depo.record_download("https://c.test/", "/tmp/c", "c", 20)
            .unwrap();

        let adresler: Vec<String> = depo
            .recent_downloads(10)
            .unwrap()
            .into_iter()
            .map(|kayit| kayit.url)
            .collect();
        assert_eq!(
            adresler,
            vec!["https://b.test/", "https://c.test/", "https://a.test/"]
        );
    }

    #[test]
    fn ayni_zamanda_baslayanlar_kimlige_gore_siralanir() {
        let depo = depo();
        let ilk = depo
            .record_download("https://a.test/", "/tmp/a", "a", 50)
            .unwrap();
        let ikinci = depo
            .record_download("https://b.test/", "/tmp/b", "b", 50)
            .unwrap();

        let kimlikler: Vec<i64> = depo
            .recent_downloads(10)
            .unwrap()
            .into_iter()
            .map(|kayit| kayit.id)
            .collect();
        assert_eq!(kimlikler, vec![ikinci, ilk], "eşitlikte yeni satır önce");
    }

    #[test]
    fn recent_limite_uyar() {
        let depo = depo();
        for (sira, zaman) in [1_i64, 2, 3].into_iter().enumerate() {
            depo.record_download(
                &format!("https://{sira}.test/"),
                &format!("/tmp/{sira}"),
                &format!("{sira}"),
                zaman,
            )
            .unwrap();
        }
        assert_eq!(depo.recent_downloads(2).unwrap().len(), 2);
        assert_eq!(depo.recent_downloads(2).unwrap()[0].url, "https://2.test/");
        assert!(depo.recent_downloads(0).unwrap().is_empty());
    }

    #[test]
    fn indirmeler_temizlenir_ve_sayiyi_dondurur() {
        let depo = depo();
        depo.record_download("https://a.test/", "/tmp/a", "a", 1)
            .unwrap();
        depo.record_download("https://b.test/", "/tmp/b", "b", 2)
            .unwrap();

        assert_eq!(depo.clear_downloads().unwrap(), 2);
        assert!(depo.recent_downloads(10).unwrap().is_empty());
        assert_eq!(depo.clear_downloads().unwrap(), 0, "boş defterde 0 dönmeli");
    }
}
