//! Reklam filtresi: `rastium-adblock` motorunun yüklenmesi ve istek engelleme.
//!
//! Motor arka planda güncellenebilir (filtre listeleri indirilir), bu yüzden
//! `RwLock` içinde `Arc` tutulur ve CEF ağ iş parçacıklarından okunur.

use cef::ResourceType;

use super::settings::settings;

/// Reklam filtresi: arka planda güncellenebilir, tüm iş parçacıklarından okunur.
static FILTER: std::sync::OnceLock<
    std::sync::RwLock<Option<std::sync::Arc<rastium_adblock::FilterEngine>>>,
> = std::sync::OnceLock::new();

fn filter_slot() -> &'static std::sync::RwLock<Option<std::sync::Arc<rastium_adblock::FilterEngine>>>
{
    FILTER.get_or_init(|| {
        let initial = rastium_adblock::load_cached()
            .ok()
            .flatten()
            .map(std::sync::Arc::new);
        std::sync::RwLock::new(initial)
    })
}

pub(super) fn adblock_engine() -> Option<std::sync::Arc<rastium_adblock::FilterEngine>> {
    filter_slot().read().ok().and_then(|g| g.clone())
}

/// Motorun oturum boyunca engellediği toplam istek sayısı.
///
/// Motor henüz yüklenmediyse (filtre listesi yok ya da indirme sürüyor)
/// sayac yoktur; bu durumda sıfır döner. Motorun kendi sayacı süreç ömrü
/// boyunca birikir, sekme kapanması onu sıfırlamaz.
pub(super) fn total_blocked_count() -> u64 {
    adblock_engine().map_or(0, |e| e.blocked_count())
}

/// Filtre listeleri: dosya adı ve indirme adresi.
const FILTER_SOURCES: [(&str, &str); 2] = [
    ("easylist.txt", "https://easylist.to/easylist/easylist.txt"),
    (
        "easyprivacy.txt",
        "https://easylist.to/easylist/easyprivacy.txt",
    ),
];

/// Önbellekte eksik liste varsa arka planda indirir (curl varsa).
///
/// `settings().adblock` kapalıysa hiçbir şey indirilmez. Listelerin tamamı
/// önbellekte ve motor zaten yüklüyse ağa hiç çıkılmaz. Her liste önce
/// `<ad>.part` dosyasına indirilir, başarılıysa yerine taşınır; yarıda kalan
/// indirme eski geçerli listeyi bozmaz.
pub(super) fn ensure_filters() {
    if !settings().adblock {
        return;
    }

    let dir = rastium_adblock::cache_dir();
    let missing: Vec<(&str, &str)> = FILTER_SOURCES
        .into_iter()
        .filter(|&(file, _)| !dir.join(file).is_file())
        .collect();
    if missing.is_empty() && adblock_engine().is_some() {
        return;
    }

    std::thread::spawn(move || {
        let _ = std::fs::create_dir_all(&dir);
        let mut downloaded = false;
        for (file, url) in missing {
            let part = dir.join(format!("{file}.part"));
            let ok = std::process::Command::new("curl")
                .args(["-fsSL", "--max-time", "120", url, "-o"])
                .arg(&part)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            // curl başarılı görünse de dosya boş kalabilir; taşımadan önce bak.
            if !ok || !part.is_file() {
                eprintln!("[adblock] {file} indirilemedi (curl yok veya ağ kapalı)");
                let _ = std::fs::remove_file(&part);
                continue;
            }
            if let Err(e) = std::fs::rename(&part, dir.join(file)) {
                eprintln!("[adblock] {file} yerine taşınamadı: {e}");
                let _ = std::fs::remove_file(&part);
                continue;
            }
            downloaded = true;
        }

        // Liste değiştiyse derlenmiş motor bayat: yeniden derlenmeli.
        if downloaded {
            rastium_adblock::lists::remove_engine_dat(&dir);
        }
        match rastium_adblock::load_cached() {
            Ok(Some(engine)) => {
                if let Ok(mut slot) = filter_slot().write() {
                    *slot = Some(std::sync::Arc::new(engine));
                }
                eprintln!("[adblock] filtre listeleri yüklendi");
            }
            Ok(None) => eprintln!("[adblock] önbellekte filtre listesi yok"),
            Err(e) => eprintln!("[adblock] filtre listesi yüklenemedi: {e}"),
        }
    });
}

/// CEF istek türünü adblock motorunun anladığı kaynak türüne çevirir.
///
/// `ResourceType` CEF'te bir sabit yapısıdır (enum değil), bu yüzden eşleme
/// `if` zinciriyle yapılır. Liste hâlinde tanınmayan türler `$image`,
/// `$script` gibi tür seçeneklerine takılmasın diye `Other` sayılır.
pub(super) fn map_resource_type(rt: ResourceType) -> rastium_adblock::ResourceKind {
    use rastium_adblock::ResourceKind;

    if rt == ResourceType::MAIN_FRAME {
        ResourceKind::Document
    } else if rt == ResourceType::SUB_FRAME {
        ResourceKind::Subdocument
    } else if rt == ResourceType::STYLESHEET {
        ResourceKind::Stylesheet
    } else if rt == ResourceType::SCRIPT {
        ResourceKind::Script
    } else if rt == ResourceType::IMAGE {
        ResourceKind::Image
    } else if rt == ResourceType::FONT_RESOURCE {
        ResourceKind::Font
    } else if rt == ResourceType::MEDIA {
        ResourceKind::Media
    } else if rt == ResourceType::XHR {
        ResourceKind::Xhr
    } else {
        ResourceKind::Other
    }
}

pub(super) fn adblock_blocks(
    url: &str,
    source: Option<&str>,
    kind: rastium_adblock::ResourceKind,
) -> bool {
    if !settings().adblock {
        return false;
    }
    let Some(engine) = adblock_engine() else {
        return false;
    };
    if !url.starts_with("http") {
        return false;
    }
    let blocked = engine.should_block(url, source, kind);
    if blocked {
        eprintln!("[adblock] engellendi: {url}");
    }
    blocked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cef_istek_turleri_adblock_turlerine_eslenir() {
        use rastium_adblock::ResourceKind;

        assert_eq!(
            map_resource_type(ResourceType::MAIN_FRAME),
            ResourceKind::Document
        );
        assert_eq!(
            map_resource_type(ResourceType::SUB_FRAME),
            ResourceKind::Subdocument
        );
        assert_eq!(
            map_resource_type(ResourceType::STYLESHEET),
            ResourceKind::Stylesheet
        );
        assert_eq!(
            map_resource_type(ResourceType::SCRIPT),
            ResourceKind::Script
        );
        assert_eq!(map_resource_type(ResourceType::IMAGE), ResourceKind::Image);
        assert_eq!(
            map_resource_type(ResourceType::FONT_RESOURCE),
            ResourceKind::Font
        );
        assert_eq!(map_resource_type(ResourceType::MEDIA), ResourceKind::Media);
        assert_eq!(map_resource_type(ResourceType::XHR), ResourceKind::Xhr);
    }

    #[test]
    fn taninmayan_istek_turu_diger_olarak_eslenir() {
        use rastium_adblock::ResourceKind;

        for tur in [
            ResourceType::FAVICON,
            ResourceType::PING,
            ResourceType::OBJECT,
            ResourceType::WORKER,
            ResourceType::PREFETCH,
        ] {
            assert_eq!(map_resource_type(tur), ResourceKind::Other);
        }
    }
}
