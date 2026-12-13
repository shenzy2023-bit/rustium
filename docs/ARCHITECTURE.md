# Rustium — Mimari

## 1. Crate grafiği

```
rastium-core          (lib, motor bağımsız, %100 test edilebilir)
├── engine.rs       Engine trait + yetenekler + hata
├── tab.rs          Tab, TabManager, SuspendPolicy, askıya alma kararı
├── memory.rs       /proc PSS ölçümü, süreç ağacı
└── config.rs       Settings (JSON)

rastium-cli           (bin: rastium-mem) — RAM ölçüm aracı
rastium-app           (Faz 1) — pencere, CEF, sekme çubuğu, IPC
```

Bağımlılık yönü tek: `app → core`. Çekirdek hiçbir pencereleme kütüphanesi
bilmez; bu yüzden CEF'e geçiş uygulama katmanını değiştirmez.

## 2. Motor yüzeyi

```rust
pub trait Engine {
    fn kind(&self) -> EngineKind;
    fn capabilities(&self) -> EngineCapabilities;
    fn navigate(&mut self, tab: TabId, url: &str) -> EngineResult<()>;
    fn suspend(&mut self, tab: TabId) -> EngineResult<()>;
    fn resume(&mut self, tab: TabId, url: &str) -> EngineResult<()>;
    fn memory(&self, tab: TabId) -> EngineResult<Option<u64>>;
}
```

`EngineCapabilities` (`request_filtering`, `user_scripts`, `per_tab_process`,
`drm`) politika katmanına "bu motorda ne mümkün" bilgisini verir; özellik
sessizce kapanmaz, arayüzde uyarı çıkar.

## 3. Sekme yaşam döngüsü

```
open ──► Loading ──► Live ──(idle | capacity | budget)──► Suspended
                       ▲                                      │
                       └──────────── activate / resume ───────┘
```

- `TabManager::tick(now, total_pss)` her ~5 saniyede çağrılır.
- Sıra: **idle** → **bütçe** → **eşzamanlılık**. Aktif ve sabitlenmiş sekme asla
  askıya alınmaz; adaylar en eski `last_active` önce olacak şekilde sıralanır.
- Askıya alma = motor kaynağının serbest bırakılması (`Engine::suspend`), adres
  ve başlık `Tab` içinde kalır; geri dönüşte `Engine::resume` sayfayı yeniden
  kurar (form durumu kaybı riski → M3'te form koruması).

## 4. Bellek muhasebesi

- Linux: `/proc/<pid>/smaps_rollup` → `Pss:` (paylaşılan sayfalar süreçlere
  bölünerek sayılır; toplam gerçek fiziksel kullanım).
- Süreç ağacı `/proc/*/stat` üzerinden ebeveyn bağlarıyla kurulur.
- Windows (M6): `GetProcessMemoryInfo` + `Private Working Set`.
- `rastium-mem` aynı aracı Chrome'a karşı da çalıştırır: karşılaştırma tarafsız olur.

## 5. CEF entegrasyonu (Faz 1/2)

- Crate: `cef` **158.1.1+158.0.7** (Chromium 158 tabanlı).
- İki süreç: `rastium-app` (tarayıcı) + `rastium-cef-helper` (renderer/GPU/utility).
  Helper, CEF'in alt süreç mekanizması için ayrı yürütülebilir dosya olmak zorunda.
- Linux sandbox: `chrome-sandbox` setuid veya user namespace. Paketlemede
  setuid helper; geliştirmede `--no-sandbox` (yalnızca geliştirme).
- Navigasyon, sekme başına `CefBrowser`; askıya alma = `close_browser`.
- İstek filtreleme: `CefRequestHandler::on_before_resource_load` (adblock).
- Sürüm sabitleme: `cef` crate sürümü = CEF binary sürümü; CI'da kontrol.

## 6. Arayüz

- Tarayıcı "chrome"u (sekme çubuğu, adres çubuğu) kendi webview'ında HTML/CSS
  olarak çizilir; Rust ile IPC (`window.__rastium` köprüsü).
- Neden: UI değişikliği Rust derlemesi gerektirmez, token maliyeti düşük, tema
  desteği bedava.
- Sekmeler: her sekme ayrı `CefBrowser`, chrome yüksekliğinin altına konumlanır.

## 7. Veri modeli (SQLite, M5)

```sql
history(id, url, title, visited_at, visit_count)
bookmarks(id, url, title, folder, created_at)
session(tab_id, url, title, pinned, last_active)
settings(key, value)
```

## 8. Güvenlik

- Site izolasyonu CEF'in süreç modelinden gelir; kapatılmaz.
- Kalıcı veriler profil klasöründe; şifreleme yok (v1 hedefi değil).
- Otomatik güncelleme: CEF sürümü + uygulama sürümü; imzalı paket (M6).
- Açık uyarı: v1.0 öncesi sürümler günlük/hassas kullanım için değildir.
