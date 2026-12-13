//! `rastium-adblock` uçtan uca testleri.
//!
//! Hepsi yereldir: ağ erişimi yok, önbellek testleri geçici dizin kullanır.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use rastium_adblock::load_cached_from;
use rastium_adblock::{FilterEngine, ResourceKind, load_cached, save_cached_to};

static SAYAC: AtomicU32 = AtomicU32::new(0);

/// Test bitince silinen geçici dizin (harici bağımlılık yok).
struct GeciciDizin {
    path: PathBuf,
}

impl GeciciDizin {
    fn yeni() -> Self {
        let sira = SAYAC.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("rastium-adblock-{}-{sira}", std::process::id()));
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

fn motor(kurallar: &[&str]) -> FilterEngine {
    let rules: Vec<String> = kurallar.iter().map(|k| (*k).to_string()).collect();
    FilterEngine::from_rules(&rules).unwrap()
}

#[test]
fn basit_kural_engeller() {
    let engine = motor(&["||example.com^"]);

    assert!(engine.should_block("https://example.com/a.js", None, ResourceKind::Script));
    assert!(!engine.should_block("https://example.org/x", None, ResourceKind::Script));
}

#[test]
fn istisna_kurali_engellemez() {
    let engine = motor(&["@@||example.com/ok^", "||example.com^"]);

    assert!(!engine.should_block("https://example.com/ok/x", None, ResourceKind::Script));
    assert!(engine.should_block("https://example.com/reklam/x", None, ResourceKind::Script));
}

#[test]
fn ucuncu_taraf_kuralina_kaynak_uygulanir() {
    let engine = motor(&["||ads.test^$third-party"]);

    assert!(engine.should_block(
        "https://ads.test/t.js",
        Some("https://site.test"),
        ResourceKind::Script
    ));
    assert!(!engine.should_block(
        "https://ads.test/t.js",
        Some("https://ads.test"),
        ResourceKind::Script
    ));
}

#[test]
fn kaynaksiz_istek_birinci_taraf_sayilir() {
    let engine = motor(&["||ads.test^$third-party"]);

    assert!(!engine.should_block("https://ads.test/", None, ResourceKind::Document));
}

#[test]
fn kaynak_turu_eslemesi_image_ile_sinirli() {
    let engine = motor(&["||cdn.test^$image"]);

    assert!(engine.should_block("https://cdn.test/a.png", None, ResourceKind::Image));
    assert!(!engine.should_block("https://cdn.test/a.js", None, ResourceKind::Script));
    assert!(!engine.should_block("https://cdn.test/a.json", None, ResourceKind::Xhr));
    assert!(!engine.should_block("https://cdn.test/a", None, ResourceKind::Other));
}

#[test]
fn kozmetik_secici_doner() {
    let engine = motor(&["example.com##.reklam"]);

    let seciciler = engine.cosmetic_selectors("https://example.com");
    assert!(
        seciciler.iter().any(|s| s == ".reklam"),
        "beklenen .reklam, gelen: {seciciler:?}"
    );
}

#[test]
fn bos_onbellek_dizini_none_doner() {
    let dir = GeciciDizin::yeni();

    assert!(load_cached_from(dir.path()).unwrap().is_none());
}

#[test]
fn onbellek_yazilip_geri_okunur() {
    let dir = GeciciDizin::yeni();
    let liste = "! baslik\n||example.com^\nexample.com##.reklam\n";

    let yazilan = save_cached_to(dir.path(), liste).unwrap();
    assert!(yazilan.ends_with("easylist.txt"));

    let engine = load_cached_from(dir.path())
        .unwrap()
        .expect("onbellek yuklenmeli");
    assert_eq!(engine.rule_count(), 2);
    assert!(engine.should_block("https://example.com/a.js", None, ResourceKind::Script));
}

#[test]
fn rule_count_ve_blocked_count_dogru() {
    let engine = motor(&["||example.com^", "||ads.test^", "example.com##.reklam"]);

    assert_eq!(engine.rule_count(), 3);
    assert_eq!(engine.blocked_count(), 0);

    assert!(engine.should_block("https://ads.test/x", None, ResourceKind::Script));
    assert_eq!(engine.blocked_count(), 1);

    assert!(!engine.should_block("https://temiz.test/x", None, ResourceKind::Script));
    assert_eq!(engine.blocked_count(), 1);

    assert!(engine.should_block("https://example.com/y", None, ResourceKind::Image));
    assert_eq!(engine.blocked_count(), 2);
}

#[test]
fn bos_liste_hatali() {
    let hata = FilterEngine::from_rules(&[]).unwrap_err();
    assert!(matches!(
        hata,
        rastium_adblock::AdblockError::EmptyFilterList
    ));

    let hata = FilterEngine::from_filter_lists(&["! yalnizca yorum\n\n"]).unwrap_err();
    assert!(matches!(
        hata,
        rastium_adblock::AdblockError::EmptyFilterList
    ));
}

#[test]
fn gecersiz_url_engellenmez() {
    let engine = motor(&["||example.com^"]);

    assert!(!engine.should_block("bu bir url degil", None, ResourceKind::Document));
    assert_eq!(engine.blocked_count(), 0);
}

#[test]
fn motor_paylasilabilir_ve_tur_eslemesi_tutarli() {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<FilterEngine>();

    assert_eq!(ResourceKind::Document.request_type_str(), "document");
    assert_eq!(ResourceKind::Subdocument.request_type_str(), "subdocument");
    assert_eq!(ResourceKind::Stylesheet.request_type_str(), "stylesheet");
    assert_eq!(ResourceKind::Script.request_type_str(), "script");
    assert_eq!(ResourceKind::Image.request_type_str(), "image");
    assert_eq!(ResourceKind::Font.request_type_str(), "font");
    assert_eq!(ResourceKind::Media.request_type_str(), "media");
    assert_eq!(ResourceKind::Xhr.request_type_str(), "xhr");
    assert_eq!(ResourceKind::Other.request_type_str(), "other");

    // Tipli eşleme, dize eşlemesiyle aynı varyantları hedeflemeli.
    assert_eq!(
        ResourceKind::Xhr.request_type(),
        adblock::request::RequestType::Xmlhttprequest
    );
    assert_eq!(
        ResourceKind::Image.request_type(),
        adblock::request::RequestType::Image
    );
}

#[test]
fn cache_dir_ortam_degiskenine_uyar() {
    // Süreç ortamını değiştirmiyoruz (2024 edition'da set_var unsafe);
    // yalnızca tanımlıysa yolun ondan geldiğini doğruluyoruz.
    if let Some(dir) = std::env::var_os("RASTIUM_CACHE_DIR") {
        assert_eq!(rastium_adblock::cache_dir(), PathBuf::from(dir));
    } else {
        assert!(rastium_adblock::easylist_path().ends_with("easylist.txt"));
        assert!(
            rastium_adblock::cache_dir().ends_with(Path::new("rastium").join("filters"))
                || rastium_adblock::cache_dir()
                    .to_string_lossy()
                    .contains("rastium")
        );
    }

    // load_cached() gerçek önbelleği okur: ağ yok, yalnızca dosya yokluğu.
    let _ = load_cached;
}

#[test]
fn easylist_bicimli_liste_yuklenir() {
    let engine = FilterEngine::from_filter_lists(&[
        "[Adblock Plus 2.0]\n! Title: Test Listesi\n||reklam.test^\n",
        "! ikinci liste\n||tracker.test^$third-party\nreklam.test##.banner\n",
    ])
    .unwrap();

    assert_eq!(engine.rule_count(), 3);
    assert!(engine.should_block("https://reklam.test/a.js", None, ResourceKind::Script));
    assert!(engine.should_block(
        "https://tracker.test/t.gif",
        Some("https://site.test"),
        ResourceKind::Image
    ));
    assert!(
        engine
            .cosmetic_selectors("https://reklam.test")
            .iter()
            .any(|s| s == ".banner")
    );
}
