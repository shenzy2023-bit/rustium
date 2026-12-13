//! Oturum: açık sekmelerin diskteki karşılığı.
//!
//! Kaydetme her zaman tam resmi yazar: önce tablo boşaltılır, sonra sıralı
//! liste yazılır. Tek işlemde yapıldığı için yarısı yazılmış oturum kalmaz.

use rusqlite::{Row, params};

use crate::Store;
use crate::error::Result;

/// Diskte saklanan tek sekme.
///
/// `rastium-core`'un canlı sekme modelinden bilerek bağımsızdır: depo, motoru
/// olmayan süreçler tarafından da okunabilmeli.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabState {
    /// Sekmenin oturum içindeki kimliği; sıra bilgisi buradan gelmez.
    pub tab_id: i64,
    pub url: String,
    pub title: String,
    pub pinned: bool,
    /// Unix zaman damgası (saniye); yazan taraf belirler.
    pub last_active: i64,
}

impl Store {
    /// Oturumu, verilen sekme listesinin tamamıyla değiştirir.
    ///
    /// Sekmeler listedeki sıraya göre yazılır; sıra `load_session` ile aynen
    /// geri gelir.
    pub fn save_session(&self, tabs: &[TabState]) -> Result<()> {
        // `unchecked_transaction`: bağlantı `&self` üzerinden paylaşıldığı için
        // `transaction` (ki `&mut` ister) kullanılamıyor.
        let tx = self.conn().unchecked_transaction()?;
        tx.execute("DELETE FROM session", [])?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO session (tab_id, url, title, pinned, last_active, position)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for (sira, tab) in tabs.iter().enumerate() {
                stmt.execute(params![
                    tab.tab_id,
                    tab.url,
                    tab.title,
                    i64::from(tab.pinned),
                    tab.last_active,
                    sira as i64,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Kayıtlı oturumu sekme sırasıyla döndürür; oturum yoksa boş liste.
    pub fn load_session(&self) -> Result<Vec<TabState>> {
        let mut stmt = self.conn().prepare(
            "SELECT tab_id, url, title, pinned, last_active FROM session ORDER BY position",
        )?;
        let sekmeler = stmt
            .query_map([], satir_oku)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(sekmeler)
    }
}

/// Satırı `TabState`'e çevirir.
fn satir_oku(row: &Row<'_>) -> rusqlite::Result<TabState> {
    Ok(TabState {
        tab_id: row.get(0)?,
        url: row.get(1)?,
        title: row.get(2)?,
        pinned: row.get::<_, i64>(3)? != 0,
        last_active: row.get(4)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn depo() -> Store {
        Store::open_in_memory().unwrap()
    }

    fn sekme(tab_id: i64, url: &str, pinned: bool) -> TabState {
        TabState {
            tab_id,
            url: url.into(),
            title: format!("Sekme {tab_id}"),
            pinned,
            last_active: tab_id * 10,
        }
    }

    #[test]
    fn bos_depoda_oturum_bostur() {
        let depo = depo();
        assert!(depo.load_session().unwrap().is_empty());
    }

    #[test]
    fn oturum_kaydedilir_ve_sirayla_geri_gelir() {
        let depo = depo();
        let sekmeler = vec![
            sekme(3, "https://uc.test/", false),
            sekme(1, "https://bir.test/", true),
            sekme(2, "https://iki.test/", false),
        ];
        depo.save_session(&sekmeler).unwrap();

        let yuklenen = depo.load_session().unwrap();
        assert_eq!(
            yuklenen, sekmeler,
            "sıra, kimlik, sabitleme ve zaman aynen korunmalı"
        );
        assert_eq!(
            yuklenen[0].tab_id, 3,
            "sıra tab_id'ye göre değil, yazma sırasına göre"
        );
        assert!(yuklenen[1].pinned);
    }

    #[test]
    fn ikinci_kayit_oturumu_bastan_yazar() {
        let depo = depo();
        depo.save_session(&[sekme(1, "https://a.test/", false)])
            .unwrap();
        depo.save_session(&[
            sekme(2, "https://b.test/", false),
            sekme(3, "https://c.test/", true),
        ])
        .unwrap();

        let yuklenen = depo.load_session().unwrap();
        assert_eq!(yuklenen.len(), 2, "eski sekmeler temizlenmeli");
        assert_eq!(yuklenen[0].url, "https://b.test/");
        assert_eq!(yuklenen[1].url, "https://c.test/");
    }

    #[test]
    fn bos_liste_oturumu_temizler() {
        let depo = depo();
        depo.save_session(&[sekme(1, "https://a.test/", false)])
            .unwrap();
        depo.save_session(&[]).unwrap();
        assert!(depo.load_session().unwrap().is_empty());
    }
}
