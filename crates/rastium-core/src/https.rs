//! HTTPS-first yardımcıları.
//!
//! Adres çubuğuna yazılan `http://` adresleri, güvenli olmayan yerel/özel
//! ağlar dışında otomatik olarak `https://` şemasına yükseltilir. Böylece
//! yazılan adresler varsayılan olarak şifreli taşınır, ama yerel geliştirme
//! sunucuları ve yönlendiriciler bozulmaz.

use std::net::{Ipv4Addr, Ipv6Addr};

/// Ana makine adını karşılaştırma için sadeleştirir.
///
/// Baştaki/sondaki ASCII boşluklar, sondaki kök noktası (`example.com.`) ve
/// IPv6 adreslerini saran köşeli parantezler (`[::1]`) atılır.
fn normalize_host(host: &str) -> &str {
    let trimmed = host.trim_matches(|c: char| c.is_ascii_whitespace());
    let trimmed = trimmed.trim_end_matches('.');
    let unbracketed = match trimmed.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        Some(inner) => inner,
        None => trimmed,
    };
    // Parantez içi boşluk (`[ ]`) da temizlenir.
    unbracketed
        .trim_matches(|c: char| c.is_ascii_whitespace())
        .trim_end_matches('.')
}

/// Ana makine adı boşsa, yerel bir ada işaret ediyorsa ya da özel/döngüsel
/// bir IP adresi ise `true` döndürür.
///
/// Kapsam: boş ad, `localhost` ve `*.localhost`, mDNS `*.local` alan adları,
/// IPv4 döngüsel/özel/bağlantı-yerel/tanımsız adresleri ve IPv6 döngüsel/
/// tanımsız/`fc00::/7` (benzersiz yerel)/`fe80::/10` (bağlantı-yerel)
/// adresleri. Böyle bir hedef HTTPS'e yükseltilmez.
pub fn is_local_or_private_host(host: &str) -> bool {
    let host = normalize_host(host);
    if host.is_empty() {
        return true;
    }

    // Alan adı son ekleri büyük/küçük harf duyarsızdır.
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" || lower.ends_with(".localhost") || lower.ends_with(".local") {
        return true;
    }

    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified();
    }

    if let Ok(ip) = host.parse::<Ipv6Addr>() {
        let first = ip.segments()[0];
        return ip.is_loopback()
            || ip.is_unspecified()
            || (first & 0xfe00) == 0xfc00
            || (first & 0xffc0) == 0xfe80;
    }

    false
}

/// `host:port` ya da `[ipv6]:port` metnini host ve isteğe bağlı port olarak
/// böler. IPv6 host'u köşeli parantezleriyle birlikte döner.
fn split_host_port(host_port: &str) -> (&str, Option<&str>) {
    if let Some(rest) = host_port.strip_prefix('[') {
        // Köşeli parantezli IPv6: host, kapanış parantezine kadar olan kısımdır.
        return match rest.find(']') {
            Some(i) => {
                let host_end = i + 2;
                let after = &host_port[host_end..];
                match after.strip_prefix(':') {
                    Some(port) => (&host_port[..host_end], Some(port)),
                    None => (&host_port[..host_end], None),
                }
            }
            // Bozuk parantez: bölme yapma, doğrulama aşaması reddedecek.
            None => (host_port, None),
        };
    }

    match host_port.rfind(':') {
        Some(i) => (&host_port[..i], Some(&host_port[i + 1..])),
        None => (host_port, None),
    }
}

/// `http://` URL'sini eşdeğer `https://` URL'sine çevirir.
///
/// Şu durumlarda `None` döner: şema `http://` değilse, host boşsa, host
/// yerel/özel bir adrese işaret ediyorsa ya da port `80` dışında bir değerse
/// (ör. `http://example.com:8080/`). `80` portu yükseltme sırasında atılır;
/// kullanıcı bilgisi (`user:pass@`), yol, sorgu ve parça aynen korunur.
pub fn https_upgrade_url(url: &str) -> Option<String> {
    // Dilim sınırı güvenliği: çok baytlı karakter ilk 7 bayta denk gelebilir.
    let prefix = url.get(..7)?;
    if !prefix.eq_ignore_ascii_case("http://") {
        return None;
    }

    let rest = &url[7..];
    let split_at = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(split_at);

    let (userinfo, host_port) = match authority.rsplit_once('@') {
        Some((info, host)) => (Some(info), host),
        None => (None, authority),
    };

    let (host, port) = split_host_port(host_port);
    if host.is_empty() || is_local_or_private_host(host) {
        return None;
    }

    // Yalnızca varsayılan HTTP portu yükseltilir; 80 ise yeni yetkide gösterilmez.
    match port {
        Some("80") | None => {}
        Some(_) => return None,
    }

    let mut new_authority = String::new();
    if let Some(info) = userinfo {
        new_authority.push_str(info);
        new_authority.push('@');
    }
    new_authority.push_str(host);

    Some(format!("https://{new_authority}{tail}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Yerel/özel olmayan sıradan bir HTTP adresi yükseltilir.
    #[test]
    fn standart_yukseltme() {
        assert_eq!(
            https_upgrade_url("http://example.com/yol").as_deref(),
            Some("https://example.com/yol")
        );
        assert_eq!(
            https_upgrade_url("http://example.com").as_deref(),
            Some("https://example.com")
        );
    }

    /// Şema büyük/küçük harf duyarsız eşleşir, host metni korunur.
    #[test]
    fn sema_buyuk_harf_duyarsiz() {
        assert_eq!(
            https_upgrade_url("HTTP://EXAMPLE.COM/A").as_deref(),
            Some("https://EXAMPLE.COM/A")
        );
        assert_eq!(
            https_upgrade_url("HtTp://Example.Com").as_deref(),
            Some("https://Example.Com")
        );
    }

    /// Varsayılan HTTP portu (80) yükseltme sırasında atılır.
    #[test]
    fn port_seksen_atilir() {
        assert_eq!(
            https_upgrade_url("http://example.com:80/a").as_deref(),
            Some("https://example.com/a")
        );
        assert_eq!(
            https_upgrade_url("http://example.com:80").as_deref(),
            Some("https://example.com")
        );
    }

    /// Özel portlu adresler yükseltilmez; HTTPS'e geçmek bağlantıyı bozardı.
    #[test]
    fn ozel_port_atlanir() {
        assert_eq!(https_upgrade_url("http://example.com:8080/"), None);
        assert_eq!(https_upgrade_url("http://example.com:8443/a"), None);
    }

    /// Zaten HTTPS olan adres değiştirilmez.
    #[test]
    fn zaten_https_degismez() {
        assert_eq!(https_upgrade_url("https://example.com/a"), None);
        assert_eq!(https_upgrade_url("HTTPS://example.com/a"), None);
    }

    /// Pencere içi ve yerel şemalar yükseltilmez.
    #[test]
    fn tarayici_ici_semalar_atlanir() {
        assert_eq!(https_upgrade_url("about:blank"), None);
        assert_eq!(https_upgrade_url("file:///tmp/sayfa.html"), None);
        assert_eq!(https_upgrade_url("ftp://example.com/dosya"), None);
        assert_eq!(https_upgrade_url("rastium://gecmis"), None);
    }

    /// localhost ve *.localhost (büyük/küçük harf dahil) yükseltilmez.
    #[test]
    fn localhost_atlanir() {
        for url in [
            "http://localhost/",
            "http://LOCALHOST/",
            "http://LocalHost:8080/",
            "http://app.localhost/",
            "http://app.LOCALHOST/",
        ] {
            assert_eq!(https_upgrade_url(url), None, "yükseltilmemeliydi: {url}");
        }
    }

    /// mDNS *.local alan adları yükseltilmez.
    #[test]
    fn yerel_mdns_alan_adlari_atlanir() {
        for url in [
            "http://yazici.local/",
            "http://YAZICI.LOCAL/",
            "http://nas.local:5000/dosya",
        ] {
            assert_eq!(https_upgrade_url(url), None, "yükseltilmemeliydi: {url}");
        }
    }

    /// Özel ve özel amaçlı IPv4 adresleri yükseltilmez.
    #[test]
    fn ozel_ipv4_adresleri_atlanir() {
        for url in [
            "http://127.0.0.1/",
            "http://127.0.0.53:8080/",
            "http://0.0.0.0/",
            "http://192.168.1.10/yonetim",
            "http://10.0.0.1/",
            "http://169.254.1.1/",
            "http://172.16.0.5/",
        ] {
            assert_eq!(https_upgrade_url(url), None, "yükseltilmemeliydi: {url}");
        }
    }

    /// Genel IPv4 adresleri yükseltilir: 172.32.0.5 artık özel aralıkta değil.
    #[test]
    fn genel_ipv4_adresi_yukseltilir() {
        assert_eq!(
            https_upgrade_url("http://172.32.0.5/").as_deref(),
            Some("https://172.32.0.5/")
        );
        assert_eq!(
            https_upgrade_url("http://8.8.8.8/").as_deref(),
            Some("https://8.8.8.8/")
        );
    }

    /// Döngüsel, tanımsız, benzersiz yerel ve bağlantı-yerel IPv6 atlanır.
    #[test]
    fn ozel_ipv6_adresleri_atlanir() {
        for url in [
            "http://[::1]/",
            "http://[::1]:8080/",
            "http://[::]/",
            "http://[fc00::1]/",
            "http://[fd12:3456:789a::1]/",
            "http://[fe80::1]/",
            "http://[FE80::ABCD]/",
        ] {
            assert_eq!(https_upgrade_url(url), None, "yükseltilmemeliydi: {url}");
        }
    }

    /// Genel IPv6 adresi yükseltilir ve köşeli parantezleri korunur.
    #[test]
    fn genel_ipv6_adresi_yukseltilir() {
        assert_eq!(
            https_upgrade_url("http://[2001:db8::1]/yol").as_deref(),
            Some("https://[2001:db8::1]/yol")
        );
        assert_eq!(
            https_upgrade_url("http://[2001:db8::1]:80/yol").as_deref(),
            Some("https://[2001:db8::1]/yol")
        );
    }

    /// Yol, sorgu ve parça (fragment) aynen korunur.
    #[test]
    fn sorgu_ve_parca_korunur() {
        assert_eq!(
            https_upgrade_url("http://example.com/a/b?q=1&r=2#bolum").as_deref(),
            Some("https://example.com/a/b?q=1&r=2#bolum")
        );
        // Eğik çizgi olmadan doğrudan sorgu/parça gelen adresler.
        assert_eq!(
            https_upgrade_url("http://example.com?q=1").as_deref(),
            Some("https://example.com?q=1")
        );
        assert_eq!(
            https_upgrade_url("http://example.com#bolum").as_deref(),
            Some("https://example.com#bolum")
        );
    }

    /// Kullanıcı bilgisi (user:pass@) yükseltme sonrası korunur.
    #[test]
    fn kullanici_bilgisi_korunur() {
        assert_eq!(
            https_upgrade_url("http://kullanici:parola@example.com/yol").as_deref(),
            Some("https://kullanici:parola@example.com/yol")
        );
        // Port 80 atılırken kullanıcı bilgisi yerinde kalmalı.
        assert_eq!(
            https_upgrade_url("http://k:s@example.com:80/x").as_deref(),
            Some("https://k:s@example.com/x")
        );
        // Parola içinde '@' geçse bile yalnızca son '@' ayırıcıdır.
        assert_eq!(
            https_upgrade_url("http://k:p@ss@example.com/").as_deref(),
            Some("https://k:p@ss@example.com/")
        );
        // Yerel hedefte kullanıcı bilgisi olsa da yükseltilmez.
        assert_eq!(https_upgrade_url("http://k:p@localhost/"), None);
    }

    /// Host'suz ya da boş girdiler güvenle reddedilir.
    #[test]
    fn bos_host_reddedilir() {
        assert_eq!(https_upgrade_url("http://"), None);
        assert_eq!(https_upgrade_url("http:///yol"), None);
        assert_eq!(https_upgrade_url("http://?q=1"), None);
        assert_eq!(https_upgrade_url("http://#bolum"), None);
        assert_eq!(https_upgrade_url("http://:80/"), None);
        assert_eq!(https_upgrade_url(""), None);
        assert_eq!(https_upgrade_url("kisa"), None);
    }

    /// Yerel ada benzer genel alan adları yanlışlıkla atlanmamalı.
    #[test]
    fn benzer_genel_alan_adlari_yukseltilir() {
        for host in ["local.example.com", "mylocal.dev", "localhost.evil.com"] {
            let url = format!("http://{host}/");
            assert_eq!(
                https_upgrade_url(&url),
                Some(format!("https://{host}/")),
                "yükseltilmeliydi: {url}"
            );
        }
    }

    /// Sadeleştirme: boşluklar, kök noktası ve köşeli parantezler atılır.
    #[test]
    fn ana_makine_adi_sadelestirilir() {
        for host in [
            "localhost",
            "  localhost  ",
            "localhost.",
            "LOCALHOST",
            "app.localhost",
            "app.LOCALHOST.",
            "yazici.local",
            "YAZICI.LOCAL",
            "[::1]",
            " ::1 ",
            "[::1].",
            "[fe80::1]",
            "127.0.0.1",
        ] {
            assert!(is_local_or_private_host(host), "yerel sayılmalıydı: {host}");
        }
    }

    /// Boş ve yalnızca parantez/nokta içeren girdiler yerel sayılır.
    #[test]
    fn bos_girdi_yerel_sayilir() {
        for host in ["", "   ", ".", "[]", " [ ] "] {
            assert!(
                is_local_or_private_host(host),
                "yerel sayılmalıydı: {host:?}"
            );
        }
    }

    /// Genel alan adları ve genel IP adresleri yerel sayılmaz.
    #[test]
    fn genel_adresler_yerel_sayilmaz() {
        for host in [
            "example.com",
            "172.32.0.5",
            "8.8.8.8",
            "1.1.1.1",
            "2001:db8::1",
            "[2001:db8::1]",
            "local.example.com",
        ] {
            assert!(!is_local_or_private_host(host), "yerel olmamalıydı: {host}");
        }
    }
}
