//! Ziyaret geçmişi.
//!
//! Adres başına tek satır tutulur: aynı adres yeniden ziyaret edilirse sayaç
//! artar, unvan ve zaman tazelenir. Böylece geçmiş listesi "en son neredeydim"
//! sorusuna doğrudan cevap verir.

use rusqlite::{Row, params};

use crate::Store;
use crate::error::Result;

/// Geçmiş listesinde gösterilen tek kayıt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    /// Unix zaman damgası (saniye); yazan taraf belirler.
    pub visited_at: i64,
    /// Adresin kaç kez ziyaret edildiği (tek satırda birikir).
    pub visit_count: i64,
}

/// Tüm geçmiş sorgularının ortak seçimi.
const SECIM: &str = "SELECT url, title, visited_at, visit_count FROM history";

impl Store {
    /// Bir ziyareti kaydeder; adres zaten varsa sayacı artırır (UPSERT).
    ///
    /// `title` boş olabilir (sayfa başlığı henüz bilinmiyorsa).
    pub fn record_visit(&self, url: &str, title: &str, visited_at: i64) -> Result<()> {
        self.conn().execute(
            "INSERT INTO history (url, title, visited_at, visit_count)
             VALUES (?1, ?2, ?3, 1)
             ON CONFLICT(url) DO UPDATE SET
                 title       = excluded.title,
                 visited_at  = excluded.visited_at,
                 visit_count = history.visit_count + 1",
            params![url, title, visited_at],
        )?;
        Ok(())
    }

    /// Var olan bir geçmiş satırının unvanını tazeler.
    ///
    /// Sayfa başlığı çoğu zaman gezinmeden sonra geldiği için bu yol ayrı
    /// tutulur: `visit_count` ve `visited_at` **değişmez**, yalnızca unvan
    /// yazılır. Adres geçmişte yoksa `false` döner (yeni satır açılmaz).
    pub fn update_title(&self, url: &str, title: &str) -> Result<bool> {
        let satir = self.conn().execute(
            "UPDATE history SET title = ?1 WHERE url = ?2",
            params![title, url],
        )?;
        Ok(satir > 0)
    }

    /// En son ziyaret edilenlerden başlayarak `limit` kayıt döndürür.
    pub fn recent(&self, limit: usize) -> Result<Vec<HistoryEntry>> {
        let mut stmt = self.conn().prepare(&format!(
            "{SECIM} ORDER BY visited_at DESC, id DESC LIMIT ?1"
        ))?;
        let kayitlar = stmt
            .query_map([limit_siniri(limit)], satir_oku)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(kayitlar)
    }

    /// Adres veya unvanda `query` geçen kayıtları en yeniden eskiye döndürür.
    ///
    /// `query` içindeki `%` ve `_` desen karakteri olarak değil, düz metin
    /// olarak aranır: kullanıcı "yüzde yüz" yazınca her kayıt dönmemeli.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<HistoryEntry>> {
        let desen = like_deseni(query);
        let mut stmt = self.conn().prepare(&format!(
            "{SECIM} WHERE url LIKE ?1 ESCAPE '\\' OR title LIKE ?1 ESCAPE '\\' \
             ORDER BY visited_at DESC, id DESC LIMIT ?2"
        ))?;
        let kayitlar = stmt
            .query_map(params![desen, limit_siniri(limit)], satir_oku)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(kayitlar)
    }

    /// Geçmişin tamamını siler ve silinen kayıt sayısını döndürür.
    pub fn clear_history(&self) -> Result<usize> {
        Ok(self.conn().execute("DELETE FROM history", [])?)
    }
}

/// `usize` sınırını SQLite'ın anladığı `i64`'e indirger.
fn limit_siniri(limit: usize) -> i64 {
    i64::try_from(limit).unwrap_or(i64::MAX)
}

/// Satırı `HistoryEntry`'ye çevirir.
fn satir_oku(row: &Row<'_>) -> rusqlite::Result<HistoryEntry> {
    Ok(HistoryEntry {
        url: row.get(0)?,
        title: row.get(1)?,
        visited_at: row.get(2)?,
        visit_count: row.get(3)?,
    })
}

/// `%` ve `_` karakterlerini kaçırarak `LIKE` desenine sarar.
fn like_deseni(query: &str) -> String {
    let mut desen = String::with_capacity(query.len() + 2);
    desen.push('%');
    for karakter in query.chars() {
        if matches!(karakter, '\\' | '%' | '_') {
            desen.push('\\');
        }
        desen.push(karakter);
    }
    desen.push('%');
    desen
}

#[cfg(test)]
mod tests {
    use super::*;

    fn depo() -> Store {
        Store::open_in_memory().unwrap()
    }

    #[test]
    fn kayit_tutar_ve_ayni_adres_sayaci_artirir() {
        let depo = depo();
        depo.record_visit("https://ornek.test/", "İlk", 100)
            .unwrap();
        depo.record_visit("https://ornek.test/", "İkinci", 200)
            .unwrap();

        let kayitlar = depo.recent(10).unwrap();
        assert_eq!(kayitlar.len(), 1, "aynı adres ikinci satır açmamalı");
        assert_eq!(kayitlar[0].title, "İkinci", "unvan tazelenmeli");
        assert_eq!(kayitlar[0].visited_at, 200, "zaman tazelenmeli");
        assert_eq!(kayitlar[0].visit_count, 2, "sayaç artmalı");
    }

    #[test]
    fn unvan_guncellenir_ama_sayac_artmaz() {
        let depo = depo();
        depo.record_visit("https://ornek.test/", "", 100).unwrap();

        let guncellendi = depo
            .update_title("https://ornek.test/", "Gerçek başlık")
            .unwrap();
        assert!(guncellendi, "var olan adres için true dönmeli");

        let kayitlar = depo.recent(10).unwrap();
        assert_eq!(kayitlar.len(), 1);
        assert_eq!(kayitlar[0].title, "Gerçek başlık", "unvan yazılmalı");
        assert_eq!(kayitlar[0].visit_count, 1, "sayaç artmamalı");
        assert_eq!(kayitlar[0].visited_at, 100, "zaman tazelenmemeli");
    }

    #[test]
    fn unvan_guncelleme_gecmiste_olmayan_adres_icin_false_doner() {
        let depo = depo();
        depo.record_visit("https://ornek.test/", "Var olan", 100)
            .unwrap();

        let guncellendi = depo.update_title("https://yok.test/", "Yeni").unwrap();
        assert!(!guncellendi, "geçmişte olmayan adres için false dönmeli");

        let kayitlar = depo.recent(10).unwrap();
        assert_eq!(kayitlar.len(), 1, "yeni satır açılmamalı");
        assert_eq!(kayitlar[0].url, "https://ornek.test/");
        assert_eq!(kayitlar[0].title, "Var olan", "başka satır bozulmamalı");
    }

    #[test]
    fn farkli_adresler_ayri_satir_olarak_kaydolur() {
        let depo = depo();
        depo.record_visit("https://a.test/", "A", 1).unwrap();
        depo.record_visit("https://b.test/", "B", 2).unwrap();
        let kayitlar = depo.recent(10).unwrap();
        assert_eq!(kayitlar.len(), 2);
        assert_eq!(kayitlar[0].url, "https://b.test/");
        assert_eq!(kayitlar[0].visit_count, 1);
    }

    #[test]
    fn recent_en_yeniden_eskiye_siralar() {
        let depo = depo();
        depo.record_visit("https://eski.test/", "", 10).unwrap();
        depo.record_visit("https://orta.test/", "", 20).unwrap();
        depo.record_visit("https://yeni.test/", "", 30).unwrap();

        let adresler: Vec<String> = depo
            .recent(10)
            .unwrap()
            .into_iter()
            .map(|kayit| kayit.url)
            .collect();
        assert_eq!(
            adresler,
            vec![
                "https://yeni.test/",
                "https://orta.test/",
                "https://eski.test/"
            ]
        );
    }

    #[test]
    fn recent_limite_uyar() {
        let depo = depo();
        for (sira, zaman) in [1_i64, 2, 3].into_iter().enumerate() {
            depo.record_visit(&format!("https://{sira}.test/"), "", zaman)
                .unwrap();
        }
        assert_eq!(depo.recent(2).unwrap().len(), 2);
        assert_eq!(depo.recent(2).unwrap()[0].url, "https://2.test/");
        assert!(depo.recent(0).unwrap().is_empty());
    }

    #[test]
    fn arama_adres_ve_unvanda_bulur() {
        let depo = depo();
        depo.record_visit("https://haber.test/gun", "Günün özeti", 10)
            .unwrap();
        depo.record_visit("https://baska.test/", "Haber yok", 20)
            .unwrap();
        depo.record_visit("https://alakasiz.test/", "Spor", 30)
            .unwrap();

        let bulunan = depo.search("haber.test", 10).unwrap();
        assert_eq!(bulunan.len(), 1);
        assert_eq!(bulunan[0].url, "https://haber.test/gun");

        let bulunan = depo.search("Haber", 10).unwrap();
        assert_eq!(bulunan.len(), 2);
        // En yeni önce.
        assert_eq!(bulunan[0].url, "https://baska.test/");
    }

    #[test]
    fn arama_yuzde_ve_alt_cizgiyi_kacislar() {
        let depo = depo();
        depo.record_visit("https://ornek.test/a_b", "Alt çizgi", 10)
            .unwrap();
        depo.record_visit("https://ornek.test/axb", "Ara harf", 20)
            .unwrap();
        depo.record_visit("https://indirim.test/", "İndirim %50", 30)
            .unwrap();

        // Kaçış olmasaydı `a_b` deseni `axb`'yi de yakalardı.
        let bulunan = depo.search("a_b", 10).unwrap();
        assert_eq!(bulunan.len(), 1);
        assert_eq!(bulunan[0].url, "https://ornek.test/a_b");

        // Kaçış olmasaydı `%50` deseni hemen her şeyi yakalardı.
        let bulunan = depo.search("%50", 10).unwrap();
        assert_eq!(bulunan.len(), 1);
        assert_eq!(bulunan[0].url, "https://indirim.test/");

        // Ters bölü de düz metin olarak aranır.
        assert!(depo.search("\\", 10).unwrap().is_empty());
    }

    #[test]
    fn arama_limite_uyar() {
        let depo = depo();
        for sira in 0..5 {
            depo.record_visit(&format!("https://a{sira}.test/"), "", sira as i64)
                .unwrap();
        }
        assert_eq!(depo.search("a", 3).unwrap().len(), 3);
    }

    #[test]
    fn gecmis_temizlenir_ve_sayiyi_dondurur() {
        let depo = depo();
        depo.record_visit("https://a.test/", "", 1).unwrap();
        depo.record_visit("https://b.test/", "", 2).unwrap();
        depo.record_visit("https://b.test/", "", 3).unwrap();

        assert_eq!(depo.clear_history().unwrap(), 2);
        assert!(depo.recent(10).unwrap().is_empty());
        // Silme sonrası defter yeniden yazılabilir.
        depo.record_visit("https://a.test/", "", 4).unwrap();
        assert_eq!(depo.recent(10).unwrap()[0].visit_count, 1);
    }
}
