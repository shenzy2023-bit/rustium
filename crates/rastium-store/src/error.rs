//! Depo hataları.

use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;

use rusqlite::Error as SqliteError;

/// Depo işlemlerinin ortak sonucu.
pub type Result<T> = std::result::Result<T, StoreError>;

/// Depo katmanının tek hata türü.
#[derive(Debug)]
pub enum StoreError {
    /// SQLite'ın kendisinden gelen hata (sorgu, kısıt, kilit...).
    Sqlite(SqliteError),
    /// Veritabanı dosyasının konumu hazırlanamadı.
    Io { path: PathBuf, source: io::Error },
    /// Veritabanı, bu crate'in bildiğinden daha yeni bir şemaya sahip.
    ///
    /// Bu durumda yazmak veriyi bozardı; kullanıcı daha yeni bir Rastium
    /// sürümü açmalıdır.
    UnsupportedSchema { found: i64, supported: i64 },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(hata) => write!(f, "veritabanı hatası: {hata}"),
            Self::Io { path, source } => write!(
                f,
                "depolama klasörü hazırlanamadı ({}): {source}",
                path.display()
            ),
            Self::UnsupportedSchema { found, supported } => write!(
                f,
                "veritabanı şeması çok yeni: bulunan sürüm {found}, desteklenen {supported}"
            ),
        }
    }
}

impl Error for StoreError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Sqlite(hata) => Some(hata),
            Self::Io { source, .. } => Some(source),
            Self::UnsupportedSchema { .. } => None,
        }
    }
}

impl From<SqliteError> for StoreError {
    fn from(value: SqliteError) -> Self {
        Self::Sqlite(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_hatasi_metne_donusur_ve_kaynagi_vardir() {
        let hata: StoreError = SqliteError::QueryReturnedNoRows.into();
        assert!(hata.to_string().contains("veritabanı hatası"));
        assert!(hata.source().is_some());
    }

    #[test]
    fn io_hatasi_yolu_gosterir() {
        let hata = StoreError::Io {
            path: PathBuf::from("/yok/boyle/bir/yer"),
            source: io::Error::new(io::ErrorKind::PermissionDenied, "izin yok"),
        };
        let metin = hata.to_string();
        assert!(metin.contains("/yok/boyle/bir/yer"));
        assert!(metin.contains("izin yok"));
        assert!(hata.source().is_some());
    }

    #[test]
    fn yeni_sema_hatasi_surumleri_gosterir() {
        let hata = StoreError::UnsupportedSchema {
            found: 9,
            supported: 1,
        };
        let metin = hata.to_string();
        assert!(metin.contains('9') && metin.contains('1'));
        assert!(hata.source().is_none());
    }
}
