//! Kullanıcı ayarları (JSON).

use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::tab::SuspendPolicy;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub homepage: String,
    pub search_engine: String,
    pub adblock: bool,
    pub suspend_idle_secs: u64,
    pub suspend_max_live: usize,
    pub memory_budget_mb: Option<u64>,
    /// Hiçbir zaman askıya alınmayacak alan adları; alt alan adları da korunur.
    pub never_suspend_domains: Vec<String>,
    /// Chromium renderer süreç üst sınırı; `None` CEF varsayılanını bırakır.
    pub renderer_process_limit: Option<usize>,
    /// HTTP disk önbelleği üst sınırı (MB); `None` CEF varsayılanını bırakır.
    pub disk_cache_size_mb: Option<u64>,
    /// Medya önbelleği üst sınırı (MB); `None` CEF varsayılanını bırakır.
    pub media_cache_size_mb: Option<u64>,
    /// V8'i boyut için optimize et (Chromium `--optimize-for-size`).
    pub v8_optimize_for_size: bool,
    /// V8 eski nesil (old space) üst sınırı (MB); `None` V8 varsayılanını bırakır.
    pub v8_max_old_space_mb: Option<u64>,
    /// Arka plan sekmelerinde agresif bellek kırpması.
    pub aggressive_background_trim: bool,
    /// Kozmetik filtreleme (reklam kalıntısı öğelerin gizlenmesi) etkin mi?
    pub cosmetic_filtering: bool,
    /// Uygun HTTP adreslerini otomatik olarak HTTPS'e yükselt (HTTPS-first).
    pub https_first: bool,
    /// Adreslerdeki izleme parametrelerini (utm_*, fbclid, gclid, ...) kaldır.
    pub strip_tracking_params: bool,
    /// Üçüncü taraf çerezleri engelle (site başına istisna ayarına uyar).
    pub block_third_party_cookies: bool,
    /// WebRTC üzerinden yerel IP sızmasını önle.
    pub webrtc_ip_protection: bool,
    /// GPU sürecini ana tarayıcı süreciyle birleştirir (`--in-process-gpu`,
    /// yaklaşık 30-35 MB bellek kazancı sağlar; GPU sürücü çökmesinde izolasyon azalır).
    pub in_process_gpu: bool,
    /// Aynı siteye ait sekmeleri tek renderer sürecinde toplar (`--process-per-site`).
    pub process_per_site: bool,
    /// Kullanıcı etkileşimi olmadan otomatik ses/video oynatmayı kapatır
    /// (`--autoplay-policy=document-user-activation-required`).
    pub block_autoplay: bool,
    /// Uzak `@font-face` yazı tipi isteklerini engeller.
    pub block_remote_fonts: bool,
    /// Üçüncü taraf alan adlarından gelen medya akışlarını engeller.
    pub block_third_party_media: bool,
    /// DNS modu: `system`, `cloudflare`, `quad9`, `adguard` veya `custom`.
    pub dns_mode: String,
    /// `dns_mode == "custom"` iken kullanılacak DoH şablon adresi.
    pub dns_custom_url: String,
    /// Proxy modu: `system`, `direct`, `tor` veya `custom`.
    pub proxy_mode: String,
    /// `proxy_mode == "custom"` iken kullanılacak proxy sunucusu.
    pub proxy_server: String,
    /// Proxy atlama (bypass) listesi; virgülle ayrılmış host'lar.
    pub proxy_bypass: String,
    /// Parmak izi (fingerprint) rastgeleleştirmesi etkin mi?
    pub anti_fingerprint: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            homepage: "https://example.org".to_owned(),
            search_engine: "https://duckduckgo.com/?q={query}".to_owned(),
            adblock: true,
            suspend_idle_secs: 600,
            suspend_max_live: 6,
            memory_budget_mb: None,
            never_suspend_domains: Vec::new(),
            renderer_process_limit: Some(4),
            disk_cache_size_mb: Some(128),
            media_cache_size_mb: Some(64),
            v8_optimize_for_size: true,
            v8_max_old_space_mb: None,
            aggressive_background_trim: true,
            cosmetic_filtering: true,
            https_first: true,
            strip_tracking_params: true,
            block_third_party_cookies: true,
            webrtc_ip_protection: true,
            in_process_gpu: false,
            process_per_site: false,
            block_autoplay: true,
            block_remote_fonts: false,
            block_third_party_media: false,
            dns_mode: "system".to_owned(),
            dns_custom_url: String::new(),
            proxy_mode: "system".to_owned(),
            proxy_server: String::new(),
            proxy_bypass: "localhost,127.0.0.1,::1".to_owned(),
            anti_fingerprint: true,
        }
    }
}

/// URL içinden küçük harfli ana makine adını (host) çıkarır.
///
/// Şema (`scheme://`), kullanıcı bilgisi (`user@`), port (`:8080`) ve yol
/// (`/path?query#fragment`) atılır; sondaki nokta temizlenir.
fn url_host(url: &str) -> String {
    let rest = match url.find("://") {
        Some(i) => &url[i + 3..],
        None => url,
    };
    // Yetki (authority) kısmı ilk '/', '?' veya '#' karakterinde biter.
    let authority = rest.find(['/', '?', '#']).map_or(rest, |i| &rest[..i]);
    // Kullanıcı bilgisi varsa son '@' işaretinden sonrası host'tur.
    let host_port = match authority.rfind('@') {
        Some(i) => &authority[i + 1..],
        None => authority,
    };
    // Port ayrımı; köşeli parantezli IPv6 adresleri kapsam dışıdır.
    let host = host_port.split(':').next().unwrap_or(host_port);
    host.trim_end_matches('.').to_ascii_lowercase()
}

impl Settings {
    pub fn suspend_policy(&self) -> SuspendPolicy {
        SuspendPolicy {
            idle: Duration::from_secs(self.suspend_idle_secs),
            max_live: self.suspend_max_live,
            memory_budget: self.memory_budget_mb.map(|mb| mb * 1024 * 1024),
        }
    }

    /// `never_suspend_domains` listesindeki bir alan adına ait URL korunur.
    ///
    /// Eşleşme tam host ya da alt alan adı üzerinden yapılır; böylece
    /// `youtube.com` girdisi `music.youtube.com`'u korur ama
    /// `notyoutube.com`'u korumaz.
    pub fn is_domain_protected(&self, url: &str) -> bool {
        let host = url_host(url);
        if host.is_empty() {
            return false;
        }
        self.never_suspend_domains.iter().any(|raw| {
            let entry = raw.trim().trim_matches('.').to_ascii_lowercase();
            if entry.is_empty() {
                return false;
            }
            host == entry || host.ends_with(&format!(".{entry}"))
        })
    }

    /// Dosya yoksa varsayılanları döndürür; bozuksa hata.
    pub fn load(path: &Path) -> io::Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_roundtrip_through_disk() {
        let dir = std::env::temp_dir().join(format!("rastium-config-{}", std::process::id()));
        let path = dir.join("settings.json");
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(Settings::load(&path).unwrap(), Settings::default());

        let s = Settings {
            suspend_max_live: 3,
            memory_budget_mb: Some(768),
            ..Settings::default()
        };
        s.save(&path).unwrap();

        let back = Settings::load(&path).unwrap();
        assert_eq!(back.suspend_max_live, 3);
        assert_eq!(back.suspend_policy().memory_budget, Some(768 * 1024 * 1024));
        let _ = fs::remove_dir_all(&dir);
    }

    /// Eski ayar dosyaları yeni bellek alanlarını içermez; bu alanlar
    /// eksikken ayrıştırma hata vermemeli ve varsayılan değerler gelmeli.
    #[test]
    fn legacy_json_without_tuning_fields_uses_defaults() {
        let dir =
            std::env::temp_dir().join(format!("rastium-config-legacy-{}", std::process::id()));
        let path = dir.join("settings.json");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let legacy = r#"{
          "homepage": "https://example.org",
          "search_engine": "https://duckduckgo.com/?q={query}",
          "adblock": true,
          "suspend_idle_secs": 600,
          "suspend_max_live": 6,
          "memory_budget_mb": null
        }"#;
        fs::write(&path, legacy).unwrap();

        let s = Settings::load(&path).unwrap();
        assert_eq!(s.renderer_process_limit, Some(4));
        assert_eq!(s.disk_cache_size_mb, Some(128));
        assert_eq!(s.media_cache_size_mb, Some(64));
        // Eski alanlar da yerinde kalmalı.
        assert_eq!(s.suspend_max_live, 6);
        assert_eq!(s.memory_budget_mb, None);
        // Yeni alan dosyada yoksa boş liste gelmeli.
        assert!(s.never_suspend_domains.is_empty());
        // V8/bellek kırpma alanları da dosyada yok; varsayılanları gelmeli.
        assert!(s.v8_optimize_for_size);
        assert_eq!(s.v8_max_old_space_mb, None);
        assert!(s.aggressive_background_trim);
        // Kozmetik filtreleme ve HTTPS-first varsayılan olarak açık gelmeli.
        assert!(s.cosmetic_filtering);
        assert!(s.https_first);
        // Gizlilik alanları dosyada yok; üçü de varsayılan olarak açık gelmeli.
        assert!(s.strip_tracking_params);
        assert!(s.block_third_party_cookies);
        assert!(s.webrtc_ip_protection);
        // Düşük RAM alanları dosyada yok; ikisi de varsayılan olarak kapalı gelmeli.
        assert!(!s.in_process_gpu);
        assert!(!s.process_per_site);
        // İçerik freni alanları dosyada yok; otomatik oynatma kapalı,
        // uzak yazı tipi ve üçüncü taraf medya engelleri varsayılan olarak kapalı gelmeli.
        assert!(s.block_autoplay);
        assert!(!s.block_remote_fonts);
        assert!(!s.block_third_party_media);
        // Ağ alanları dosyada yok; sistem modu ve varsayılan atlama listesi gelmeli.
        assert_eq!(s.dns_mode, "system");
        assert_eq!(s.dns_custom_url, "");
        assert_eq!(s.proxy_mode, "system");
        assert_eq!(s.proxy_server, "");
        assert_eq!(s.proxy_bypass, "localhost,127.0.0.1,::1");
        // Parmak izi koruması varsayılan olarak açık gelmeli.
        assert!(s.anti_fingerprint);

        let _ = fs::remove_dir_all(&dir);
    }

    fn with_domains(domains: &[&str]) -> Settings {
        Settings {
            never_suspend_domains: domains.iter().map(|d| (*d).to_owned()).collect(),
            ..Settings::default()
        }
    }

    /// Liste girdisi tam host ile eşleşmeli.
    #[test]
    fn protected_domain_matches_exact_host() {
        let s = with_domains(&["youtube.com"]);
        assert!(s.is_domain_protected("https://youtube.com/watch?v=1"));
        // Şema ve host büyük/küçük harf duyarsızdır.
        assert!(s.is_domain_protected("HTTP://YouTube.COM/"));
        // Sondaki nokta (kök gösterimi) yok sayılır.
        assert!(s.is_domain_protected("https://youtube.com./"));
        assert!(!s.is_domain_protected("https://youtube.org/"));
    }

    /// Girdi `youtube.com` ise alt alan adları da korunur.
    #[test]
    fn protected_domain_covers_subdomains() {
        let s = with_domains(&[".YouTube.com", "  example.org  "]);
        assert!(s.is_domain_protected("https://music.youtube.com/feed"));
        assert!(s.is_domain_protected("https://a.b.youtube.com/"));
        assert!(s.is_domain_protected("https://example.org/yol"));
    }

    /// Nokta olmadan biten benzer ad eşleşmemeli: notyoutube.com ≠ youtube.com.
    #[test]
    fn protected_domain_does_not_match_bare_suffix() {
        let s = with_domains(&["youtube.com"]);
        assert!(!s.is_domain_protected("https://notyoutube.com/"));
        assert!(!s.is_domain_protected("https://evil-youtube.com/"));
    }

    /// Port, kullanıcı bilgisi, yol ve sorgu host'u değiştirmemeli.
    #[test]
    fn protected_domain_strips_port_userinfo_and_path() {
        let s = with_domains(&["docs.example.org"]);
        assert!(s.is_domain_protected("https://kullanici:parola@docs.example.org:8443/a/b?c=d#e"));
        assert!(s.is_domain_protected("docs.example.org:80/yol"));
        assert!(s.is_domain_protected("https://docs.example.org"));
    }

    /// Boş/yalnızca nokta içeren girdiler yok sayılır.
    #[test]
    fn protected_domain_ignores_empty_entries() {
        let s = with_domains(&["", "   ", "."]);
        assert!(!s.is_domain_protected("https://example.org/"));
    }

    /// Özel değerler ve `None` seçimi diske yazılıp aynen geri okunmalı.
    #[test]
    fn tuning_fields_roundtrip_including_none() {
        let dir =
            std::env::temp_dir().join(format!("rastium-config-tuning-{}", std::process::id()));
        let path = dir.join("settings.json");
        let _ = fs::remove_dir_all(&dir);

        let s = Settings {
            renderer_process_limit: Some(2),
            disk_cache_size_mb: None,
            media_cache_size_mb: Some(512),
            v8_optimize_for_size: false,
            v8_max_old_space_mb: Some(256),
            aggressive_background_trim: false,
            cosmetic_filtering: false,
            https_first: false,
            strip_tracking_params: false,
            block_third_party_cookies: false,
            webrtc_ip_protection: false,
            in_process_gpu: true,
            process_per_site: true,
            block_autoplay: false,
            block_remote_fonts: true,
            block_third_party_media: true,
            dns_mode: "cloudflare".to_owned(),
            dns_custom_url: "https://doh.example.org/dns-query".to_owned(),
            proxy_mode: "tor".to_owned(),
            proxy_server: "socks5://127.0.0.1:1080".to_owned(),
            proxy_bypass: "localhost".to_owned(),
            anti_fingerprint: false,
            never_suspend_domains: vec!["youtube.com".to_owned(), "docs.example.org".to_owned()],
            ..Settings::default()
        };
        s.save(&path).unwrap();

        let back = Settings::load(&path).unwrap();
        assert_eq!(back, s);
        assert_eq!(back.renderer_process_limit, Some(2));
        assert_eq!(back.disk_cache_size_mb, None);
        assert_eq!(back.media_cache_size_mb, Some(512));
        assert!(!back.v8_optimize_for_size);
        assert_eq!(back.v8_max_old_space_mb, Some(256));
        assert!(!back.aggressive_background_trim);
        assert!(!back.cosmetic_filtering);
        assert!(!back.https_first);
        // Gizlilik alanları kapalı yazıldı; aynen geri okunmalı.
        assert!(!back.strip_tracking_params);
        assert!(!back.block_third_party_cookies);
        assert!(!back.webrtc_ip_protection);
        // Düşük RAM alanları açık yazıldı; aynen geri okunmalı.
        assert!(back.in_process_gpu);
        assert!(back.process_per_site);
        // İçerik freni alanları karışık yazıldı; aynen geri okunmalı.
        assert!(!back.block_autoplay);
        assert!(back.block_remote_fonts);
        assert!(back.block_third_party_media);
        // Ağ alanları özel değerlerle yazıldı; aynen geri okunmalı.
        assert_eq!(back.dns_mode, "cloudflare");
        assert_eq!(back.dns_custom_url, "https://doh.example.org/dns-query");
        assert_eq!(back.proxy_mode, "tor");
        assert_eq!(back.proxy_server, "socks5://127.0.0.1:1080");
        assert_eq!(back.proxy_bypass, "localhost");
        // Parmak izi koruması kapalı yazıldı; aynen geri okunmalı.
        assert!(!back.anti_fingerprint);
        assert_eq!(back.never_suspend_domains.len(), 2);

        let _ = fs::remove_dir_all(&dir);
    }
}
