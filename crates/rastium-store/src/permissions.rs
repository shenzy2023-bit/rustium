//! Site bazlı izin kararları.
//!
//! Kamera, mikrofon, konum, bildirim ve pano izinleri site başına saklanır.
//! Anahtar adresin tamamı değil `host` kısmıdır: bir sitenin tüm sayfaları tek
//! kararı paylaşır.
//!
//! Kayıt bulunmaması "henüz sorulmadı" demektir, "engelli" demek değildir;
//! çağıran taraf kaydı olmayan izin için kullanıcıya sorar ve sonucu buraya
//! yazar. Karar değiştiğinde satır güncellenir, yeni satır açılmaz.

use rusqlite::{OptionalExtension, Row, params};

use crate::Store;
use crate::error::Result;

/// Yönetilen izin türleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionKind {
    /// Kamera erişimi.
    Camera,
    /// Mikrofon erişimi.
    Microphone,
    /// Konum (coğrafi konum) erişimi.
    Geolocation,
    /// Masaüstü bildirimi gösterme izni.
    Notifications,
    /// Pano okuma/yazma erişimi.
    Clipboard,
}

impl PermissionKind {
    /// Veritabanında saklanan kararlı anahtar.
    ///
    /// Anahtar metinleri arayüz dilinden bağımsızdır; etiket için
    /// [`PermissionKind::label_tr`] kullanılır.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Camera => "camera",
            Self::Microphone => "microphone",
            Self::Geolocation => "geolocation",
            Self::Notifications => "notifications",
            Self::Clipboard => "clipboard",
        }
    }

    /// Metin anahtarını izin türüne çevirir.
    ///
    /// Tanınmayan anahtar (ileri sürümden gelen bir satır) için `None` döner;
    /// böylece eski Rastium yeni bir izin türü yüzünden açılamaz hâle gelmez.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "camera" => Some(Self::Camera),
            "microphone" => Some(Self::Microphone),
            "geolocation" => Some(Self::Geolocation),
            "notifications" => Some(Self::Notifications),
            "clipboard" => Some(Self::Clipboard),
            _ => None,
        }
    }

    /// Ayarlar arayüzünde ve izin isteminde gösterilen Türkçe etiket.
    pub fn label_tr(&self) -> &'static str {
        match self {
            Self::Camera => "Kamera",
            Self::Microphone => "Mikrofon",
            Self::Geolocation => "Konum",
            Self::Notifications => "Bildirimler",
            Self::Clipboard => "Pano",
        }
    }
}

/// Bir site için verilmiş izin kararı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionDecision {
    /// İzin verildi; sayfa izni sormadan kullanabilir.
    Allow,
    /// İzin kalıcı olarak reddedildi; sayfa her seferinde engellenir.
    Deny,
}

impl PermissionDecision {
    /// Veritabanında saklanan kararlı anahtar.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Deny => "deny",
        }
    }

    /// Metin anahtarını karara çevirir.
    ///
    /// Tanınmayan anahtar için `None` döner: bilinmeyen bir karar sessizce
    /// "izinli" ya da "engelli" sayılmak yerine yok kabul edilir.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "allow" => Some(Self::Allow),
            "deny" => Some(Self::Deny),
            _ => None,
        }
    }

    /// Arayüzde gösterilen Türkçe etiket.
    pub fn label_tr(&self) -> &'static str {
        match self {
            Self::Allow => "İzinli",
            Self::Deny => "Engelli",
        }
    }
}

/// Depoda saklanan tek bir izin kaydı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SitePermission {
    /// Adresin host kısmı (örnek: `ornek.test`).
    pub host: String,
    /// Kaydın konusu olan izin.
    pub permission: PermissionKind,
    /// Verilen son karar.
    pub decision: PermissionDecision,
    /// Kararın son yazıldığı Unix zaman damgası (saniye).
    pub updated_at: i64,
}

/// Tüm izin sorgularının ortak seçimi.
const SECIM: &str = "SELECT host, permission, decision, updated_at FROM site_permissions";

impl Store {
    /// Sitenin belirli bir izin için kayıtlı kararını döndürür.
    ///
    /// Kayıt yoksa ya da saklanan metin tanınmıyorsa `None` döner; ikisi de
    /// "karar yok, kullanıcıya sor" anlamına gelir.
    pub fn get_permission(
        &self,
        host: &str,
        kind: PermissionKind,
    ) -> Result<Option<PermissionDecision>> {
        let karar: Option<String> = self
            .conn()
            .query_row(
                "SELECT decision FROM site_permissions WHERE host = ?1 AND permission = ?2",
                params![host, kind.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        Ok(karar.as_deref().and_then(PermissionDecision::parse))
    }

    /// Sitenin izin kararını yazar.
    ///
    /// Aynı site ve izin için kayıt varsa karar ve zaman damgası güncellenir;
    /// `(host, permission)` birincil anahtarı ikinci satıra izin vermez.
    pub fn set_permission(
        &self,
        host: &str,
        kind: PermissionKind,
        decision: PermissionDecision,
        now: i64,
    ) -> Result<()> {
        self.conn().execute(
            "INSERT INTO site_permissions (host, permission, decision, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(host, permission) DO UPDATE SET
                 decision = excluded.decision,
                 updated_at = excluded.updated_at",
            params![host, kind.as_str(), decision.as_str(), now],
        )?;
        Ok(())
    }

    /// Sitenin tek bir izin kararını siler.
    ///
    /// Silinecek kayıt varsa `true`, yoksa `false` döner. Silmek, kararı
    /// "henüz sorulmadı" durumuna geri döndürür.
    pub fn remove_permission(&self, host: &str, kind: PermissionKind) -> Result<bool> {
        let silinen = self.conn().execute(
            "DELETE FROM site_permissions WHERE host = ?1 AND permission = ?2",
            params![host, kind.as_str()],
        )?;
        Ok(silinen > 0)
    }

    /// İzin kayıtlarını host ve izin anahtarına göre sıralı döndürür.
    ///
    /// `host` verilirse yalnızca o sitenin kayıtları gelir; `None` verilirse
    /// depodaki tüm izinler listelenir. Tanınmayan izin/karar satırları
    /// listeye alınmaz.
    pub fn list_permissions(&self, host: Option<&str>) -> Result<Vec<SitePermission>> {
        let conn = self.conn();
        let kayitlar = match host {
            Some(host) => {
                let mut stmt = conn.prepare(&format!(
                    "{SECIM} WHERE host = ?1 ORDER BY host, permission"
                ))?;
                stmt.query_map([host], satir_oku)?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            }
            None => {
                let mut stmt = conn.prepare(&format!("{SECIM} ORDER BY host, permission"))?;
                stmt.query_map([], satir_oku)?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            }
        };
        Ok(kayitlar.into_iter().flatten().collect())
    }

    /// Bir sitenin bütün izin kararlarını siler ve silinen satır sayısını döndürür.
    ///
    /// "Bu site için tüm izinleri sıfırla" işlemi bunu kullanır.
    pub fn clear_permissions_for_host(&self, host: &str) -> Result<usize> {
        Ok(self
            .conn()
            .execute("DELETE FROM site_permissions WHERE host = ?1", [host])?)
    }
}

/// Satırı `SitePermission` kaydına çevirir.
///
/// Tanınmayan izin türü ya da karar `None` döndürür; `list_permissions` bu
/// satırları sessizce atlar.
fn satir_oku(row: &Row<'_>) -> rusqlite::Result<Option<SitePermission>> {
    let host: String = row.get(0)?;
    let izin: String = row.get(1)?;
    let karar: String = row.get(2)?;
    let zaman: i64 = row.get(3)?;
    let (Some(permission), Some(decision)) = (
        PermissionKind::parse(&izin),
        PermissionDecision::parse(&karar),
    ) else {
        return Ok(None);
    };
    Ok(Some(SitePermission {
        host,
        permission,
        decision,
        updated_at: zaman,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn depo() -> Store {
        Store::open_in_memory().unwrap()
    }

    #[test]
    fn izin_turleri_metne_ve_geri_doner() {
        let turler = [
            PermissionKind::Camera,
            PermissionKind::Microphone,
            PermissionKind::Geolocation,
            PermissionKind::Notifications,
            PermissionKind::Clipboard,
        ];
        for tur in turler {
            assert_eq!(
                PermissionKind::parse(tur.as_str()),
                Some(tur),
                "izin türü metne ve geri dönmeli: {}",
                tur.as_str()
            );
        }
        assert_eq!(PermissionKind::parse("bilinmeyen"), None);
        assert_eq!(PermissionKind::parse(""), None);
        assert_eq!(
            PermissionKind::parse("Camera"),
            None,
            "anahtar büyük harf duyarlı"
        );
    }

    #[test]
    fn izin_kararlari_metne_ve_geri_doner() {
        for karar in [PermissionDecision::Allow, PermissionDecision::Deny] {
            assert_eq!(PermissionDecision::parse(karar.as_str()), Some(karar));
        }
        assert_eq!(PermissionDecision::parse("belki"), None);
        assert_eq!(PermissionDecision::parse(""), None);
    }

    #[test]
    fn turkce_etiketler_dogru() {
        assert_eq!(PermissionKind::Camera.label_tr(), "Kamera");
        assert_eq!(PermissionKind::Microphone.label_tr(), "Mikrofon");
        assert_eq!(PermissionKind::Geolocation.label_tr(), "Konum");
        assert_eq!(PermissionKind::Notifications.label_tr(), "Bildirimler");
        assert_eq!(PermissionKind::Clipboard.label_tr(), "Pano");
        assert_eq!(PermissionDecision::Allow.label_tr(), "İzinli");
        assert_eq!(PermissionDecision::Deny.label_tr(), "Engelli");
    }

    #[test]
    fn kayit_yoksa_none_doner() {
        let depo = depo();
        assert_eq!(
            depo.get_permission("ornek.test", PermissionKind::Camera)
                .unwrap(),
            None
        );
    }

    #[test]
    fn izin_yazilir_ve_okunur() {
        let depo = depo();
        depo.set_permission(
            "ornek.test",
            PermissionKind::Camera,
            PermissionDecision::Allow,
            100,
        )
        .unwrap();

        assert_eq!(
            depo.get_permission("ornek.test", PermissionKind::Camera)
                .unwrap(),
            Some(PermissionDecision::Allow)
        );
        assert_eq!(
            depo.get_permission("ornek.test", PermissionKind::Microphone)
                .unwrap(),
            None,
            "aynı sitenin başka izni etkilenmemeli"
        );
        assert_eq!(
            depo.get_permission("baska.test", PermissionKind::Camera)
                .unwrap(),
            None,
            "başka sitenin aynı izni etkilenmemeli"
        );
    }

    #[test]
    fn ayni_izin_ikinci_yazmada_guncellenir() {
        let depo = depo();
        depo.set_permission(
            "ornek.test",
            PermissionKind::Camera,
            PermissionDecision::Allow,
            100,
        )
        .unwrap();
        depo.set_permission(
            "ornek.test",
            PermissionKind::Camera,
            PermissionDecision::Deny,
            250,
        )
        .unwrap();

        assert_eq!(
            depo.get_permission("ornek.test", PermissionKind::Camera)
                .unwrap(),
            Some(PermissionDecision::Deny),
            "son karar geçerli olmalı"
        );

        let kayitlar = depo.list_permissions(Some("ornek.test")).unwrap();
        assert_eq!(kayitlar.len(), 1, "UPSERT ikinci satır açmamalı");
        assert_eq!(kayitlar[0].updated_at, 250);
    }

    #[test]
    fn izin_silinir_ve_sonuc_bildirilir() {
        let depo = depo();
        depo.set_permission(
            "ornek.test",
            PermissionKind::Microphone,
            PermissionDecision::Deny,
            10,
        )
        .unwrap();

        assert!(
            depo.remove_permission("ornek.test", PermissionKind::Microphone)
                .unwrap(),
            "var olan kayıt true dönmeli"
        );
        assert_eq!(
            depo.get_permission("ornek.test", PermissionKind::Microphone)
                .unwrap(),
            None
        );
        assert!(
            !depo
                .remove_permission("ornek.test", PermissionKind::Microphone)
                .unwrap(),
            "ikinci silme false dönmeli"
        );
    }

    #[test]
    fn izinler_host_ve_ture_gore_siralanir() {
        let depo = depo();
        depo.set_permission(
            "zeta.test",
            PermissionKind::Camera,
            PermissionDecision::Allow,
            1,
        )
        .unwrap();
        depo.set_permission(
            "alfa.test",
            PermissionKind::Notifications,
            PermissionDecision::Deny,
            2,
        )
        .unwrap();
        depo.set_permission(
            "alfa.test",
            PermissionKind::Clipboard,
            PermissionDecision::Allow,
            3,
        )
        .unwrap();
        depo.set_permission(
            "orta.test",
            PermissionKind::Geolocation,
            PermissionDecision::Deny,
            4,
        )
        .unwrap();

        let hepsi = depo.list_permissions(None).unwrap();
        let anahtarlar: Vec<(String, &'static str)> = hepsi
            .iter()
            .map(|kayit| (kayit.host.clone(), kayit.permission.as_str()))
            .collect();
        assert_eq!(
            anahtarlar,
            vec![
                ("alfa.test".to_string(), "clipboard"),
                ("alfa.test".to_string(), "notifications"),
                ("orta.test".to_string(), "geolocation"),
                ("zeta.test".to_string(), "camera"),
            ],
            "sıralama host ve izin anahtarına göre olmalı"
        );
    }

    #[test]
    fn listeleme_hosta_gore_filtrelenir() {
        let depo = depo();
        depo.set_permission(
            "alfa.test",
            PermissionKind::Camera,
            PermissionDecision::Allow,
            5,
        )
        .unwrap();
        depo.set_permission(
            "alfa.test",
            PermissionKind::Microphone,
            PermissionDecision::Deny,
            6,
        )
        .unwrap();
        depo.set_permission(
            "beta.test",
            PermissionKind::Camera,
            PermissionDecision::Deny,
            7,
        )
        .unwrap();

        let alfa = depo.list_permissions(Some("alfa.test")).unwrap();
        assert_eq!(alfa.len(), 2);
        assert_eq!(
            alfa,
            vec![
                SitePermission {
                    host: "alfa.test".into(),
                    permission: PermissionKind::Camera,
                    decision: PermissionDecision::Allow,
                    updated_at: 5,
                },
                SitePermission {
                    host: "alfa.test".into(),
                    permission: PermissionKind::Microphone,
                    decision: PermissionDecision::Deny,
                    updated_at: 6,
                },
            ]
        );

        assert!(
            depo.list_permissions(Some("yok.test")).unwrap().is_empty(),
            "kaydı olmayan site boş liste döndürmeli"
        );
        assert_eq!(depo.list_permissions(None).unwrap().len(), 3);
    }

    #[test]
    fn hostun_izinleri_temizlenir_ve_sayilir() {
        let depo = depo();
        for izin in [PermissionKind::Camera, PermissionKind::Clipboard] {
            depo.set_permission("alfa.test", izin, PermissionDecision::Deny, 1)
                .unwrap();
        }
        depo.set_permission(
            "beta.test",
            PermissionKind::Camera,
            PermissionDecision::Allow,
            2,
        )
        .unwrap();

        assert_eq!(depo.clear_permissions_for_host("alfa.test").unwrap(), 2);
        assert!(
            depo.list_permissions(Some("alfa.test")).unwrap().is_empty(),
            "sitenin tüm izinleri silinmeli"
        );
        assert_eq!(
            depo.list_permissions(None).unwrap().len(),
            1,
            "başka sitenin kaydı korunmalı"
        );
        assert_eq!(
            depo.clear_permissions_for_host("alfa.test").unwrap(),
            0,
            "boş sitede 0 dönmeli"
        );
    }

    #[test]
    fn taninmayan_satirlar_listeden_atlanir() {
        let depo = depo();
        depo.set_permission(
            "alfa.test",
            PermissionKind::Camera,
            PermissionDecision::Allow,
            1,
        )
        .unwrap();
        // İleriden gelen (bu sürümün tanımadığı) iki satır: biri bilinmeyen
        // izin türü, diğeri bilinmeyen karar.
        depo.conn()
            .execute(
                "INSERT INTO site_permissions (host, permission, decision, updated_at)
                 VALUES ('alfa.test', 'midi', 'allow', 2),
                        ('beta.test', 'camera', 'belki', 3)",
                [],
            )
            .unwrap();

        let kayitlar = depo.list_permissions(Some("alfa.test")).unwrap();
        assert_eq!(kayitlar.len(), 1, "yalnızca tanınan kayıt listelenmeli");
        assert_eq!(
            depo.list_permissions(None).unwrap().len(),
            1,
            "bilinmeyen kararlı satır da listeye girmemeli"
        );
        assert_eq!(kayitlar[0].permission, PermissionKind::Camera);
        assert_eq!(kayitlar[0].decision, PermissionDecision::Allow);

        assert_eq!(
            depo.get_permission("alfa.test", PermissionKind::Camera)
                .unwrap(),
            Some(PermissionDecision::Allow),
            "geçerli karar döner"
        );
    }
}
