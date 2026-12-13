//! Rastium çekirdeği: motor bağımsız tarayıcı mantığı.
//!
//! Bu crate bilerek hiçbir pencereleme/motor kütüphanesine bağlı değildir:
//! böylece hem CEF (Chromium) hem de sistem webview'ı arkasında aynı sekme ve
//! bellek mantığı çalışır, ve tümü test edilebilir kalır.

#![forbid(unsafe_code)]

pub mod config;
pub mod engine;
pub mod memory;
pub mod tab;

pub use config::Settings;
pub use engine::{Engine, EngineCapabilities, EngineError, EngineKind, EngineResult};
pub use memory::{MemoryReport, measure_tree};
pub use tab::{SuspendPolicy, SuspendReason, Suspension, Tab, TabId, TabManager, TabState};
