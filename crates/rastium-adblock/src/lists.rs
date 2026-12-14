//! Filtre listesi yardımcıları: birleştirme, kural sayımı ve disk önbelleği.
//!
//! Önbellek düzeni:
//!
//! ```text
//! ~/.cache/rastium/filters/easylist.txt
//! ~/.cache/rastium/filters/easyprivacy.txt
//! ~/.cache/rastium/filters/custom-rules.txt # kullanıcının kendi kuralları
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

/// Kullanıcının kendi eklediği kuralların dosya adı.
///
/// Liste dosyaları gibi EasyList biçimindedir; arayüzden eklenen kurallar burada
/// tutulur ve diğer listelerle birlikte derlenir.
pub const CUSTOM_RULES_FILE_NAME: &str = "custom-rules.txt";

/// Derlenmiş motorun ikili önbellek dosyasının adı.
pub const ENGINE_DAT_FILE_NAME: &str = "engine.dat";

/// Birlikte derlenen liste dosyaları (yükleme sırası korunur).
///
/// Dosyalardan yalnızca diskte var olanlar okunur; eksik liste atlanır.
pub const FILTER_LIST_FILES: &[&str] = &[
    EASYLIST_FILE_NAME,
    EASYPRIVACY_FILE_NAME,
    "ublock-filters.txt",
    CUSTOM_RULES_FILE_NAME,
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

/// Kullanıcının kendi kural dosyasını okur; dosya yoksa boş metin döner.
///
/// Eksik dosya hata değildir: kullanıcı hiç özel kural eklememiş olabilir.
pub fn read_custom_rules(dir: &Path) -> Result<String, AdblockError> {
    let path = dir.join(CUSTOM_RULES_FILE_NAME);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(text),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(source) => Err(AdblockError::Io { path, source }),
    }
}

/// Özel kural dosyasının tamamını yazar ve derlenmiş motor önbelleğini siler.
///
/// Dizin yoksa oluşturulur. `engine.dat` silindiği için içerik değişikliği bir
/// sonraki yüklemede yeniden derlemeye yol açar.
pub fn write_custom_rules(dir: &Path, content: &str) -> Result<(), AdblockError> {
    write_list(dir, CUSTOM_RULES_FILE_NAME, content)?;
    remove_engine_dat(dir);
    Ok(())
}

/// Tek bir kuralı özel kural dosyasının sonuna ekler.
///
/// Kural baştaki/sondaki boşluklardan arındırılır. Boş kural ya da dosyada
/// zaten bulunan bir kural (satır bazında, boşluklar yok sayılarak) için
/// `Ok(false)` döner ve dosyaya dokunulmaz. Gerçekten eklendiyse dosya yazılır,
/// `engine.dat` silinir ve `Ok(true)` döner.
pub fn append_custom_rule(dir: &Path, rule: &str) -> Result<bool, AdblockError> {
    let rule = rule.trim();
    if rule.is_empty() {
        return Ok(false);
    }

    let existing = read_custom_rules(dir)?;
    if existing.lines().any(|line| line.trim() == rule) {
        return Ok(false);
    }

    // Araya kural yapışmasın: önceki içerik satır sonuyla bitmiyorsa bir tane ekle.
    let mut content = existing;
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str(rule);
    content.push('\n');

    write_list(dir, CUSTOM_RULES_FILE_NAME, &content)?;
    remove_engine_dat(dir);
    Ok(true)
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
    use std::sync::atomic::{AtomicU32, Ordering};

    static SAYAC: AtomicU32 = AtomicU32::new(0);

    /// Test bitince silinen geçici dizin (harici bağımlılık yok).
    struct GeciciDizin {
        path: PathBuf,
    }

    impl GeciciDizin {
        fn yeni() -> Self {
            let sira = SAYAC.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "rastium-adblock-lists-{}-{sira}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for GeciciDizin {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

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

    #[test]
    fn ozel_kurallar_liste_dosyalari_arasinda_son_sirada() {
        assert_eq!(
            FILTER_LIST_FILES.last().copied(),
            Some(CUSTOM_RULES_FILE_NAME)
        );
        assert_eq!(CUSTOM_RULES_FILE_NAME, "custom-rules.txt");
    }

    #[test]
    fn ozel_kural_dosyasi_yoksa_bos_metin_doner() {
        let dir = GeciciDizin::yeni();

        let okunan = read_custom_rules(dir.path()).unwrap();
        assert!(okunan.is_empty(), "eksik dosya boş metin dönmeli");

        // Hiç dosya olmasa bile okuma hata vermez, dizin de yaratılmaz.
        assert!(!dir.path().join(CUSTOM_RULES_FILE_NAME).exists());
    }

    #[test]
    fn ozel_kurallar_yazilip_okunur_ve_onbellek_temizlenir() {
        let dir = GeciciDizin::yeni();
        write_engine_dat(dir.path(), b"RSTMADB1sahte").unwrap();
        assert!(dir.path().join(ENGINE_DAT_FILE_NAME).exists());

        let icerik = "! kendi kurallarım\n||reklam.test^\n";
        write_custom_rules(dir.path(), icerik).unwrap();

        assert_eq!(read_custom_rules(dir.path()).unwrap(), icerik);
        assert!(
            !dir.path().join(ENGINE_DAT_FILE_NAME).exists(),
            "içerik değişince motor önbelleği silinmeli"
        );
    }

    #[test]
    fn tekrar_eden_ozel_kural_eklenmez() {
        let dir = GeciciDizin::yeni();
        write_custom_rules(dir.path(), "! başlık\n||reklam.test^\n").unwrap();
        write_engine_dat(dir.path(), b"RSTMADB1sahte").unwrap();

        // Boşluklar yok sayılarak aynı kural: eklenmemeli ve önbellek korunmalı.
        assert!(!append_custom_rule(dir.path(), "  ||reklam.test^  ").unwrap());
        assert!(
            dir.path().join(ENGINE_DAT_FILE_NAME).exists(),
            "değişiklik yoksa önbellek silinmemeli"
        );
        assert_eq!(
            read_custom_rules(dir.path()).unwrap(),
            "! başlık\n||reklam.test^\n"
        );

        // Yeni kural eklenir, dosya satır sonuyla biter ve önbellek silinir.
        assert!(append_custom_rule(dir.path(), "||izleyici.test^").unwrap());
        assert!(
            !dir.path().join(ENGINE_DAT_FILE_NAME).exists(),
            "ekleme sonrası motor önbelleği silinmeli"
        );
        assert_eq!(
            read_custom_rules(dir.path()).unwrap(),
            "! başlık\n||reklam.test^\n||izleyici.test^\n"
        );
    }

    #[test]
    fn bos_ozel_kural_eklenmez() {
        let dir = GeciciDizin::yeni();
        write_engine_dat(dir.path(), b"RSTMADB1sahte").unwrap();

        assert!(!append_custom_rule(dir.path(), "").unwrap());
        assert!(!append_custom_rule(dir.path(), "   \t ").unwrap());

        assert!(
            dir.path().join(ENGINE_DAT_FILE_NAME).exists(),
            "boş kural önbelleği silmemeli"
        );
        assert!(
            !dir.path().join(CUSTOM_RULES_FILE_NAME).exists(),
            "boş kural dosya yaratmamalı"
        );
    }

    #[test]
    fn eksik_satir_sonu_olan_dosyaya_kural_eklenir() {
        let dir = GeciciDizin::yeni();
        write_custom_rules(dir.path(), "||eski.test^").unwrap();

        assert!(append_custom_rule(dir.path(), "||yeni.test^").unwrap());
        assert_eq!(
            read_custom_rules(dir.path()).unwrap(),
            "||eski.test^\n||yeni.test^\n",
            "kurallar aynı satıra yapışmamalı"
        );
    }

    #[test]
    fn ozel_kurallar_tum_listelere_dahil_edilir() {
        let dir = GeciciDizin::yeni();
        write_easylist(dir.path(), "! EasyList\n||reklam.test^\n").unwrap();
        write_custom_rules(dir.path(), "||izleyici.test^\n").unwrap();

        let texts = read_all_lists(dir.path()).unwrap();
        assert_eq!(texts.len(), 2, "iki liste birlikte okunmalı: {texts:?}");
        assert_eq!(
            texts.last().map(String::as_str),
            Some("||izleyici.test^\n"),
            "özel kurallar listenin sonunda gelmeli"
        );
    }
}
