//! Filtre motoru: liste derleme, istek kararı ve kozmetik seçiciler.

use std::sync::atomic::{AtomicU64, Ordering};

use adblock::Engine as AdblockEngine;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::{Request, RequestType};

use crate::AdblockError;
use crate::lists;

/// Bir ağ isteğinin kaynak türü.
///
/// CEF tarafındaki `cef_resource_type_t` değerleri buraya eşlenir; adblock
/// motoru `$image`, `$script` gibi tür seçeneklerini buna göre uygular.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceKind {
    /// Ana çerçeve (sekme gezinmesi).
    Document,
    /// Alt çerçeve (iframe).
    Subdocument,
    /// CSS dosyası.
    Stylesheet,
    /// JavaScript dosyası.
    Script,
    /// Görsel.
    Image,
    /// Yazı tipi.
    Font,
    /// Ses/video.
    Media,
    /// XHR/fetch isteği.
    Xhr,
    /// Diğer (ping, object, bilinmeyen).
    Other,
}

impl ResourceKind {
    /// adblock motorunun beklediği istek türü dizesi.
    ///
    /// Motor bu dizeleri kendi `RequestType` değerlerine çevirir; bilinmeyen
    /// bir dize `Other` olarak yorumlanır.
    pub const fn request_type_str(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Subdocument => "subdocument",
            Self::Stylesheet => "stylesheet",
            Self::Script => "script",
            Self::Image => "image",
            Self::Font => "font",
            Self::Media => "media",
            Self::Xhr => "xhr",
            Self::Other => "other",
        }
    }

    /// adblock motorunun `RequestType` karşılığı.
    ///
    /// [`Self::request_type_str`] ile aynı eşlemeyi tipli olarak verir.
    pub const fn request_type(self) -> RequestType {
        match self {
            Self::Document => RequestType::Document,
            Self::Subdocument => RequestType::Subdocument,
            Self::Stylesheet => RequestType::Stylesheet,
            Self::Script => RequestType::Script,
            Self::Image => RequestType::Image,
            Self::Font => RequestType::Font,
            Self::Media => RequestType::Media,
            Self::Xhr => RequestType::Xmlhttprequest,
            Self::Other => RequestType::Other,
        }
    }
}

/// Derlenmiş filtre listeleri ve engelleme sayaçları.
///
/// Kurulum bir kez yapılır; `should_block` sıcak yolda yalnızca `&self` alır ve
/// kendi tarafımızda kilit kullanmaz (sayaç `AtomicU64`).
pub struct FilterEngine {
    engine: AdblockEngine,
    rule_count: usize,
    blocked_count: AtomicU64,
}

impl std::fmt::Debug for FilterEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FilterEngine")
            .field("rule_count", &self.rule_count)
            .field("blocked_count", &self.blocked_count())
            .finish_non_exhaustive()
    }
}

impl FilterEngine {
    /// Filtre listelerini (EasyList biçimi, satır satır) yükler.
    ///
    /// Yorumlar, boş satırlar ve `[Adblock Plus 2.0]` başlıkları sorun değildir:
    /// ayrıştırılamayan satırlar motor tarafından sessizce atlanır.
    pub fn from_filter_lists(lists: &[&str]) -> Result<Self, AdblockError> {
        let joined = lists::join(lists);
        Self::build(&joined)
    }

    /// Kuralları doğrudan yükler (testler ve kullanıcı tanımlı kurallar için).
    pub fn from_rules(rules: &[String]) -> Result<Self, AdblockError> {
        let refs: Vec<&str> = rules.iter().map(String::as_str).collect();
        let joined = lists::join(&refs);
        Self::build(&joined)
    }

    fn build(text: &str) -> Result<Self, AdblockError> {
        let rule_count = lists::count_rules(text);
        if rule_count == 0 {
            return Err(AdblockError::EmptyFilterList);
        }

        let mut set = FilterSet::new(false);
        set.add_filter_list(text.to_owned(), ParseOptions::default());

        Ok(Self {
            engine: AdblockEngine::new_with_filter_set(set),
            rule_count,
            blocked_count: AtomicU64::new(0),
        })
    }

    /// İstek engellenmeli mi?
    ///
    /// `source_url` verilmezse istek kendi URL'i ile eşleştirilir; böylece istek
    /// birinci taraf sayılır ve `$third-party` kuralları üst düzey gezinmeleri
    /// yanlışlıkla engellemez. Ayrıştırılamayan URL'ler engellenmez.
    ///
    /// Engellenen her istek [`Self::blocked_count`] sayacını artırır.
    pub fn should_block(&self, url: &str, source_url: Option<&str>, kind: ResourceKind) -> bool {
        let source = source_url.unwrap_or(url);
        let request = match Request::new(url, source, kind.request_type_str(), "get") {
            Ok(request) => request,
            Err(_) => return false,
        };

        let blocked = self.engine.check_network_request(&request).should_block();
        if blocked {
            self.blocked_count.fetch_add(1, Ordering::Relaxed);
        }
        blocked
    }

    /// Verilen sayfa için gizlenmesi gereken öğelerin CSS seçicileri.
    ///
    /// CEF tarafında sayfaya enjekte edilecek `display: none !important`
    /// kurallarıdır. Yalnızca alan adına özel (`example.com##.reklam`) kurallar
    /// döner; sınıf/kimlik tabanlı genel kurallar için `hidden_class_id_selectors`
    /// gerekir. Sonuç sıralıdır, böylece çıktı kararlıdır.
    pub fn cosmetic_selectors(&self, url: &str) -> Vec<String> {
        let resources = self.engine.url_cosmetic_resources(url);
        let mut selectors: Vec<String> = resources.hide_selectors.into_iter().collect();
        selectors.sort();
        selectors
    }

    /// Yüklenen kural satırı sayısı (yorum/boş satır/başlık hariç).
    pub fn rule_count(&self) -> usize {
        self.rule_count
    }

    /// Bu motor tarafından engellenen istek sayısı.
    pub fn blocked_count(&self) -> u64 {
        self.blocked_count.load(Ordering::Relaxed)
    }
}
