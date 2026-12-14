//! Rastium reklam ve izleyici engelleme katmanı.
//!
//! Bu crate, CEF tarafından çağrılan sıcak yolun (her ağ isteği) ucuz kalması
//! için tasarlandı: filtre listeleri bir kez ayrıştırılıp derlenir, ardından
//! [`FilterEngine`] değişmez (immutable) olarak paylaşılır ve okuma sırasında
//! kilit alınmaz. Yalnızca sayaçlar atomiktir.
//!
//! Motor olarak [`adblock`] (Brave'in adblock-rust'ı) kullanılır; EasyList
//! biçimindeki listeler doğrudan yüklenebilir.

#![forbid(unsafe_code)]

pub mod engine;
pub mod lists;

use std::path::{Path, PathBuf};

pub use engine::{CosmeticPlan, FilterEngine, ResourceKind};
pub use lists::{
    CACHE_DIR_ENV, CUSTOM_RULES_FILE_NAME, EASYLIST_FILE_NAME, EASYPRIVACY_FILE_NAME,
    ENGINE_DAT_FILE_NAME, FILTER_LIST_FILES, append_custom_rule, cache_dir, easylist_path,
    read_custom_rules, write_custom_rules,
};

/// Reklam engelleme katmanının hata tipi.
#[derive(Debug)]
pub enum AdblockError {
    /// Verilen metinlerde tek bir geçerli kural satırı yok.
    EmptyFilterList,
    /// Önbellek dosyası okunamadı, yazılamadı ya da dizin oluşturulamadı.
    Io {
        /// Sorun yaşanan yol.
        path: PathBuf,
        /// Altta yatan G/Ç hatası.
        source: std::io::Error,
    },
    /// İkili motor önbelleği (`engine.dat`) çözülemedi; liste yeniden derlenmeli.
    Deserialization(String),
}

impl std::fmt::Display for AdblockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyFilterList => {
                write!(f, "filtre listelerinde geçerli kural bulunamadı")
            }
            Self::Io { path, source } => {
                write!(f, "{} okunamadı/yazılamadı: {source}", path.display())
            }
            Self::Deserialization(message) => {
                write!(f, "motor önbelleği çözülemedi: {message}")
            }
        }
    }
}

impl std::error::Error for AdblockError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::EmptyFilterList | Self::Deserialization(_) => None,
            Self::Io { source, .. } => Some(source),
        }
    }
}

/// Önbellekteki listeyi yükler; liste yoksa `None` döner.
///
/// Ağa çıkmaz: yalnızca [`cache_dir`] altındaki liste dosyaları ve varsa
/// derlenmiş `engine.dat` okunur.
pub fn load_cached() -> Result<Option<FilterEngine>, AdblockError> {
    load_cached_from(&cache_dir())
}

/// [`load_cached`]'ın açık dizin alan sürümü (testler ve özel kurulumlar için).
///
/// Sıra: `engine.dat` taze ise oradan yükle; çözülemezse (bozuk/eski biçim)
/// sessizce listelere düş ve önbelleği yeniden yaz. Listeler de yoksa `None`.
/// Önbellek yazımı en iyi çabadır: salt okunur dizinlerde yükleme yine başarılı olur.
pub fn load_cached_from(dir: &Path) -> Result<Option<FilterEngine>, AdblockError> {
    if lists::is_engine_dat_fresh(dir)
        && let Some(bytes) = lists::read_engine_dat(dir)?
        && let Ok(engine) = FilterEngine::from_serialized(&bytes)
    {
        return Ok(Some(engine));
    }

    let texts = lists::read_all_lists(dir)?;
    if texts.is_empty() {
        return Ok(None);
    }

    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let engine = FilterEngine::from_filter_lists(&refs)?;
    let _ = lists::write_engine_dat(dir, &engine.serialize());

    Ok(Some(engine))
}

/// Filtre listesini önbelleğe yazar ([`cache_dir`] altına).
pub fn save_cached(list: &str) -> Result<PathBuf, AdblockError> {
    save_cached_to(&cache_dir(), list)
}

/// [`save_cached`]'in açık dizin alan sürümü.
pub fn save_cached_to(dir: &Path, list: &str) -> Result<PathBuf, AdblockError> {
    save_list_to(dir, EASYLIST_FILE_NAME, list)
}

/// Verilen adla listeyi önbelleğe yazar ve eski motor önbelleğini geçersiz kılar.
///
/// `engine.dat` silinir; böylece liste değişikliği bir sonraki yüklemede
/// yeniden derlemeye yol açar (bayat önbellek sessizce kullanılmaz).
pub fn save_list_to(dir: &Path, file_name: &str, list: &str) -> Result<PathBuf, AdblockError> {
    let path = lists::write_list(dir, file_name, list)?;
    lists::remove_engine_dat(dir);
    Ok(path)
}
