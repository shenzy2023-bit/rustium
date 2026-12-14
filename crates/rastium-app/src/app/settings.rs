//! Kullanıcı ayarları ve CEF komut satırı anahtarları.
//!
//! Ayarlar CEF başlatılmadan önce yüklenir: `on_before_command_line_processing`
//! renderer/önbellek/V8 anahtarlarını buradan okur. Tüm boyutlar MB'tır,
//! Chromium ise bayt bekler; dönüşüm bu dosyada yapılır.

use cef::*;

// ---------------------------------------------------------------- ayarlar

/// Kullanıcı ayarları (`rastium/settings.json`).
///
/// Başlatılmazsa (`init_settings` çağrılmadıysa) okuma varsayılanlara düşer;
/// böylece birim testleri ayar dosyası olmadan da çalışır. `RwLock`, ayarları
/// çalışma anında değiştiren arayüz ile CEF anahtarlarını okuyan kodu aynı
/// anda bekletmeden buluşturur.
static SETTINGS: std::sync::OnceLock<std::sync::RwLock<rastium_core::Settings>> =
    std::sync::OnceLock::new();

/// Ayarlar: yüklenmiş değerler veya varsayılanlar.
pub(super) fn settings() -> rastium_core::Settings {
    SETTINGS
        .get()
        .and_then(|lock| lock.read().ok().map(|s| s.clone()))
        .unwrap_or_default()
}

/// Ayarları diske yazar ve bellekteki kopyayı tazeler.
///
/// Önce dosya yazılır: yazma başarısız olursa bellekteki değer eskisi gibi
/// kalır, böylece arayüz kaydedilmemiş bir değeri gösterip kullanıcıyı
/// yanıltmaz.
pub(super) fn update_settings(new: rastium_core::Settings) -> std::io::Result<()> {
    new.save(&settings_path())?;
    let lock = SETTINGS.get_or_init(|| std::sync::RwLock::new(rastium_core::Settings::default()));
    match lock.write() {
        Ok(mut current) => {
            *current = new;
            Ok(())
        }
        Err(_) => Err(std::io::Error::other("ayar kilidi zehirlendi")),
    }
}

/// Ayar dosyasının yolu: `$XDG_CONFIG_HOME/rastium/settings.json`.
///
/// `init_settings` ile `update_settings` aynı yolu paylaşır; yol tek yerde
/// hesaplanır ki yazma ve okuma birbirinden kaymasın.
pub(super) fn settings_path() -> std::path::PathBuf {
    let config_home = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|dir| !dir.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        });
    config_home.join("rastium").join("settings.json")
}

/// Ayarları diskten yükler, ortam değişkenlerini uygular ve yayımlar.
///
/// Yol: `$XDG_CONFIG_HOME/rastium/settings.json` (boşsa `$HOME/.config`).
/// Dosya yoksa veya bozuksa varsayılanlar kullanılır. Geçerli ortam
/// değişkenleri dosyadaki değerleri geçersiz kılar; böylece ölçüm betikleri
/// ayar dosyasına dokunmadan deney yapabilir.
pub(super) fn init_settings() {
    let path = settings_path();

    let mut s = match rastium_core::Settings::load(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("ayarlar okunamadı ({}): {e}", path.display());
            rastium_core::Settings::default()
        }
    };

    if let Some(secs) = env_parsed("RASTIUM_IDLE_SECS") {
        s.suspend_idle_secs = secs;
    }
    if let Some(live) = env_parsed("RASTIUM_MAX_LIVE") {
        s.suspend_max_live = live;
    }
    if let Some(mb) = env_parsed("RASTIUM_MEMORY_BUDGET_MB") {
        s.memory_budget_mb = Some(mb);
    }
    // 0 verilirse CEF varsayılanına dokunulmaz: "sınırsız" demenin tek yolu
    // anahtarı hiç eklememektir.
    if let Some(limit) = env_parsed::<usize>("RASTIUM_RENDERER_LIMIT").filter(|limit| *limit > 0) {
        s.renderer_process_limit = Some(limit);
    }
    // V8 eski nesil sınırı: 0 "sınırsız" demektir, anahtar hiç eklenmez.
    if let Some(mb) = env_parsed::<u64>("RASTIUM_V8_MAX_MB").filter(|mb| *mb > 0) {
        s.v8_max_old_space_mb = Some(mb);
    }
    // Süreç profili anahtarları yalnızca "1" ile açılır; başka her değer
    // (boş, "0", "true") yok sayılır ki betikler yanlışlıkla açmasın.
    if env_flag("RASTIUM_IN_PROCESS_GPU") {
        s.in_process_gpu = true;
    }
    if env_flag("RASTIUM_PROCESS_PER_SITE") {
        s.process_per_site = true;
    }
    if env_flag("RASTIUM_BLOCK_FONTS") {
        s.block_remote_fonts = true;
    }
    if env_flag("RASTIUM_BLOCK_MEDIA") {
        s.block_third_party_media = true;
    }

    let _ = SETTINGS.set(std::sync::RwLock::new(s));
}

/// Ortam değişkenini istenen türe çevirir; yoksa veya geçersizse `None`.
fn env_parsed<T: std::str::FromStr>(key: &str) -> Option<T> {
    std::env::var(key).ok()?.trim().parse().ok()
}

/// Ortam değişkeni tam olarak `"1"` ise `true`.
///
/// Açma/kapama anahtarları için ayrı bir okuyucu: `env_parsed` "0" değerini de
/// geçerli sayardı, burada yalnızca "1" açık kabul edilir.
fn env_flag(key: &str) -> bool {
    std::env::var(key).as_deref() == Ok("1")
}

// ------------------------------------------------------- CEF komut satırı

/// Chromium'da kapatılan özellikler.
///
/// Rustium sekmeleri askıya alarak bellek yönetir; Chromium'un kendi geri/ileri
/// önbelleği (`BackForwardCache`), yedek renderer süreci, medya yönlendirme ve
/// ön yükleme/tahmin bileşenleri bu bütçeyi bizden habersiz büyütür. Aynı
/// gerekçeyle arka plan ağ trafiği ve bileşen güncellemeleri de komut satırında
/// kapatılır.
const DISABLED_FEATURES: &[&str] = &[
    "BackForwardCache",
    "SpareRendererForSitePerProcess",
    "MediaRouter",
    "OptimizationHints",
    "InterestFeedContentSuggestions",
    "Translate",
    "Prerender2",
    "SpeculativeServiceWorkerPrerender",
    "OptimizationGuideModelDownloading",
    "AutofillServerCommunication",
    "PaintHolding",
    "PreloadMediaEngagementData",
];

/// Değer almayan kapatma anahtarları (kullanıcı zaten verdiyse dokunulmaz).
const DISABLED_SWITCHES: &[&str] = &[
    "disable-background-networking",
    "disable-component-update",
    "disable-domain-reliability",
    "disable-extensions",
    "disable-component-extensions-with-background-pages",
    "disable-sync",
    "disable-default-apps",
];

/// `--disable-features` değerini `added` ile birleştirir.
///
/// Var olan değer virgülle ayrılmış bir listedir: parçalar kırpılır, boş
/// parçalar atlanır, sıra korunur ve tekrar eden özellik bir kez yazılır.
/// `added` içinden yalnızca eksik olanlar sona eklenir; böylece kullanıcının
/// komut satırından kapatmadığı bir özellik sessizce silinmez.
fn merge_disable_features(existing: &str, added: &[&str]) -> String {
    let mut merged: Vec<String> = Vec::new();
    for feature in existing
        .split(',')
        .map(str::trim)
        .filter(|feature| !feature.is_empty())
    {
        if !merged.iter().any(|known| known == feature) {
            merged.push(feature.to_owned());
        }
    }
    for feature in added {
        let feature = feature.trim();
        if !feature.is_empty() && !merged.iter().any(|known| known == feature) {
            merged.push(feature.to_owned());
        }
    }
    merged.join(",")
}

/// Anahtar yoksa değeriyle birlikte ekler.
fn append_switch_value_if_absent(command_line: &CommandLine, name: &str, value: &str) {
    let name = CefString::from(name);
    if command_line.has_switch(Some(&name)) != 1 {
        command_line.append_switch_with_value(Some(&name), Some(&CefString::from(value)));
    }
}

/// Anahtarın mevcut değerini okur; anahtar yoksa boş dize döner.
fn existing_switch_value(command_line: &CommandLine, name: &str) -> String {
    let key = CefString::from(name);
    if command_line.has_switch(Some(&key)) == 1 {
        CefString::from(&command_line.switch_value(Some(&key))).to_string()
    } else {
        String::new()
    }
}

/// `--js-flags` değerini mevcut bayrakları koruyarak üretir.
///
/// Mevcut değer ASCII boşluklardan bölünür ve sıra korunur; aynı bayrak iki kez
/// yazılmaz. `--optimize-for-size` V8'i boyut için optimize eder,
/// `--max-old-space-size` eski nesil yığınını MB cinsinden sınırlar. Bu iki
/// bayrak renderer başına bellek tüketimini doğrudan düşürür; sınır 0 ise
/// "sınırsız" demektir ve bayrak hiç eklenmez.
pub(super) fn build_js_flags(
    existing: &str,
    optimize_for_size: bool,
    max_old_space_mb: Option<u64>,
) -> String {
    let mut flags: Vec<String> = existing
        .split_ascii_whitespace()
        .map(str::to_owned)
        .collect();
    if optimize_for_size && !flags.iter().any(|flag| flag == "--optimize-for-size") {
        flags.push("--optimize-for-size".to_owned());
    }
    if let Some(mb) = max_old_space_mb.filter(|mb| *mb > 0)
        && !flags
            .iter()
            .any(|flag| flag.starts_with("--max-old-space-size"))
    {
        flags.push(format!("--max-old-space-size={mb}"));
    }
    flags.join(" ")
}

/// WebRTC IP işleme politikası: açıksa yalnızca proxy üzerinden UDP'ye izin verilir.
///
/// Chromium'un `force-webrtc-ip-handling-policy` anahtarı
/// `disable_non_proxied_udp` değeriyle yerel ağ arayüzlerinden doğrudan UDP
/// gönderimini kapatır; böylece WebRTC üzerinden gerçek yerel IP sızmaz.
/// Koruma kapalıysa (`false`) anahtar hiç eklenmez ve Chromium varsayılanı
/// geçerli olur.
pub(super) fn webrtc_ip_policy(enabled: bool) -> Option<&'static str> {
    enabled.then_some("disable_non_proxied_udp")
}

/// Otomatik oynatma politikası: açıksa kullanıcı etkileşimi zorunlu kılınır.
///
/// Chromium'un `autoplay-policy` anahtarı
/// `document-user-activation-required` değeriyle sesli/görüntülü medyanın
/// kendiliğinden başlamasını engeller; kullanıcı sayfayla etkileşmeden hiçbir
/// oynatma başlamaz. Koruma kapalıysa (`false`) anahtar hiç eklenmez ve
/// Chromium varsayılanı geçerli olur.
pub(super) fn autoplay_policy(block_autoplay: bool) -> Option<&'static str> {
    block_autoplay.then_some("document-user-activation-required")
}

/// Süreç profili anahtarlarını üretir: GPU birleştirme ve site başına işleyici.
///
/// `in-process-gpu` GPU sürecini tarayıcı sürecine katar, `process-per-site`
/// aynı siteye ait sekmelerin tek işleyiciyi paylaşmasını sağlar. İkisi de
/// süreç sayısını azaltarak RAM tüketimini düşürür; sıra sabittir ve yalnızca
/// açık olanlar listelenir. Saf fonksiyon: komut satırına dokunmaz.
pub(super) fn append_profile_switches(
    in_process_gpu: bool,
    process_per_site: bool,
) -> Vec<&'static str> {
    let mut switches = Vec::new();
    if in_process_gpu {
        switches.push("in-process-gpu");
    }
    if process_per_site {
        switches.push("process-per-site");
    }
    switches
}

/// CEF komut satırına bellek ve gizlilik anahtarlarını ekler.
///
/// `--disable-features` mevcut değerle birleştirilir; diğer anahtarlar yalnızca
/// kullanıcı aynı anahtarı kendisi vermediyse yazılır (elle verilen değer her
/// zaman kazanır). Ayarlardaki boyutlar MB'tır, Chromium ise bayt bekler.
pub(super) fn apply_memory_switches(command_line: &CommandLine) {
    let features = CefString::from("disable-features");
    let existing = existing_switch_value(command_line, "disable-features");
    let merged = merge_disable_features(&existing, DISABLED_FEATURES);
    command_line.append_switch_with_value(Some(&features), Some(&CefString::from(merged.as_str())));

    for name in DISABLED_SWITCHES {
        let name = CefString::from(*name);
        if command_line.has_switch(Some(&name)) != 1 {
            command_line.append_switch(Some(&name));
        }
    }

    let s = settings();
    if let Some(limit) = s.renderer_process_limit
        && limit > 0
    {
        append_switch_value_if_absent(command_line, "renderer-process-limit", &limit.to_string());
    }
    if let Some(mb) = s.disk_cache_size_mb {
        append_switch_value_if_absent(
            command_line,
            "disk-cache-size",
            &(mb * 1024 * 1024).to_string(),
        );
    }
    if let Some(mb) = s.media_cache_size_mb {
        append_switch_value_if_absent(
            command_line,
            "media-cache-size",
            &(mb * 1024 * 1024).to_string(),
        );
    }

    // Süreç profili: süreç sayısını azaltan anahtarlar; kullanıcı aynı
    // anahtarı elle verdiyse dokunulmaz.
    for name in append_profile_switches(s.in_process_gpu, s.process_per_site) {
        let name = CefString::from(name);
        if command_line.has_switch(Some(&name)) != 1 {
            command_line.append_switch(Some(&name));
        }
    }

    // WebRTC yerel IP koruması: kullanıcı anahtarı elle verdiyse dokunulmaz.
    if let Some(policy) = webrtc_ip_policy(s.webrtc_ip_protection) {
        append_switch_value_if_absent(command_line, "force-webrtc-ip-handling-policy", policy);
    }

    // Otomatik oynatma: kullanıcı anahtarı elle verdiyse dokunulmaz.
    if let Some(policy) = autoplay_policy(s.block_autoplay) {
        append_switch_value_if_absent(command_line, "autoplay-policy", policy);
    }

    // Proxy: komut satırı anahtarı ilk gezinmeden önce etkili olur; çalışma
    // anındaki değişiklikler `apply_network_preferences` ile yazılır. Kullanıcı
    // anahtarı elle verdiyse dokunulmaz.
    match rastium_core::resolve_proxy_config(&s.proxy_mode, &s.proxy_server, &s.proxy_bypass) {
        rastium_core::ProxyConfig::FixedServers { server, bypass } => {
            if !server.is_empty() {
                append_switch_value_if_absent(command_line, "proxy-server", &server);
            }
            if !bypass.is_empty() {
                append_switch_value_if_absent(command_line, "proxy-bypass-list", &bypass);
            }
        }
        rastium_core::ProxyConfig::Direct => {
            let name = CefString::from("no-proxy-server");
            if command_line.has_switch(Some(&name)) != 1 {
                command_line.append_switch(Some(&name));
            }
        }
        // Sistem proxy'si Chromium varsayılanıdır: anahtar eklenmez.
        rastium_core::ProxyConfig::System => {}
    }

    // V8 bayrakları: mevcut `--js-flags` değeri korunarak birleştirilir.
    // Renderer başına V8 yığını küçülünce RAM kazancı doğrudan artar.
    let js_flags = existing_switch_value(command_line, "js-flags");
    let merged_flags = build_js_flags(&js_flags, s.v8_optimize_for_size, s.v8_max_old_space_mb);
    if !merged_flags.is_empty() {
        command_line.append_switch_with_value(
            Some(&CefString::from("js-flags")),
            Some(&CefString::from(merged_flags.as_str())),
        );
    }
}

// --------------------------------------------------------- ağ tercihleri

/// `ctx` üzerinde dize değerli bir CEF tercihi yazar.
///
/// Tercih adları Chromium'un kendi adlarıdır (`dns_over_https.mode` gibi);
/// başarısızlık tarayıcıyı durdurmaz, yalnızca günlüğe düşer.
fn set_string_preference(ctx: &RequestContext, name: &str, value: &str) {
    let Some(mut val) = value_create() else {
        return;
    };
    val.set_string(Some(&CefString::from(value)));
    let key = CefString::from(name);
    if ctx.set_preference(Some(&key), Some(&mut val), None) != 1 {
        eprintln!("[ağ] tercih yazılamadı: {name}");
    }
}

/// Çalışma anında DNS-over-HTTPS ve proxy tercihlerini CEF'e yazar.
///
/// Komut satırı anahtarları yalnızca başlangıçta okunur; kullanıcı ayarlar
/// penceresinden DNS/proxy modunu değiştirdiğinde yeni değer bu yolla
/// uygulanır. Global istek bağlamı henüz kurulmadıysa (CEF başlamadan) hiçbir
/// şey yapılmaz. DNS modu bir DoH şablonu üretmiyorsa Chromium'un otomatik
/// moduna dönülür ve şablon boşaltılır.
pub(super) fn apply_network_preferences(s: &rastium_core::Settings) {
    let Some(ctx) = request_context_get_global_context() else {
        return;
    };

    let (mode, template) = match rastium_core::resolve_doh_template(&s.dns_mode, &s.dns_custom_url)
    {
        Some(template) => ("secure", template),
        None => ("automatic", String::new()),
    };
    set_string_preference(&ctx, "dns_over_https.mode", mode);
    set_string_preference(&ctx, "dns_over_https.templates", &template);

    // Proxy tek bir sözlük tercihidir: mod ve ona bağlı alanlar birlikte yazılır.
    let config =
        rastium_core::resolve_proxy_config(&s.proxy_mode, &s.proxy_server, &s.proxy_bypass);
    let (proxy_mode, server, bypass) = match config {
        rastium_core::ProxyConfig::Direct => ("direct", None, None),
        rastium_core::ProxyConfig::System => ("system", None, None),
        rastium_core::ProxyConfig::FixedServers { server, bypass } => {
            ("fixed_servers", Some(server), Some(bypass))
        }
    };

    let Some(mut dict) = dictionary_value_create() else {
        return;
    };
    dict.set_string(
        Some(&CefString::from("mode")),
        Some(&CefString::from(proxy_mode)),
    );
    if let Some(server) = server.as_deref().filter(|server| !server.is_empty()) {
        dict.set_string(
            Some(&CefString::from("server")),
            Some(&CefString::from(server)),
        );
    }
    if let Some(bypass) = bypass.as_deref().filter(|bypass| !bypass.is_empty()) {
        dict.set_string(
            Some(&CefString::from("bypass_list")),
            Some(&CefString::from(bypass)),
        );
    }

    let Some(mut val) = value_create() else {
        return;
    };
    val.set_dictionary(Some(&mut dict));
    let key = CefString::from("proxy");
    if ctx.set_preference(Some(&key), Some(&mut val), None) != 1 {
        eprintln!("[ağ] proxy tercihi yazılamadı");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bos_deger_eklenen_ozelliklerle_doldurulur() {
        assert_eq!(
            merge_disable_features("", &["BackForwardCache", "Translate"]),
            "BackForwardCache,Translate"
        );
        assert_eq!(merge_disable_features("", &[]), "");
    }

    #[test]
    fn mevcut_ozellikler_sirasini_korur() {
        assert_eq!(
            merge_disable_features("Translate, MediaRouter", &["BackForwardCache"]),
            "Translate,MediaRouter,BackForwardCache"
        );
        assert_eq!(
            merge_disable_features("  A ,, B  ", &["C"]),
            "A,B,C",
            "boş parçalar atlanmalı, kırpma uygulanmalı"
        );
    }

    #[test]
    fn zaten_var_olan_ozellik_tekrar_eklenmez() {
        assert_eq!(
            merge_disable_features(
                "Translate,MediaRouter",
                &["MediaRouter", "Translate", "BackForwardCache"]
            ),
            "Translate,MediaRouter,BackForwardCache"
        );
    }
}

#[cfg(test)]
mod webrtc_ip_policy_tests {
    use super::*;

    #[test]
    fn koruma_acikken_politika_uretilir() {
        assert_eq!(
            webrtc_ip_policy(true),
            Some("disable_non_proxied_udp"),
            "koruma açıkken non-proxied UDP kapatılmalı"
        );
    }

    #[test]
    fn koruma_kapaliyken_anahtar_eklenmez() {
        assert!(webrtc_ip_policy(false).is_none());
    }
}

#[cfg(test)]
mod append_profile_switches_tests {
    use super::*;

    #[test]
    fn ikisi_de_kapaliyken_anahtar_eklenmez() {
        assert!(append_profile_switches(false, false).is_empty());
    }

    #[test]
    fn yalnizca_gpu_birlestirme_acikken_tek_anahtar_uretilir() {
        assert_eq!(append_profile_switches(true, false), vec!["in-process-gpu"]);
    }

    #[test]
    fn yalnizca_site_basina_isleyici_acikken_tek_anahtar_uretilir() {
        assert_eq!(
            append_profile_switches(false, true),
            vec!["process-per-site"]
        );
    }

    #[test]
    fn ikisi_de_acikken_sira_korunur() {
        assert_eq!(
            append_profile_switches(true, true),
            vec!["in-process-gpu", "process-per-site"]
        );
    }
}

#[cfg(test)]
mod build_js_flags_tests {
    use super::*;

    #[test]
    fn bos_degerden_bayraklar_uretilir() {
        assert_eq!(
            build_js_flags("", true, Some(256)),
            "--optimize-for-size --max-old-space-size=256"
        );
        assert_eq!(build_js_flags("", false, None), "");
        // 0 MB "sınırsız" demektir: bayrak eklenmez.
        assert_eq!(build_js_flags("", false, Some(0)), "");
        assert_eq!(build_js_flags("   ", true, None), "--optimize-for-size");
    }

    #[test]
    fn mevcut_bayraklar_korunur_ve_kirpilir() {
        assert_eq!(
            build_js_flags("  --expose-gc   --trace-gc ", true, Some(512)),
            "--expose-gc --trace-gc --optimize-for-size --max-old-space-size=512"
        );
    }

    #[test]
    fn zaten_var_olan_bayrak_tekrar_eklenmez() {
        assert_eq!(
            build_js_flags(
                "--optimize-for-size --max-old-space-size=128",
                true,
                Some(256)
            ),
            "--optimize-for-size --max-old-space-size=128"
        );
    }
}

#[cfg(test)]
mod autoplay_policy_tests {
    use super::*;

    #[test]
    fn engelleme_acikken_politika_uretilir() {
        assert_eq!(
            autoplay_policy(true),
            Some("document-user-activation-required"),
            "engelleme açıkken kullanıcı etkileşimi zorunlu olmalı"
        );
    }

    #[test]
    fn engelleme_kapaliyken_anahtar_eklenmez() {
        assert!(autoplay_policy(false).is_none());
    }
}
