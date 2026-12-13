//! Yer imleri.
//!
//! Adres tekilliği veritabanı seviyesinde korunur (`url UNIQUE`): aynı sayfayı
//! iki kez yer imine eklemek yeni satır açmaz, var olanı tazeler.

use rusqlite::{Row, params};

use crate::Store;
use crate::error::Result;

/// Kaydedilmiş tek yer imi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    /// Boş dize "kök" (klasörsüz) anlamına gelir.
    pub folder: String,
    /// Unix zaman damgası (saniye); yazan taraf belirler.
    pub created_at: i64,
}

impl Store {
    /// Yer imini ekler ve satır kimliğini döndürür.
    ///
    /// Adres zaten kayıtlıysa hata değil: unvan, klasör ve zaman tazelenir,
    /// satır kimliği korunur (kimlik yer iminin kendisidir, ekleme anının değil).
    pub fn add_bookmark(
        &self,
        url: &str,
        title: &str,
        folder: &str,
        created_at: i64,
    ) -> Result<i64> {
        self.conn().execute(
            "INSERT INTO bookmarks (url, title, folder, created_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(url) DO UPDATE SET
                 title      = excluded.title,
                 folder     = excluded.folder,
                 created_at = excluded.created_at",
            params![url, title, folder, created_at],
        )?;
        // UPSERT güncelleme yolunda `last_insert_rowid` eski kalır; kimliği
        // adresten okumak iki yolda da doğru sonucu verir.
        let id =
            self.conn()
                .query_row("SELECT id FROM bookmarks WHERE url = ?1", [url], |row| {
                    row.get(0)
                })?;
        Ok(id)
    }

    /// Yer imini siler; kayıt var mıydı bilgisini döndürür.
    pub fn remove_bookmark(&self, url: &str) -> Result<bool> {
        Ok(self
            .conn()
            .execute("DELETE FROM bookmarks WHERE url = ?1", [url])?
            > 0)
    }

    /// Adres yer imlerinde kayıtlı mı?
    ///
    /// Tek satırlık varlık sorgusu: yıldız düğmesi her adres değişiminde
    /// bunu çağırdığı için satırları çekmek gereksiz maliyet olurdu.
    pub fn is_bookmarked(&self, url: &str) -> Result<bool> {
        Ok(self.conn().query_row(
            "SELECT EXISTS(SELECT 1 FROM bookmarks WHERE url = ?1)",
            [url],
            |row| row.get(0),
        )?)
    }

    /// Yer imlerini klasör adına göre, sonra unvana göre sıralı döndürür.
    ///
    /// `folder` `None` ise tüm klasörler gelir.
    pub fn bookmarks(&self, folder: Option<&str>) -> Result<Vec<Bookmark>> {
        let mut stmt = self.conn().prepare(
            "SELECT url, title, folder, created_at FROM bookmarks
             WHERE (?1 IS NULL OR folder = ?1)
             ORDER BY folder COLLATE NOCASE, title COLLATE NOCASE, id",
        )?;
        let kayitlar = stmt
            .query_map([folder], satir_oku)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(kayitlar)
    }
}

/// Satırı `Bookmark`'a çevirir.
fn satir_oku(row: &Row<'_>) -> rusqlite::Result<Bookmark> {
    Ok(Bookmark {
        url: row.get(0)?,
        title: row.get(1)?,
        folder: row.get(2)?,
        created_at: row.get(3)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn depo() -> Store {
        Store::open_in_memory().unwrap()
    }

    #[test]
    fn yer_imi_eklenir_ve_okunur() {
        let depo = depo();
        let id = depo
            .add_bookmark("https://ornek.test/", "Örnek", "Günlük", 100)
            .unwrap();
        assert!(id > 0);

        let kayitlar = depo.bookmarks(None).unwrap();
        assert_eq!(kayitlar.len(), 1);
        assert_eq!(
            kayitlar[0],
            Bookmark {
                url: "https://ornek.test/".into(),
                title: "Örnek".into(),
                folder: "Günlük".into(),
                created_at: 100,
            }
        );
    }

    #[test]
    fn ayni_adres_ikinci_kez_eklenince_guncellenir() {
        let depo = depo();
        let ilk = depo
            .add_bookmark("https://ornek.test/", "Eski", "", 100)
            .unwrap();
        let ikinci = depo
            .add_bookmark("https://ornek.test/", "Yeni", "Araçlar", 200)
            .unwrap();

        assert_eq!(ilk, ikinci, "satır kimliği korunmalı");
        let kayitlar = depo.bookmarks(None).unwrap();
        assert_eq!(kayitlar.len(), 1, "yinelenen satır açılmamalı");
        assert_eq!(kayitlar[0].title, "Yeni");
        assert_eq!(kayitlar[0].folder, "Araçlar");
        assert_eq!(kayitlar[0].created_at, 200);
    }

    #[test]
    fn yer_imi_silinir_ve_ikinci_silme_false_doner() {
        let depo = depo();
        depo.add_bookmark("https://ornek.test/", "", "", 1).unwrap();
        assert!(depo.remove_bookmark("https://ornek.test/").unwrap());
        assert!(!depo.remove_bookmark("https://ornek.test/").unwrap());
        assert!(depo.bookmarks(None).unwrap().is_empty());
    }

    #[test]
    fn yer_imi_varlik_sorgusu() {
        let depo = depo();
        assert!(
            !depo.is_bookmarked("https://ornek.test/").unwrap(),
            "boş depoda adres yer imli olmamalı"
        );

        depo.add_bookmark("https://ornek.test/", "Örnek", "", 1)
            .unwrap();
        assert!(
            depo.is_bookmarked("https://ornek.test/").unwrap(),
            "eklenen adres yer imli olmalı"
        );
        assert!(
            !depo.is_bookmarked("https://baska.test/").unwrap(),
            "başka adres yer imli olmamalı"
        );

        assert!(depo.remove_bookmark("https://ornek.test/").unwrap());
        assert!(
            !depo.is_bookmarked("https://ornek.test/").unwrap(),
            "silinen adres artık yer imli olmamalı"
        );
    }

    #[test]
    fn klasor_filtresi_ve_siralama() {
        let depo = depo();
        depo.add_bookmark("https://c.test/", "C", "İş", 1).unwrap();
        depo.add_bookmark("https://a.test/", "A", "İş", 2).unwrap();
        depo.add_bookmark("https://b.test/", "B", "Kişisel", 3)
            .unwrap();
        depo.add_bookmark("https://d.test/", "D", "", 4).unwrap();

        let is = depo.bookmarks(Some("İş")).unwrap();
        assert_eq!(
            is.iter().map(|y| y.title.as_str()).collect::<Vec<_>>(),
            vec!["A", "C"],
            "aynı klasörde unvana göre sıralanmalı"
        );

        assert_eq!(depo.bookmarks(Some("Kişisel")).unwrap().len(), 1);
        assert!(depo.bookmarks(Some("Yok")).unwrap().is_empty());

        let tumu = depo.bookmarks(None).unwrap();
        assert_eq!(tumu.len(), 4);
        assert_eq!(tumu[0].folder, "", "boş klasör başta gelir");
    }
}
