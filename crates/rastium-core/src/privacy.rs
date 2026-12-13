//! Gizlilik yardımcıları: izleme parametrelerini temizleme ve site eşitliği.
//!
//! Bu modül motor bağımsızdır; yalnızca metin işler ve ağ erişimi yapmaz.

use std::net::{Ipv4Addr, Ipv6Addr};

/// Tam eşleşmeyle kaldırılan izleme parametresi anahtarları (küçük harf).
///
/// `si` ve `ref` bilerek listede yoktur: bu anahtarlar sıkça meşru amaçla
/// (paylaşım/dahili yönlendirme) kullanılır ve kaldırılmaları siteleri bozar.
const TRACKING_KEYS: [&str; 22] = [
    "fbclid",
    "gclid",
    "dclid",
    "gbraid",
    "wbraid",
    "yclid",
    "msclkid",
    "mc_cid",
    "mc_eid",
    "igshid",
    "igsh",
    "_hsenc",
    "_hsmi",
    "mkt_tok",
    "twclid",
    "ttclid",
    "li_fat_id",
    "vero_id",
    "oly_enc_id",
    "oly_anon_id",
    "ref_src",
    "ref_url",
];

/// İki etiketli, kayıt alanı ülke koduyla biten yaygın üst düzey alan adları.
const TWO_LABEL_SUFFIXES: [&str; 21] = [
    "co.uk", "org.uk", "ac.uk", "gov.uk", "com.tr", "org.tr", "net.tr", "gov.tr", "edu.tr",
    "gen.tr", "com.au", "net.au", "co.jp", "ne.jp", "or.jp", "com.br", "co.nz", "co.kr", "com.cn",
    "com.mx", "com.in",
];

/// Tek bir sorgu parametresi anahtarının izleme amaçlı olup olmadığını söyler.
///
/// Anahtar karşılaştırması büyük/küçük harf duyarsızdır; `utm_` öneki ayrıca
/// kontrol edilir çünkü UTM ailesi (`utm_source`, `utm_medium`, ...) açık uçludur.
fn is_tracking_param(key: &str) -> bool {
    if key.len() >= 4 && key.as_bytes()[..4].eq_ignore_ascii_case(b"utm_") {
        return true;
    }
    TRACKING_KEYS
        .iter()
        .any(|known| key.eq_ignore_ascii_case(known))
}

/// URL'deki izleme parametrelerini kaldırır.
///
/// Yalnızca `http://` ve `https://` adresleri işlenir; diğer şemalar
/// (`file://`, `about:blank`, ...) olduğu gibi bırakılır ve `None` döner.
/// Kaldırılacak parametre yoksa ya da sorgu dizesi zaten boşsa da `None`
/// döner; böylece çağıran taraf "değişiklik yok" ile "temizlendi" durumunu
/// ayırt edebilir.
///
/// Parça (`#fragment`) korunur ve sorgu dizesinin sonuna yeniden eklenir.
/// Tüm parametreler kaldırılırsa gereksiz `?` işareti de düşürülür.
pub fn strip_tracking_params(url: &str) -> Option<String> {
    // UTF-8 güvenli önek kontrolü: dilim sınırı karakter ortasına düşemez.
    let http_scheme = url
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("http://"));
    let https_scheme = url
        .get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case("https://"));
    if !http_scheme && !https_scheme {
        return None;
    }

    // Parça önce ayrılır; sorgu yalnızca parçadan önceki bölümde aranır.
    let (before_frag, frag) = match url.split_once('#') {
        Some((before, fragment)) => (before, format!("#{fragment}")),
        None => (url, String::new()),
    };

    // Sorgu yoksa temizlenecek bir şey de yoktur.
    let (base, query) = before_frag.split_once('?')?;
    if query.is_empty() {
        return None;
    }

    let mut kept: Vec<&str> = Vec::new();
    let mut removed_any = false;
    for segment in query.split('&') {
        let key = segment.split_once('=').map_or(segment, |(k, _)| k);
        if is_tracking_param(key) {
            removed_any = true;
        } else {
            kept.push(segment);
        }
    }

    if !removed_any {
        return None;
    }

    if kept.is_empty() {
        Some(format!("{base}{frag}"))
    } else {
        Some(format!("{base}?{}{frag}", kept.join("&")))
    }
}

/// Host adını karşılaştırma için sadeleştirir.
///
/// Boşluklar, sondaki nokta ve IPv6 köşeli parantezleri atılır; sonuç küçük
/// harfe çevrilir.
fn normalize_host(host: &str) -> String {
    host.trim_matches(|c: char| c.is_ascii_whitespace())
        .trim_end_matches('.')
        .trim_matches(|c| c == '[' || c == ']')
        .to_ascii_lowercase()
}

/// Verilen host'un kayıt alanını (registrable site) döndürür.
///
/// `www.example.com` → `example.com`, `a.b.example.co.uk` → `example.co.uk`.
/// İki etiketli yaygın ülke kodu son ekleri (`com.tr`, `co.uk`, ...) tek
/// etiket gibi sayılır; bilinmeyen son eklerde son iki etiket yeterlidir.
fn registrable_site(host: &str) -> String {
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() <= 2 {
        return host.to_owned();
    }
    let last_two = format!("{}.{}", labels[labels.len() - 2], labels[labels.len() - 1]);
    let is_two_label_suffix = TWO_LABEL_SUFFIXES
        .iter()
        .any(|suffix| suffix.eq_ignore_ascii_case(&last_two));
    if is_two_label_suffix && labels.len() >= 3 {
        labels[labels.len() - 3..].join(".")
    } else {
        last_two
    }
}

/// İki host'un aynı siteye (kayıt alanına) ait olup olmadığını söyler.
///
/// Alt alan adları aynı site sayılır (`www.example.com` ≈ `api.example.com`).
/// IP adresleri alt alan adı taşımadığı için yalnızca birebir eşleşmede aynı
/// site kabul edilir. Taraflardan biri boşsa (ör. yeni sekme) muhafazakâr
/// biçimde aynı site döner; böylece bilinmeyen taraf yüzünden istek
/// engellenmez.
pub fn is_same_site(host_a: &str, host_b: &str) -> bool {
    let a = normalize_host(host_a);
    let b = normalize_host(host_b);

    if a.is_empty() || b.is_empty() || a == b {
        return true;
    }

    let a_is_ip = a.parse::<Ipv4Addr>().is_ok() || a.parse::<Ipv6Addr>().is_ok();
    let b_is_ip = b.parse::<Ipv4Addr>().is_ok() || b.parse::<Ipv6Addr>().is_ok();
    if a_is_ip || b_is_ip {
        return false;
    }

    registrable_site(&a) == registrable_site(&b)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `utm_*` önekli tüm parametreler kaldırılmalı.
    #[test]
    fn utm_parametreleri_kaldirilir() {
        let url =
            "https://example.org/sayfa?utm_source=bulten&utm_medium=e-posta&utm_campaign=bahar";
        assert_eq!(
            strip_tracking_params(url).as_deref(),
            Some("https://example.org/sayfa")
        );
    }

    /// Reklam/tıklama kimlikleri tek tek kaldırılmalı.
    #[test]
    fn reklam_tiklama_kimlikleri_kaldirilir() {
        for key in ["fbclid", "gclid", "yclid", "msclkid", "twclid", "mc_eid"] {
            let url = format!("https://example.org/?{key}=abc&x=1");
            assert_eq!(
                strip_tracking_params(&url).as_deref(),
                Some("https://example.org/?x=1"),
                "{key} kaldırılmalıydı"
            );
        }
    }

    /// Anahtar eşleşmesi büyük/küçük harf duyarsız olmalı.
    #[test]
    fn buyuk_harfli_izleme_anahtarlari_kaldirilir() {
        let url = "https://example.org/?UTM_SOURCE=abc&FBCLID=def&id=7";
        assert_eq!(
            strip_tracking_params(url).as_deref(),
            Some("https://example.org/?id=7")
        );
    }

    /// Meşru parametreler ve aralarındaki sıra korunmalı.
    #[test]
    fn mesru_parametreler_ve_siralari_korunur() {
        let url = "https://example.org/ara?q=rust&gclid=1&sayfa=2&dil=tr";
        assert_eq!(
            strip_tracking_params(url).as_deref(),
            Some("https://example.org/ara?q=rust&sayfa=2&dil=tr")
        );
    }

    /// Parça (`#fragment`) temizlik sonrası yerinde kalmalı.
    #[test]
    fn parca_korunur() {
        let url = "https://example.org/a?utm_source=x&b=2#bolum-3";
        assert_eq!(
            strip_tracking_params(url).as_deref(),
            Some("https://example.org/a?b=2#bolum-3")
        );
        // Parça içindeki '?' ve '&' karakterleri sorgu sanılmamalı.
        let url = "https://example.org/a?utm_source=x#b?c=d&e=f";
        assert_eq!(
            strip_tracking_params(url).as_deref(),
            Some("https://example.org/a#b?c=d&e=f")
        );
    }

    /// Tüm parametreler kaldırılırsa soru işareti de düşmeli.
    #[test]
    fn tum_parametreler_kaldirilirsa_soru_isareti_duser() {
        assert_eq!(
            strip_tracking_params("https://example.org/yol?utm_source=x&fbclid=y").as_deref(),
            Some("https://example.org/yol")
        );
        assert_eq!(
            strip_tracking_params("https://example.org/?gclid=y#ust").as_deref(),
            Some("https://example.org/#ust")
        );
    }

    /// İzleme parametresi yoksa değişiklik bildirilmemeli.
    #[test]
    fn temiz_url_icin_none_doner() {
        assert_eq!(
            strip_tracking_params("https://example.org/yol?a=1&b=2"),
            None
        );
        assert_eq!(strip_tracking_params("https://example.org/yol"), None);
        // Sorgu dizesi boşsa da değişiklik yok sayılır.
        assert_eq!(strip_tracking_params("https://example.org/yol?"), None);
        // 'si' ve 'ref' meşru kabul edilir, kaldırılmaz.
        assert_eq!(
            strip_tracking_params("https://example.org/?si=1&ref=2"),
            None
        );
    }

    /// HTTP/HTTPS dışı şemalar işlenmemeli.
    #[test]
    fn http_disi_semalar_icin_none_doner() {
        assert_eq!(
            strip_tracking_params("file:///tmp/a.html?utm_source=x"),
            None
        );
        assert_eq!(strip_tracking_params("about:blank?utm_source=x"), None);
        assert_eq!(strip_tracking_params("data:text/plain,gclid=1"), None);
    }

    /// Büyük harfli şema da kabul edilmeli (şema karşılaştırması duyarsız).
    #[test]
    fn buyuk_harfli_sema_kabul_edilir() {
        assert_eq!(
            strip_tracking_params("HTTPS://Example.ORG/?UTM_MEDIUM=x&a=1").as_deref(),
            Some("HTTPS://Example.ORG/?a=1")
        );
    }

    /// Tam host eşleşmesi aynı site döndürür.
    #[test]
    fn ayni_host_ayni_sitedir() {
        assert!(is_same_site("example.com", "example.com"));
        // Sondaki nokta ve büyük/küçük harf farkı yok sayılır.
        assert!(is_same_site("Example.COM.", "example.com"));
    }

    /// Alt alan adları aynı site sayılır.
    #[test]
    fn alt_alan_adlari_ayni_sitedir() {
        assert!(is_same_site("www.example.com", "api.example.com"));
        assert!(is_same_site("a.b.example.com", "example.com"));
    }

    /// İki etiketli ülke kodu son ekleri doğru çözülmeli.
    #[test]
    fn iki_etiketli_ulke_son_ekleri_dogru_cozulur() {
        assert!(is_same_site("www.example.com.tr", "shop.example.com.tr"));
        assert!(!is_same_site("example.com.tr", "baska.com.tr"));
        assert!(is_same_site("news.example.co.uk", "example.co.uk"));
        assert!(!is_same_site("example.co.uk", "example.org.uk"));
    }

    /// Farklı kayıt alanları farklı sitedir.
    #[test]
    fn farkli_siteler_ayri_sayilir() {
        assert!(!is_same_site("example.com", "example.org"));
        assert!(!is_same_site("evil-example.com", "example.com"));
        assert!(!is_same_site("example.com.evil.net", "example.com"));
    }

    /// IP adresleri yalnızca birebir eşleşmede aynı site olur.
    #[test]
    fn ip_adresleri_alt_alan_adi_tasimaz() {
        assert!(is_same_site("192.168.0.1", "192.168.0.1"));
        assert!(!is_same_site("192.168.0.1", "192.168.0.2"));
        // IPv6 köşeli parantezleri temizlenir, ancak ön ek eşleşmesi yapılmaz.
        assert!(is_same_site("[::1]", "::1"));
        assert!(!is_same_site("2001:db8::1", "2001:db8::2"));
    }

    /// Boş host bilinmeyen taraf sayılır ve engellemeye yol açmaz.
    #[test]
    fn bos_host_ayni_site_sayilir() {
        assert!(is_same_site("", "example.com"));
        assert!(is_same_site("example.com", "   "));
        assert!(is_same_site("[.]", ""));
    }
}
