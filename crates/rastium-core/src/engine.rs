//! Motor soyutlaması.
//!
//! Rastium bir motor yazmaz; var olan bir motoru yönetir. Bu trait, CEF
//! (Chromium) ve wry (sistem webview) arkasındaki ortak yüzeydir. Amaç, sekme
//! ve bellek mantığının motordan habersiz kalması: yarın CEF'e geçildiğinde
//! uygulama kodu değişmez.

use std::fmt;

use crate::tab::TabId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineKind {
    /// Chromium Embedded Framework: her platformda Chromium.
    Cef,
    /// Linux/macOS sistem webview'ı (WebKitGTK / WKWebView).
    WryWebKit,
    /// Windows WebView2 (Chromium tabanlı).
    WebView2,
}

impl fmt::Display for EngineKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Cef => "cef",
            Self::WryWebKit => "wry-webkit",
            Self::WebView2 => "webview2",
        };
        f.write_str(name)
    }
}

/// Motorun ne yapabildiği. Sekme politikası buna göre karar verir
/// (örneğin istek filtreleme yoksa adblock sessizce kapanmaz, uyarı verilir).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EngineCapabilities {
    /// Ağ isteklerini engelleyebiliyor mu (adblock).
    pub request_filtering: bool,
    /// Sayfaya kullanıcı betiği enjekte edebiliyor mu.
    pub user_scripts: bool,
    /// Sekme başına ayrı işletim sistemi süreci var mı (gerçek RAM ölçümü).
    pub per_tab_process: bool,
    /// DRM (Widevine) destekli mi.
    pub drm: bool,
}

#[derive(Debug)]
pub enum EngineError {
    Unsupported(&'static str),
    TabNotFound(TabId),
    Failed(String),
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "motor bunu desteklemiyor: {what}"),
            Self::TabNotFound(id) => write!(f, "sekme bulunamadı: {}", id.0),
            Self::Failed(msg) => write!(f, "motor hatası: {msg}"),
        }
    }
}

impl std::error::Error for EngineError {}

pub type EngineResult<T> = Result<T, EngineError>;

/// Motorun uygulamaya sunduğu tek yüzey.
///
/// Nesne güvenli (object-safe): `Box<dyn Engine>` olarak tutulur.
pub trait Engine {
    fn kind(&self) -> EngineKind;

    fn capabilities(&self) -> EngineCapabilities;

    /// Sekmeyi verilen adrese götürür; sekme yoksa oluşturma kararı çağıranın.
    fn navigate(&mut self, tab: TabId, url: &str) -> EngineResult<()>;

    /// Sekmenin motor kaynağını serbest bırakır (RAM kazancının kaynağı).
    fn suspend(&mut self, tab: TabId) -> EngineResult<()>;

    /// Askıya alınmış sekmeyi adresten yeniden kurar.
    fn resume(&mut self, tab: TabId, url: &str) -> EngineResult<()>;

    /// Sekmenin gerçek bellek kullanımı (bayt); motor ölçemiyorsa `None`.
    fn memory(&self, tab: TabId) -> EngineResult<Option<u64>>;
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    /// Trait'in nesne olarak kullanılabildiğini ve sözleşmeyi kanıtlayan sahte motor.
    struct MockEngine {
        caps: EngineCapabilities,
        live: HashMap<TabId, String>,
    }

    impl Engine for MockEngine {
        fn kind(&self) -> EngineKind {
            EngineKind::Cef
        }

        fn capabilities(&self) -> EngineCapabilities {
            self.caps
        }

        fn navigate(&mut self, tab: TabId, url: &str) -> EngineResult<()> {
            self.live.insert(tab, url.to_owned());
            Ok(())
        }

        fn suspend(&mut self, tab: TabId) -> EngineResult<()> {
            self.live.remove(&tab);
            Ok(())
        }

        fn resume(&mut self, tab: TabId, url: &str) -> EngineResult<()> {
            if self.live.contains_key(&tab) {
                return Err(EngineError::Failed("sekme zaten canlı".into()));
            }
            self.live.insert(tab, url.to_owned());
            Ok(())
        }

        fn memory(&self, tab: TabId) -> EngineResult<Option<u64>> {
            Ok(self.live.contains_key(&tab).then_some(42))
        }
    }

    #[test]
    fn engine_object_safe_and_suspend_frees_tab() {
        let mut engine: Box<dyn Engine> = Box::new(MockEngine {
            caps: EngineCapabilities {
                per_tab_process: true,
                ..Default::default()
            },
            live: HashMap::new(),
        });
        let tab = TabId(1);
        engine.navigate(tab, "https://example.org").unwrap();
        assert_eq!(engine.memory(tab).unwrap(), Some(42));
        engine.suspend(tab).unwrap();
        assert_eq!(engine.memory(tab).unwrap(), None);
        engine.resume(tab, "https://example.org").unwrap();
        assert_eq!(engine.memory(tab).unwrap(), Some(42));
    }
}
