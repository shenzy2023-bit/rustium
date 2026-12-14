//! `rastium-adblock` uçtan uca testleri.
//!
//! Hepsi yereldir: ağ erişimi yok, önbellek testleri geçici dizin kullanır.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use rastium_adblock::load_cached_from;
use rastium_adblock::{
    CUSTOM_RULES_FILE_NAME, EASYLIST_FILE_NAME, EASYPRIVACY_FILE_NAME, ENGINE_DAT_FILE_NAME,
    FilterEngine, ResourceKind, append_custom_rule, load_cached, read_custom_rules, save_cached_to,
    save_list_to, write_custom_rules,
};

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

#[test]
fn serilestirilmis_motor_geri_yuklenir() {
    let engine = motor(&[
        "||reklam.test^",
        "example.com##.reklam",
        "||tracker.test^$third-party",
    ]);
    assert_eq!(engine.rule_count(), 3);

    let bytes = engine.serialize();
    assert_eq!(&bytes[..8], b"RSTMADB1", "imza yazilmali");
    assert_eq!(
        u64::from_le_bytes(bytes[8..16].try_into().unwrap()),
        3,
        "kural sayisi baslikta tasinmali"
    );

    let geri = FilterEngine::from_serialized(&bytes).expect("cozulmeli");

    // Kural sayisi basliktan, davranis ise govdeden gelir.
    assert_eq!(geri.rule_count(), 3);
    assert_eq!(geri.blocked_count(), 0, "sayaclar sifirdan baslar");
    assert!(geri.should_block("https://reklam.test/a.js", None, ResourceKind::Script));
    assert!(geri.should_block(
        "https://tracker.test/t.gif",
        Some("https://site.test"),
        ResourceKind::Image
    ));
    assert!(!geri.should_block("https://temiz.test/x", None, ResourceKind::Script));
    assert_eq!(geri.blocked_count(), 2);

    // Kozmetik kurallar da govdede korunmali.
    assert!(
        geri.cosmetic_selectors("https://example.com")
            .iter()
            .any(|s| s == ".reklam"),
        "kozmetik secici kaybolmamali"
    );

    // Yeni ornek bagimsiz calismali (paylasilan durum yok).
    assert_eq!(engine.blocked_count(), 0);
}

#[test]
fn gecersiz_engine_dat_basligi_hata_verir() {
    let hata = FilterEngine::from_serialized(b"").unwrap_err();
    assert!(matches!(
        hata,
        rastium_adblock::AdblockError::Deserialization(_)
    ));

    // 16 bayttan kisa tampon baslik sayilmaz.
    let hata = FilterEngine::from_serialized(b"RSTMADB1").unwrap_err();
    assert!(matches!(
        hata,
        rastium_adblock::AdblockError::Deserialization(_)
    ));

    // Imza yanlis, govde onemsiz.
    let mut bozuk = vec![0u8; 32];
    bozuk[..8].copy_from_slice(b"YANLIS!!");
    let hata = FilterEngine::from_serialized(&bozuk).unwrap_err();
    assert!(matches!(
        hata,
        rastium_adblock::AdblockError::Deserialization(_)
    ));
    assert!(hata.to_string().contains("geçersiz başlık"));
}

#[test]
fn onbellek_engine_dat_olusturur_ve_kullanir() {
    let dir = GeciciDizin::yeni();
    let dat = dir.path().join(ENGINE_DAT_FILE_NAME);
    let liste = "! baslik\n||reklam.test^\nreklam.test##.banner\n";

    save_cached_to(dir.path(), liste).unwrap();
    assert!(!dat.exists(), "liste yazmak eski motoru siler");

    // Ilk yukleme: listelerden derlenir ve engine.dat yazilir.
    let engine = load_cached_from(dir.path())
        .unwrap()
        .expect("onbellek yuklenmeli");
    assert_eq!(engine.rule_count(), 2);
    assert!(dat.exists(), "ilk yukleme engine.dat yaratmali");

    // Ikinci yukleme dogrudan ikili onbellekten gelmeli: liste silinse bile
    // motor ayakta kalmali, yani .txt yeniden okunmamis olur.
    std::fs::remove_file(dir.path().join(EASYLIST_FILE_NAME)).unwrap();
    let engine = load_cached_from(dir.path())
        .unwrap()
        .expect("engine.dat tek basina yeterli");
    assert_eq!(engine.rule_count(), 2);
    assert!(engine.should_block("https://reklam.test/a.js", None, ResourceKind::Script));
    assert!(
        engine
            .cosmetic_selectors("https://reklam.test")
            .iter()
            .any(|s| s == ".banner")
    );
}

#[test]
fn bozuk_engine_dat_listeden_yeniden_derlenir() {
    let dir = GeciciDizin::yeni();
    let dat = dir.path().join(ENGINE_DAT_FILE_NAME);
    let liste = "! baslik\n||reklam.test^\n";

    save_cached_to(dir.path(), liste).unwrap();
    // Liste yazildiktan SONRA bozuk onbellek yaz: taze gorunur ama cozulemez.
    // Kisa bekleme, dosya sistemi zaman damgasi cozunurlugune karsi guvenli taraf.
    std::thread::sleep(std::time::Duration::from_millis(10));
    std::fs::write(&dat, b"bu bir engine.dat degil").unwrap();
    assert!(rastium_adblock::lists::is_engine_dat_fresh(dir.path()));

    let engine = load_cached_from(dir.path())
        .unwrap()
        .expect("listeden yeniden derlenmeli");
    assert_eq!(engine.rule_count(), 1);
    assert!(engine.should_block("https://reklam.test/a.js", None, ResourceKind::Script));

    // Onbellek onarilmis olmali: gecerli imza ve ikinci yukleme .txt olmadan calisir.
    let onarilmis = std::fs::read(&dat).unwrap();
    assert_eq!(&onarilmis[..8], b"RSTMADB1", "engine.dat onarilmali");

    std::fs::remove_file(dir.path().join(EASYLIST_FILE_NAME)).unwrap();
    let engine = load_cached_from(dir.path())
        .unwrap()
        .expect("onarilmis onbellek kullanilmali");
    assert_eq!(engine.rule_count(), 1);
}

#[test]
fn cok_listeli_yukleme_iki_listenin_kuralini_uygular() {
    let dir = GeciciDizin::yeni();

    save_list_to(
        dir.path(),
        EASYLIST_FILE_NAME,
        "! EasyList\n||reklam.test^\n",
    )
    .unwrap();
    save_list_to(
        dir.path(),
        EASYPRIVACY_FILE_NAME,
        "! EasyPrivacy\n||tracker.test^$third-party\n",
    )
    .unwrap();

    let engine = load_cached_from(dir.path())
        .unwrap()
        .expect("iki liste birlikte yuklenmeli");
    assert_eq!(engine.rule_count(), 2);

    assert!(engine.should_block("https://reklam.test/a.js", None, ResourceKind::Script));
    assert!(engine.should_block(
        "https://tracker.test/t.gif",
        Some("https://site.test"),
        ResourceKind::Image
    ));
    assert!(!engine.should_block("https://temiz.test/x", None, ResourceKind::Script));

    // Diskteki listeler, motorun ikili onbellegi ve tazelik kontrolu tutarli.
    assert!(dir.path().join(ENGINE_DAT_FILE_NAME).exists());
    assert!(rastium_adblock::lists::is_engine_dat_fresh(dir.path()));
}

#[test]
fn genel_sinif_ve_kimlik_secicileri_bulunur() {
    let engine = motor(&["##.ad-box", "###promo-top"]);
    let plan = engine.cosmetic_plan("https://site.test");

    // Ayni sinif ve kimlik birden fazla kez bildiriliyor: cikti tekrarsiz olmali.
    let seciciler = engine.hidden_class_id_selectors(
        &["ad-box", "normal", "ad-box"],
        &["promo-top", "promo-top"],
        &plan.exceptions,
    );

    assert!(
        seciciler.iter().any(|s| s == ".ad-box"),
        "beklenen .ad-box, gelen: {seciciler:?}"
    );
    assert!(
        seciciler.iter().any(|s| s == "#promo-top"),
        "beklenen #promo-top, gelen: {seciciler:?}"
    );
    assert!(
        !seciciler.iter().any(|s| s == ".normal"),
        "eslesmeyen sinif donmemeli, gelen: {seciciler:?}"
    );

    // Sirali ve tekrarsiz: siralanmis+tekillestirilmis kopyayla ayni olmali.
    let mut beklenen = seciciler.clone();
    beklenen.sort();
    beklenen.dedup();
    assert_eq!(seciciler, beklenen, "cikti sirali ve tekrarsiz olmali");

    let mut gorulen = seciciler.clone();
    gorulen.dedup();
    assert_eq!(
        gorulen.len(),
        seciciler.len(),
        "tekrar eden secici olmamali: {seciciler:?}"
    );
}

#[test]
fn kozmetik_istisna_ve_generichide_uygulanir() {
    let engine = motor(&[
        "##.ad-box",
        "example.com#@#.ad-box",
        "@@||clean.test^$generichide",
    ]);

    // Alan adina ozel #@# istisnasi genel kurali devre disi birakir.
    let plan = engine.cosmetic_plan("https://example.com");
    let seciciler = engine.hidden_class_id_selectors(&["ad-box"], &[] as &[&str], &plan.exceptions);
    assert!(
        seciciler.is_empty(),
        "istisna nedeniyle secici donmemeli, gelen: {seciciler:?}"
    );

    // $generichide istisnasi bayragi kaldirir.
    let plan = engine.cosmetic_plan("https://clean.test");
    assert!(plan.generichide, "clean.test icin generichide true olmali");

    // Istisnasi olmayan sitede ayni kural hala gecerli.
    let plan = engine.cosmetic_plan("https://baska.test");
    assert!(
        !plan.generichide,
        "generichide yalnizca istisnali sitede olmali"
    );
    let seciciler = engine.hidden_class_id_selectors(&["ad-box"], &[] as &[&str], &plan.exceptions);
    assert!(
        seciciler.iter().any(|s| s == ".ad-box"),
        "genel kural uygulanmali, gelen: {seciciler:?}"
    );
}

#[test]
fn ozel_kurallar_motora_yuklenir() {
    let dir = GeciciDizin::yeni();

    // Yalnizca custom-rules.txt var: motor tek basina ondan derlenmeli.
    write_custom_rules(
        dir.path(),
        "! kendi kurallarim\n||reklam.test^\nreklam.test##.banner\n",
    )
    .unwrap();
    assert!(dir.path().join(CUSTOM_RULES_FILE_NAME).exists());

    let engine = load_cached_from(dir.path())
        .unwrap()
        .expect("ozel kurallar tek basina yuklenmeli");
    assert_eq!(engine.rule_count(), 2);
    assert!(engine.should_block("https://reklam.test/a.js", None, ResourceKind::Script));
    assert!(
        engine
            .cosmetic_selectors("https://reklam.test")
            .iter()
            .any(|s| s == ".banner"),
        "custom-rules.txt icindeki kozmetik kural uygulanmali"
    );
    assert!(!engine.should_block("https://temiz.test/x", None, ResourceKind::Script));

    // Derlenen motor ikili onbellege de yazilmis olmali.
    assert!(dir.path().join(ENGINE_DAT_FILE_NAME).exists());
}

#[test]
fn ozel_kural_eklemek_onbellegi_gecersiz_kilar() {
    let dir = GeciciDizin::yeni();
    let dat = dir.path().join(ENGINE_DAT_FILE_NAME);

    save_cached_to(dir.path(), "! EasyList\n||reklam.test^\n").unwrap();
    let engine = load_cached_from(dir.path())
        .unwrap()
        .expect("easylist yuklenmeli");
    assert_eq!(engine.rule_count(), 1);
    assert!(dat.exists(), "ilk yukleme engine.dat yaratmali");
    assert!(!engine.should_block("https://izleyici.test/x", None, ResourceKind::Script));

    // Yeni kural eklenince onbellek silinmeli ve bir sonraki yukleme onu almalidir.
    assert!(append_custom_rule(dir.path(), "  ||izleyici.test^  ").unwrap());
    assert!(!dat.exists(), "ekleme engine.dat'i silmeli");
    assert_eq!(
        read_custom_rules(dir.path()).unwrap(),
        "||izleyici.test^\n",
        "kural kirpilarak ve satir sonuyla yazilmali"
    );

    // Ayni kural tekrar eklenmez.
    assert!(!append_custom_rule(dir.path(), "||izleyici.test^").unwrap());

    let engine = load_cached_from(dir.path())
        .unwrap()
        .expect("guncel listelerle yeniden derlenmeli");
    assert_eq!(engine.rule_count(), 2);
    assert!(engine.should_block("https://izleyici.test/x", None, ResourceKind::Script));
    assert!(engine.should_block("https://reklam.test/a.js", None, ResourceKind::Script));
    assert!(dat.exists(), "yeniden derleme onbellegi tazelemeli");
}
