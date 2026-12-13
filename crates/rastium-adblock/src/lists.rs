//! Filtre listesi yardımcıları: birleştirme, kural sayımı ve disk önbelleği.
//!
//! Önbellek düzeni:
//!
//! ```text
//! ~/.cache/rastium/filters/easylist.txt
//! ```
//!
//! `RASTIUM_CACHE_DIR` tanımlıysa `filters` dizininin yerine o yol kullanılır.

use std::path::{Path, PathBuf};

use crate::AdblockError;

/// Önbellek dizinini değiştiren ortam değişkeni.
pub const CACHE_DIR_ENV: &str = "RASTIUM_CACHE_DIR";

/// Önbellekteki varsayılan liste dosyasının adı.
pub const EASYLIST_FILE_NAME: &str = "easylist.txt";

/// Listeleri tek bir metne çevirir; aralarına eksik satır sonlarını ekler.
pub fn join(lists: &[&str]) -> String {
    let mut joined = String::new();
    for list in lists {
        if !joined.is_empty() && !joined.ends_with('\n') {
            joined.push('\n');
        }
        joined.push_str(list);
    }
    joined
}

/// Yorum, boş satır ve `[...]` başlıkları hariç kural satırı sayısı.
///
/// Motor ayrıştırılamayan satırları attığı için bu sayı üst sınırdır; yine de
/// kullanıcıya "kaç kural yüklendi" bilgisini vermek için yeterince doğrudur.
pub fn count_rules(text: &str) -> usize {
    text.lines().filter(|line| is_rule_line(line)).count()
}

/// Satır bir filtre kuralı adayı mı?
fn is_rule_line(line: &str) -> bool {
    let trimmed = line.trim();
    !trimmed.is_empty() && !trimmed.starts_with('!') && !trimmed.starts_with('[')
}

/// Filtre listelerinin tutulduğu dizin.
///
/// Sıra: `RASTIUM_CACHE_DIR` → `XDG_CACHE_HOME`/rastium/filters →
/// `HOME`/.cache/rastium/filters → geçici dizin.
pub fn cache_dir() -> PathBuf {
    if let Some(dir) = non_empty_env(CACHE_DIR_ENV) {
        return dir;
    }
    cache_root().join("rastium").join("filters")
}

/// Önbellekteki EasyList dosyasının tam yolu.
pub fn easylist_path() -> PathBuf {
    cache_dir().join(EASYLIST_FILE_NAME)
}

fn cache_root() -> PathBuf {
    if let Some(dir) = non_empty_env("XDG_CACHE_HOME") {
        return dir;
    }
    if let Some(home) = non_empty_env("HOME") {
        return home.join(".cache");
    }
    std::env::temp_dir()
}

fn non_empty_env(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Diskteki listeyi okur; dosya yoksa `Ok(None)` döner.
pub fn read_easylist(dir: &Path) -> Result<Option<String>, AdblockError> {
    let path = dir.join(EASYLIST_FILE_NAME);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text)),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(AdblockError::Io { path, source }),
    }
}

/// Listeyi diske yazar; dizini gerekirse oluşturur ve yazılan yolu döner.
pub fn write_easylist(dir: &Path, text: &str) -> Result<PathBuf, AdblockError> {
    std::fs::create_dir_all(dir).map_err(|source| AdblockError::Io {
        path: dir.to_path_buf(),
        source,
    })?;

    let path = dir.join(EASYLIST_FILE_NAME);
    std::fs::write(&path, text).map_err(|source| AdblockError::Io {
        path: path.clone(),
        source,
    })?;

    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn birlestirme_satir_sonlarini_tamamlar() {
        assert_eq!(join(&["a\nb", "c"]), "a\nb\nc");
        assert_eq!(join(&["a\n", "b\n"]), "a\nb\n");
        assert_eq!(join(&[]), "");
    }

    #[test]
    fn kural_sayimi_yorum_ve_basliklari_atlar() {
        let text = "[Adblock Plus 2.0]\n! yorum\n\n||a.test^\nexample.com##.x\n";
        assert_eq!(count_rules(text), 2);
    }
}
