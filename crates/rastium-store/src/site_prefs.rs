//! Site bazlı tercihler.
//!
//! Site başına yakınlaştırma oranı ve kalkan (reklam engelleme) durumu
//! tutulur. Anahtar adresin tamamı değil `host` kısmıdır: aynı sitenin tüm
//! sayfaları tek tercihi paylaşır.
//!
//! Kalkanı kapatılmış bir sitenin satırı, yakınlaştırma sıfır olsa bile
//! silinmez; aksi hâlde kullanıcının "bu sitede kalkan kapalı" kararı
//! kaybolurdu.

use rusqlite::{OptionalExtension, params};

use crate::Store;
use crate::error::Result;

/// Bu eşiğin altındaki oran "sıfır" sayılır; satır açılmaz, varsa silinir.
const SIFIR_ESIGI: f64 = 1e-6;

impl Store {
    /// Sitenin kayıtlı yakınlaştırma oranını döndürür.
    ///
    /// Kayıt yoksa ya da kayıtlı oran sıfır sayılacak kadar küçükse `None`
    /// döner: iki durum da "varsayılan görünüm" anlamına gelir.
    pub fn get_zoom_level(&self, host: &str) -> Result<Option<f64>> {
        let oran: Option<f64> = self
            .conn()
            .query_row(
                "SELECT zoom_level FROM site_prefs WHERE host = ?1",
                [host],
                |row| row.get(0),
            )
            .optional()?;
        Ok(oran.filter(|zoom| zoom.abs() >= SIFIR_ESIGI))
    }

    /// Sitenin yakınlaştırma oranını yazar.
    ///
    /// Oran sıfıra eşitse (varsayılan görünüm) satır yalnızca kalkan açıkken
    /// silinir; kalkan kapalıysa satır `zoom_level = 0.0` olarak korunur ki
    /// sitenin kalkan tercihi kaybolmasın.
    pub fn set_zoom_level(&self, host: &str, zoom: f64) -> Result<()> {
        if zoom.abs() < SIFIR_ESIGI {
            let conn = self.conn();
            conn.execute(
                "UPDATE site_prefs SET zoom_level = 0.0 WHERE host = ?1",
                [host],
            )?;
            conn.execute(
                "DELETE FROM site_prefs
                 WHERE host = ?1 AND abs(zoom_level) < ?2 AND shield_enabled = 1",
                params![host, SIFIR_ESIGI],
            )?;
            return Ok(());
        }
        self.conn().execute(
            "INSERT INTO site_prefs (host, zoom_level, shield_enabled) VALUES (?1, ?2, 1)
             ON CONFLICT(host) DO UPDATE SET zoom_level = excluded.zoom_level",
            params![host, zoom],
        )?;
        Ok(())
    }

    /// Sitenin kalkanının açık olup olmadığını döndürür.
    ///
    /// Kayıt yoksa varsayılan `true` döner: kalkan varsayılan olarak açıktır.
    pub fn get_shield_enabled(&self, host: &str) -> Result<bool> {
        let deger: Option<i64> = self
            .conn()
            .query_row(
                "SELECT shield_enabled FROM site_prefs WHERE host = ?1",
                [host],
                |row| row.get(0),
            )
            .optional()?;
        Ok(deger.map(|val| val != 0).unwrap_or(true))
    }

    /// Sitenin kalkan durumunu yazar.
    ///
    /// Kalkan açılırken yakınlaştırma kaydı olmayan satır (0.0 varsayılanıyla)
    /// hemen silinir; böylece "kalkan açık + yakınlaştırma yok" durumu
    /// veritabanında gereksiz satır bırakmaz.
    pub fn set_shield_enabled(&self, host: &str, enabled: bool) -> Result<()> {
        let deger = i32::from(enabled);
        let conn = self.conn();
        conn.execute(
            "INSERT INTO site_prefs (host, zoom_level, shield_enabled) VALUES (?1, 0.0, ?2)
             ON CONFLICT(host) DO UPDATE SET shield_enabled = excluded.shield_enabled",
            params![host, deger],
        )?;
        if enabled {
            conn.execute(
                "DELETE FROM site_prefs
                 WHERE host = ?1 AND abs(zoom_level) < ?2 AND shield_enabled = 1",
                params![host, SIFIR_ESIGI],
            )?;
        }
        Ok(())
    }

    /// Kalkanı kapatılmış sitelerin listesini alfabetik olarak döndürür.
    pub fn list_shield_disabled_hosts(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn()
            .prepare("SELECT host FROM site_prefs WHERE shield_enabled = 0 ORDER BY host")?;
        let hostlar = stmt
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(hostlar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn depo() -> Store {
        Store::open_in_memory().unwrap()
    }

    #[test]
    fn kayit_yoksa_none_doner() {
        let depo = depo();
        assert_eq!(depo.get_zoom_level("ornek.test").unwrap(), None);
    }

    #[test]
    fn oran_yazilir_ve_okunur() {
        let depo = depo();
        depo.set_zoom_level("ornek.test", 1.5).unwrap();
        assert_eq!(depo.get_zoom_level("ornek.test").unwrap(), Some(1.5));
        assert_eq!(
            depo.get_zoom_level("baska.test").unwrap(),
            None,
            "başka site etkilenmemeli"
        );
    }

    #[test]
    fn ayni_site_icin_ikinci_yazma_gunceller() {
        let depo = depo();
        depo.set_zoom_level("ornek.test", 1.25).unwrap();
        depo.set_zoom_level("ornek.test", 0.8).unwrap();
        assert_eq!(depo.get_zoom_level("ornek.test").unwrap(), Some(0.8));
    }

    #[test]
    fn sifira_donus_satiri_siler() {
        let depo = depo();
        depo.set_zoom_level("ornek.test", 2.0).unwrap();
        depo.set_zoom_level("ornek.test", 0.0).unwrap();
        assert_eq!(depo.get_zoom_level("ornek.test").unwrap(), None);

        // Eşiğin altındaki değerler de sıfır sayılır.
        depo.set_zoom_level("ornek.test", 1.5).unwrap();
        depo.set_zoom_level("ornek.test", 1e-9).unwrap();
        assert_eq!(depo.get_zoom_level("ornek.test").unwrap(), None);
    }

    #[test]
    fn kalkan_kayit_yoksa_varsayilan_olarak_etkindir() {
        let depo = depo();
        assert!(depo.get_shield_enabled("ornek.test").unwrap());

        // Yalnızca yakınlaştırma yazmak kalkanı kapatmamalı.
        depo.set_zoom_level("ornek.test", 1.5).unwrap();
        assert!(depo.get_shield_enabled("ornek.test").unwrap());
    }

    #[test]
    fn kalkan_kapatilip_yeniden_acilabilir() {
        let depo = depo();
        depo.set_shield_enabled("ornek.test", false).unwrap();
        assert!(!depo.get_shield_enabled("ornek.test").unwrap());

        depo.set_shield_enabled("ornek.test", true).unwrap();
        assert!(depo.get_shield_enabled("ornek.test").unwrap());
    }

    #[test]
    fn sifira_donus_kalkan_kapaliyken_kaydi_korur() {
        let depo = depo();
        depo.set_shield_enabled("ornek.test", false).unwrap();
        depo.set_zoom_level("ornek.test", 2.0).unwrap();
        depo.set_zoom_level("ornek.test", 0.0).unwrap();

        assert_eq!(
            depo.get_zoom_level("ornek.test").unwrap(),
            None,
            "sıfır oran okuma tarafında da yok sayılmalı"
        );
        assert!(
            !depo.get_shield_enabled("ornek.test").unwrap(),
            "kalkan kapalı kararı silinmemeli"
        );
    }

    #[test]
    fn kalkan_etkinlestirmek_sifir_olmayan_orani_korur() {
        let depo = depo();
        depo.set_zoom_level("ornek.test", 1.75).unwrap();
        depo.set_shield_enabled("ornek.test", true).unwrap();

        assert_eq!(depo.get_zoom_level("ornek.test").unwrap(), Some(1.75));
        assert!(depo.get_shield_enabled("ornek.test").unwrap());
    }

    #[test]
    fn kalkan_kapali_hostlar_listelenir() {
        let depo = depo();
        assert!(
            depo.list_shield_disabled_hosts().unwrap().is_empty(),
            "başlangıçta liste boş olmalı"
        );

        depo.set_shield_enabled("zeta.test", false).unwrap();
        depo.set_shield_enabled("alfa.test", false).unwrap();
        depo.set_shield_enabled("beta.test", true).unwrap();
        depo.set_zoom_level("gama.test", 1.5).unwrap();

        assert_eq!(
            depo.list_shield_disabled_hosts().unwrap(),
            vec!["alfa.test".to_string(), "zeta.test".to_string()]
        );
    }
}
