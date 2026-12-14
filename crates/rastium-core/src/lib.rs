//! Rastium çekirdeği: motor bağımsız tarayıcı mantığı.
//!
//! Bu crate bilerek hiçbir pencereleme/motor kütüphanesine bağlı değildir:
//! böylece hem CEF (Chromium) hem de sistem webview'ı arkasında aynı sekme ve
//! bellek mantığı çalışır, ve tümü test edilebilir kalır.

#![forbid(unsafe_code)]

pub mod config;
pub mod engine;
pub mod https;
pub mod memory;
pub mod network;
pub mod privacy;
pub mod tab;

pub use config::Settings;
pub use engine::{Engine, EngineCapabilities, EngineError, EngineKind, EngineResult};
pub use https::{https_upgrade_url, is_local_or_private_host};
pub use memory::{MemoryReport, measure_tree};
pub use network::{
    ProxyConfig, dns_label_tr, proxy_label_tr, resolve_doh_template, resolve_proxy_config,
};
pub use privacy::{is_same_site, strip_tracking_params};
pub use tab::{SuspendPolicy, SuspendReason, Suspension, Tab, TabId, TabManager, TabState};
