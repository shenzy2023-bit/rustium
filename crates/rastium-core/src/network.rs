//! Ağ (DNS ve proxy) modu yardımcıları.
//!
//! Kullanıcı ayarlarında DNS ve proxy modu kısa anahtarlarla (ör. `"cloudflare"`,
//! `"tor"`) saklanır. Uygulama katmanı CEF/Chromium anahtarlarını üretirken bu
//! modüldeki saf fonksiyonları kullanır; böylece eşleme ve doğrulama mantığı
//! pencereden bağımsız olarak test edilebilir.

/// Chromium'a iletilecek proxy yapılandırması.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyConfig {
    /// Proxy kullanılmaz; bağlantılar doğrudan kurulur.
    Direct,
    /// İşletim sisteminin proxy ayarları kullanılır.
    System,
    /// Sabit proxy sunucuları ve atlama (bypass) listesi kullanılır.
    FixedServers { server: String, bypass: String },
}

/// Seçilen DNS modunun DNS-over-HTTPS (DoH) şablon adresini döndürür.
///
/// `"system"` ve tanınmayan modlar için `None` döner; bu durumda tarayıcı
/// sistem DNS'ini kullanır. `"custom"` modunda adres yalnızca kırpıldıktan
/// sonra `https://` ile başlıyor ve şema dışında bir gövde içeriyorsa kabul
/// edilir.
pub fn resolve_doh_template(mode: &str, custom_url: &str) -> Option<String> {
    match mode {
        "cloudflare" => Some("https://cloudflare-dns.com/dns-query".to_owned()),
        "quad9" => Some("https://dns.quad9.net/dns-query".to_owned()),
        "adguard" => Some("https://dns.adguard-dns.com/dns-query".to_owned()),
        "custom" => {
            let trimmed = custom_url.trim();
            if trimmed.starts_with("https://") && trimmed.len() > "https://".len() {
                Some(trimmed.to_owned())
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Seçilen proxy modunu Chromium'un beklediği yapılandırmaya çevirir.
///
/// `"custom"` modu sunucu adresi boşsa sessizce sistem proxy'sine düşer;
/// böylece yarım doldurulmuş bir ayar bağlantıyı kesmez.
pub fn resolve_proxy_config(mode: &str, server: &str, bypass: &str) -> ProxyConfig {
    match mode {
        "direct" => ProxyConfig::Direct,
        "tor" => ProxyConfig::FixedServers {
            server: "socks5://127.0.0.1:9050".to_owned(),
            bypass: bypass.trim().to_owned(),
        },
        "custom" if !server.trim().is_empty() => ProxyConfig::FixedServers {
            server: server.trim().to_owned(),
            bypass: bypass.trim().to_owned(),
        },
        _ => ProxyConfig::System,
    }
}

/// DNS modunun arayüzde gösterilecek Türkçe etiketi.
///
/// `"custom"` modu geçerli bir DoH adresi içermiyorsa etiket "Sistem DNS"
/// olur; çünkü tarayıcı da o durumda sistem DNS'ini kullanır.
pub fn dns_label_tr(mode: &str, custom_url: &str) -> String {
    match mode {
        "cloudflare" => "Cloudflare DoH".to_owned(),
        "quad9" => "Quad9 DoH".to_owned(),
        "adguard" => "AdGuard DoH".to_owned(),
        "custom" if resolve_doh_template("custom", custom_url).is_some() => "Özel DoH".to_owned(),
        _ => "Sistem DNS".to_owned(),
    }
}

/// Proxy modunun arayüzde gösterilecek Türkçe etiketi.
///
/// `"custom"` modu sunucu adresi boşsa "Sistem Proxy" olarak gösterilir;
/// bu, geçersiz ayarın gerçek davranışıyla (sistem proxy'si) uyumludur.
pub fn proxy_label_tr(mode: &str, server: &str) -> String {
    match mode {
        "direct" => "Doğrudan".to_owned(),
        "tor" => "Tor (SOCKS5)".to_owned(),
        "custom" if !server.trim().is_empty() => "Özel Proxy/VPN".to_owned(),
        _ => "Sistem Proxy".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hazır DoH sağlayıcıları sabit şablon adreslerini döndürmeli.
    #[test]
    fn hazir_doh_saglayicilari_sablon_dondurur() {
        assert_eq!(
            resolve_doh_template("cloudflare", "").as_deref(),
            Some("https://cloudflare-dns.com/dns-query")
        );
        assert_eq!(
            resolve_doh_template("quad9", "").as_deref(),
            Some("https://dns.quad9.net/dns-query")
        );
        assert_eq!(
            resolve_doh_template("adguard", "").as_deref(),
            Some("https://dns.adguard-dns.com/dns-query")
        );
    }

    /// Sistem modu ve tanınmayan modlar `None` döndürmeli.
    #[test]
    fn sistem_ve_bilinmeyen_dns_modu_none_dondurur() {
        assert_eq!(resolve_doh_template("system", ""), None);
        assert_eq!(
            resolve_doh_template("system", "https://ornek.test/dns"),
            None
        );
        assert_eq!(resolve_doh_template("", ""), None);
        assert_eq!(resolve_doh_template("bilinmeyen", ""), None);
    }

    /// Boşluklar kırpıldıktan sonra geçerli HTTPS adresi kabul edilmeli.
    #[test]
    fn ozel_doh_adresi_kirpilip_kabul_edilir() {
        assert_eq!(
            resolve_doh_template("custom", "  https://doh.ornek.test/dns-query  ").as_deref(),
            Some("https://doh.ornek.test/dns-query")
        );
        assert_eq!(
            resolve_doh_template("custom", "https://doh.ornek.test/dns-query").as_deref(),
            Some("https://doh.ornek.test/dns-query")
        );
        // Üst düzey alan adı olmasa da şema ve gövde yeterlidir.
        assert_eq!(
            resolve_doh_template("custom", "https://yerel").as_deref(),
            Some("https://yerel")
        );
    }

    /// HTTPS dışı, boş ve şeması eksik özel adresler reddedilmeli.
    #[test]
    fn gecersiz_ozel_doh_adresi_none_dondurur() {
        assert_eq!(resolve_doh_template("custom", ""), None);
        assert_eq!(resolve_doh_template("custom", "   "), None);
        assert_eq!(resolve_doh_template("custom", "https://"), None);
        assert_eq!(resolve_doh_template("custom", "https://   "), None);
        assert_eq!(
            resolve_doh_template("custom", "http://doh.ornek.test/dns-query"),
            None
        );
        assert_eq!(
            resolve_doh_template("custom", "doh.ornek.test/dns-query"),
            None
        );
        assert_eq!(resolve_doh_template("custom", "https:/eksik"), None);
    }

    /// Doğrudan mod proxy kullanmamalı.
    #[test]
    fn dogrudan_mod_proxy_kullanmaz() {
        assert_eq!(
            resolve_proxy_config("direct", "socks5://127.0.0.1:1080", "localhost"),
            ProxyConfig::Direct
        );
        // Sunucu alanı dolu olsa bile doğrudan mod kazanır.
        assert_eq!(
            resolve_proxy_config("direct", "boş değil", ""),
            ProxyConfig::Direct
        );
    }

    /// Tor modu sabit yerel SOCKS5 köprüsünü ve kırpılmış atlama listesini döndürmeli.
    #[test]
    fn tor_modu_yerel_socks5_kullanir() {
        let config = resolve_proxy_config("tor", "yok sayılır", "  localhost, 127.0.0.1  ");
        assert_eq!(
            config,
            ProxyConfig::FixedServers {
                server: "socks5://127.0.0.1:9050".to_owned(),
                bypass: "localhost, 127.0.0.1".to_owned(),
            }
        );
        // Sunucu ve atlama alanları boş olsa da Tor köprüsü çalışır.
        assert_eq!(
            resolve_proxy_config("tor", "", ""),
            ProxyConfig::FixedServers {
                server: "socks5://127.0.0.1:9050".to_owned(),
                bypass: String::new(),
            }
        );
    }

    /// Özel mod dolu sunucu adresini kırpıp atlama listesiyle birlikte döndürmeli.
    #[test]
    fn ozel_proxy_sunucusu_kirpilip_kullanilir() {
        assert_eq!(
            resolve_proxy_config("custom", "  http://10.0.0.2:8080  ", " localhost,::1 "),
            ProxyConfig::FixedServers {
                server: "http://10.0.0.2:8080".to_owned(),
                bypass: "localhost,::1".to_owned(),
            }
        );
    }

    /// Özel modda sunucu boşsa sistem proxy'sine düşülmeli.
    #[test]
    fn bos_ozel_proxy_sistem_moduna_duser() {
        assert_eq!(
            resolve_proxy_config("custom", "", "localhost"),
            ProxyConfig::System
        );
        assert_eq!(
            resolve_proxy_config("custom", "   ", "localhost"),
            ProxyConfig::System
        );
    }

    /// Sistem modu ve tanınmayan modlar sistem proxy'sini seçmeli.
    #[test]
    fn sistem_ve_bilinmeyen_proxy_modu_sistemi_secer() {
        assert_eq!(
            resolve_proxy_config("system", "socks5://127.0.0.1:1080", ""),
            ProxyConfig::System
        );
        assert_eq!(resolve_proxy_config("", "", ""), ProxyConfig::System);
        assert_eq!(
            resolve_proxy_config("bilinmeyen", "http://10.0.0.2:8080", ""),
            ProxyConfig::System
        );
    }

    /// DNS etiketleri moda göre Türkçe metin döndürmeli.
    #[test]
    fn dns_etiketleri_turkce_metin_dondurur() {
        assert_eq!(dns_label_tr("cloudflare", ""), "Cloudflare DoH");
        assert_eq!(dns_label_tr("quad9", ""), "Quad9 DoH");
        assert_eq!(dns_label_tr("adguard", ""), "AdGuard DoH");
        assert_eq!(
            dns_label_tr("custom", "https://doh.ornek.test/dns-query"),
            "Özel DoH"
        );
    }

    /// Geçersiz özel adres ve sistem modu "Sistem DNS" etiketini vermeli.
    #[test]
    fn gecersiz_ozel_dns_etiketi_sistem_dns_olur() {
        assert_eq!(dns_label_tr("custom", ""), "Sistem DNS");
        assert_eq!(
            dns_label_tr("custom", "http://doh.ornek.test/dns-query"),
            "Sistem DNS"
        );
        assert_eq!(
            dns_label_tr("system", "https://doh.ornek.test/dns-query"),
            "Sistem DNS"
        );
        assert_eq!(dns_label_tr("bilinmeyen", ""), "Sistem DNS");
    }

    /// Proxy etiketleri moda göre Türkçe metin döndürmeli.
    #[test]
    fn proxy_etiketleri_turkce_metin_dondurur() {
        assert_eq!(proxy_label_tr("direct", ""), "Doğrudan");
        assert_eq!(proxy_label_tr("tor", ""), "Tor (SOCKS5)");
        assert_eq!(
            proxy_label_tr("custom", "socks5://127.0.0.1:1080"),
            "Özel Proxy/VPN"
        );
        assert_eq!(proxy_label_tr("system", ""), "Sistem Proxy");
        assert_eq!(proxy_label_tr("bilinmeyen", ""), "Sistem Proxy");
    }

    /// Özel proxy modunda sunucu boşsa etiket "Sistem Proxy" olmalı.
    #[test]
    fn bos_ozel_proxy_etiketi_sistem_proxy_olur() {
        assert_eq!(proxy_label_tr("custom", ""), "Sistem Proxy");
        assert_eq!(proxy_label_tr("custom", "   "), "Sistem Proxy");
    }

    /// Etiketler ile çözümlenen yapılandırma birbiriyle tutarlı olmalı:
    /// "Sistem Proxy" etiketi yalnızca sistem yapılandırmasıyla eşleşir.
    #[test]
    fn proxy_etiketi_ile_yapilandirma_tutarlidir() {
        for mode in ["direct", "tor", "custom", "system", "bilinmeyen", ""] {
            let config = resolve_proxy_config(mode, "", "");
            let label = proxy_label_tr(mode, "");
            let sistem_mi = config == ProxyConfig::System;
            assert_eq!(sistem_mi, label == "Sistem Proxy", "mod: {mode}");
        }
    }
}
