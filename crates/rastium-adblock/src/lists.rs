//! Filtre listesi yardımcıları: birleştirme, kural sayımı ve disk önbelleği.
//!
//! Önbellek düzeni:
//!
//! ```text
//! ~/.cache/rastium/filters/easylist.txt
//! ~/.cache/rastium/filters/easyprivacy.txt
//! ~/.cache/rastium/filters/engine.dat      # derlenmiş motor (ikili önbellek)
//! ```
//!
//! `RASTIUM_CACHE_DIR` tanımlıysa `filters` dizininin yerine o yol kullanılır.

use std::path::{Path, PathBuf};

use crate::AdblockError;

/// Önbellek dizinini değiştiren ortam değişkeni.
pub const CACHE_DIR_ENV: &str = "RASTIUM_CACHE_DIR";

/// Önbellekteki varsayılan liste dosyasının adı.
pub const EASYLIST_FILE_NAME: &str = "easylist.txt";

/// Önbellekteki izleyici listesi dosyasının adı.
pub const EASYPRIVACY_FILE_NAME: &str = "easyprivacy.txt";

/// Derlenmiş motorun ikili önbellek dosyasının adı.
pub const ENGINE_DAT_FILE_NAME: &str = "engine.dat";

/// Birlikte derlenen liste dosyaları (yükleme sırası korunur).
///
/// Dosyalardan yalnızca diskte var olanlar okunur; eksik liste atlanır.
pub const FILTER_LIST_FILES: &[&str] = &[
    EASYLIST_FILE_NAME,
    EASYPRIVACY_FILE_NAME,
    "ublock-filters.txt",
];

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

/// Diskteki tüm liste dosyalarını [`FILTER_LIST_FILES`] sırasıyla okur.
///
/// Var olmayan dosyalar atlanır (tek liste ile kurulum geçerlidir); diğer
/// G/Ç hataları çağırana döner. Hiç liste yoksa boş vektör döner.
pub fn read_all_lists(dir: &Path) -> Result<Vec<String>, AdblockError> {
    let mut texts = Vec::with_capacity(FILTER_LIST_FILES.len());
    for file_name in FILTER_LIST_FILES {
        let path = dir.join(file_name);
        match std::fs::read_to_string(&path) {
            Ok(text) => texts.push(text),
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => continue,
            Err(source) => return Err(AdblockError::Io { path, source }),
        }
    }
    Ok(texts)
}

/// Listeyi diske yazar; dizini gerekirse oluşturur ve yazılan yolu döner.
pub fn write_easylist(dir: &Path, text: &str) -> Result<PathBuf, AdblockError> {
    write_list(dir, EASYLIST_FILE_NAME, text)
}

/// Verilen adla listeyi diske yazar; dizini gerekirse oluşturur.
///
/// `engine.dat` temizliği çağıranın işidir (bkz. [`remove_engine_dat`]).
pub fn write_list(dir: &Path, file_name: &str, text: &str) -> Result<PathBuf, AdblockError> {
    std::fs::create_dir_all(dir).map_err(|source| AdblockError::Io {
        path: dir.to_path_buf(),
        source,
    })?;

    let path = dir.join(file_name);
    std::fs::write(&path, text).map_err(|source| AdblockError::Io {
        path: path.clone(),
        source,
    })?;

    Ok(path)
}

/// Derlenmiş motorun ikili önbelleğini okur; dosya yoksa `Ok(None)` döner.
pub fn read_engine_dat(dir: &Path) -> Result<Option<Vec<u8>>, AdblockError> {
    let path = dir.join(ENGINE_DAT_FILE_NAME);
    match std::fs::read(&path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(AdblockError::Io { path, source }),
    }
}

/// İkili önbelleği atomik olarak yazar ve yazılan yolu döner.
///
/// Önce `engine.dat.tmp` yazılır, sonra `engine.dat` üzerine taşınır; böylece
/// yarıda kalan bir yazma eski geçerli dosyayı bozmaz.
pub fn write_engine_dat(dir: &Path, bytes: &[u8]) -> Result<PathBuf, AdblockError> {
    std::fs::create_dir_all(dir).map_err(|source| AdblockError::Io {
        path: dir.to_path_buf(),
        source,
    })?;

    let path = dir.join(ENGINE_DAT_FILE_NAME);
    let tmp = dir.join(format!("{ENGINE_DAT_FILE_NAME}.tmp"));
    std::fs::write(&tmp, bytes).map_err(|source| AdblockError::Io {
        path: tmp.clone(),
        source,
    })?;
    std::fs::rename(&tmp, &path).map_err(|source| AdblockError::Io {
        path: path.clone(),
        source,
    })?;

    Ok(path)
}

/// İkili önbelleği siler (varsa); hata yutulur.
///
/// Liste değiştiğinde eski motor önbelleğinin geçersiz kılınması için kullanılır.
pub fn remove_engine_dat(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(ENGINE_DAT_FILE_NAME));
}

/// `engine.dat` var mı ve diskteki listelerden yeni mi?
///
/// Ölçüt: dosya var olmalı ve değişiklik zamanı, var olan her liste dosyasının
/// değişiklik zamanından küçük olmamalı. Herhangi bir üst veri çağrısı
/// başarısız olursa `false` döner (güvenli taraf: yeniden derle).
pub fn is_engine_dat_fresh(dir: &Path) -> bool {
    let dat_modified =
        match std::fs::metadata(dir.join(ENGINE_DAT_FILE_NAME)).and_then(|meta| meta.modified()) {
            Ok(modified) => modified,
            Err(_) => return false,
        };

    for file_name in FILTER_LIST_FILES {
        let modified = match std::fs::metadata(dir.join(file_name)) {
            Ok(meta) => meta,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return false,
        };
        let modified = match modified.modified() {
            Ok(modified) => modified,
            Err(_) => return false,
        };
        if modified > dat_modified {
            return false;
        }
    }

    true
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
