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

pub use engine::{FilterEngine, ResourceKind};
pub use lists::{CACHE_DIR_ENV, EASYLIST_FILE_NAME, cache_dir, easylist_path};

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
        }
    }
}

impl std::error::Error for AdblockError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::EmptyFilterList => None,
            Self::Io { source, .. } => Some(source),
        }
    }
}

/// Önbellekteki listeyi yükler; dosya yoksa `None` döner.
///
/// Ağa çıkmaz: yalnızca [`cache_dir`] altındaki `easylist.txt` okunur.
pub fn load_cached() -> Result<Option<FilterEngine>, AdblockError> {
    load_cached_from(&cache_dir())
}

/// [`load_cached`]'ın açık dizin alan sürümü (testler ve özel kurulumlar için).
pub fn load_cached_from(dir: &Path) -> Result<Option<FilterEngine>, AdblockError> {
    match lists::read_easylist(dir)? {
        Some(text) => FilterEngine::from_filter_lists(&[&text]).map(Some),
        None => Ok(None),
    }
}

/// Filtre listesini önbelleğe yazar ([`cache_dir`] altına).
pub fn save_cached(list: &str) -> Result<PathBuf, AdblockError> {
    save_cached_to(&cache_dir(), list)
}

/// [`save_cached`]'in açık dizin alan sürümü.
pub fn save_cached_to(dir: &Path, list: &str) -> Result<PathBuf, AdblockError> {
    lists::write_easylist(dir, list)
}
