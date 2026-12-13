# Rustium Hibrit Motor Mimarisi — Tasarım Belgesi

> Durum: Onay Bekliyor · Tarih: 13 Aralık 2026 · Taban Sürüm: v0.6.1

---

## 1. Problem Tanımı ve Hedefler

v0.6.1 sürümünde `--release` ikilisiyle yapılan gerçek Chrome karşılaştırmasında ([bench-compare.sh](file:///home/efe/project/rust%20chrome/scripts/bench-compare.sh) — 4 sekme: `example.org` + 3 Wikipedia sayfası):

| Tarayıcı / Durum | Süreç Sayısı | Toplam PSS | Chrome'a Göre Fark |
|---|---:|---:|---:|
| Google Chrome | 16 | 588.9 MB | — |
| Rustium (canlı) | 10 | 577.2 MB | −11.7 MB (%2,0) |
| Rustium (askıda, 2 canlı / 2 uyutulmuş) | 6 | 549.0 MB | −39.9 MB (**%6,8**) |

Rustium aynı Chromium 158 motorunu (CEF) benzer süreç modeliyle çalıştırdığı sürece, Browser + GPU + Utility + canlı Renderer süreçlerinin **~350–450 MB'lık sabit taban vergisini** yalnızca bayraklarla kıramaz. Wikipedia gibi statik/okuma ağırlıklı sayfalar için bile tam V8 JIT, Blink DOM ve GPU kompozitörünü ayağa kaldırmak yapısal bir israftır.

**Ölçülebilir Hedefler:**
- **1–4 sekme (günlük/okuma ağırlıklı):** `< 250 MB` PSS (salt okuma/statik sekmelerde `120–180 MB` — Chrome `588.9 MB`'a karşı **%70+ kazanç**).
- **10–20+ karışık sekme:** Chrome'un toplam PSS'inin **yarısından az (`< %45`)**.
- **Son kullanıcı deneyimi:** Motor seçimi için teknik ayar veya zorunlu düğme yok; sıfır-sürtünmeli otomatik karar + kırılan sayfa yok + yerleşik özelliklerle sıfır eklenti RAM vergisi.

---

## 2. Mimari Şema: Chrome vs Rustium Çift Katmanlı Hibrit Motoru

### Chrome'un Çoklu Süreç Maliyeti

```text
                        ┌────────────────────────────────────┐
                        │     Browser Process (~140-200 MB)  │
                        │ UI + Ağ + Profil + Eklenti + Cache │
                        └───────┬─────────────┬──────────────┘
                                │ IPC         │ IPC
                ┌───────────────▼──┐       ┌──▼─────────────────────────┐
                │   GPU Process    │       │  Utility / Network / Audio │
                │  (~120-180 MB)   │       │        (~60-90 MB)         │
                └──────────────────┘       └────────────────────────────┘
                                │ IPC (Site Isolation: her site ayrı süreç)
          ┌─────────────────────┼─────────────────────┐
          ▼                     ▼                     ▼
  ┌───────────────┐     ┌───────────────┐     ┌───────────────┐
  │ Renderer #1   │     │ Renderer #2   │     │ Renderer #N   │
  │ Blink + V8    │     │ Blink + V8    │     │ Blink + V8    │
  └───────────────┘     └───────────────┘     └───────────────┘
```

Chrome'un 4 yapısal RAM sızıntısı:
1. **Sabit Taban Vergisi:** En basit HTML sayfası için dahi Browser + GPU + Utility + Renderer zinciri kurulur.
2. **Site Isolation Çarpanı:** Her kök alan adı ve birçok alt çerçeve (`iframe`) ayrı Blink + V8 örneği açar.
3. **Orantısız Motor Kullanımı:** Okuma sayfaları (haber, viki, dokümantasyon, blog) için tam tarayıcı motoru çalıştırılır.
4. **Geç Arka Plan Temizliği:** Kullanılmayan görseller, DOM ağaçları ve V8 yığınları uzun süre bellekte tutulur.

### Rustium Çift Katmanlı Hibrit Şeması

```text
                    [Kullanıcı URL / Tıklama]
                                │
                                ▼
          ┌───────────────────────────────────────────┐
          │   Ön-Ağ Kalkanı (rastium-core::https +    │
          │   rastium-core::privacy + rastium-adblock)│
          │   • HTTPS-First  • Takip param temizliği  │
          └─────────────────────┬─────────────────────┘
                                │
                                ▼
          ┌───────────────────────────────────────────┐
          │  3 Kademeli Otomatik Motor Sınıflayıcı    │
          │  1. Site tercihi + URL sezgisi (0 ms)     │
          │  2. HTML İçerik Puanlayıcı (~30-50 ms)    │
          │  3. Etkileşimde sessiz yükseltme          │
          └──────────┬─────────────────────┬──────────┘
                     │                     │
      Katman 0: Lite │                     │ Katman 1: Full (CEF 158)
      (Okuma/Statik) │                     │ (Web App / Video / Giriş)
                     ▼                     ▼
  ┌─────────────────────────────┐  ┌──────────────────────────────┐
  │  crates/rastium-lite (Rust) │  │  CEF 158 (Hızlı Uyanışlı)    │
  │  • Saf HTTP çekim + adblock │  │  • Ağır sekme yoksa 0 renderer│
  │  • HTML5 + Readability blok │  │  • Standart vs Ultra Hafif   │
  │  • GTK/Pango/Cairo çizimi   │  │    profili (1 canlı + snapshot)│
  │  • Sıfır JS, sekme ~1-3 MB  │  │  • Medya/Font/3P-JS freni    │
  └──────────────┬──────────────┘  │  • DMA-BUF GPU OSR (60 fps)  │
                 │                 └──────────────┬───────────────┘
                 └──── Tek Tık Geçiş (⚡ / 🌐) ────┘
```

---

## 3. Sıfır-Sürtünmeli 3 Kademeli Otomatik Motor Karar Algoritması

Son kullanıcı hangi motorun çalıştığını düşünmek zorunda kalmaz. Karar üç kademede verilir:

1. **Kademe 1 — Anında URL Sezgisi (`0 ms`):**
   - İlk kontrol `site_prefs.render_mode` (`auto` / `lite` / `full`). Kullanıcının daha önce manuel olarak veya etkileşimle yükselttiği siteler doğrudan seçilen motorda açılır.
   - `auto` kipinde bilinen okuma/statik kalıplar (`wikipedia.org`, `*.readthedocs.io`, `docs.rs`, `example.org`, makale/haber yolları) Katman 0'a; bilinen etkileşimli web uygulamaları (`youtube.com`, `figma.com`, `docs.google.com`, `mail.*`, banka/e-devlet alan adları) doğrudan Katman 1'e yönlendirilir.

2. **Kademe 2 — HTML İçerik Puanlayıcı (`~30–50 ms`):**
   - Katman 0'a yönlenen bir sayfanın HTML'i çekildiğinde içerik tarayıcıya basılmadan önce puanlanır. Aşağıdaki sinyaller saptanırsa kullanıcıya soru sorulmadan anında Katman 1'e (CEF) geçilir:
     - Boş SPA kabuğu (`#root`, `#app`, `__next` kök düğümleriyle birlikte düşük görünür metin oranı),
     - `<input type="password">`, oturum açma / ödeme formu yoğunluğu,
     - `<video>`, `<audio>`, `<canvas>` veya WebGL bağlamı,
     - Captcha / bot doğrulama bileşenleri (`recaptcha`, `turnstile`, `hcaptcha`),
     - `<noscript>` içinde zorunlu JavaScript uyarısı.
   - Gerçek metin/makale içeriği baskın olan sayfalar Katman 0'da çizilir.

3. **Kademe 3 — Etkileşimde Sessiz Yükseltme + Adres Çubuğu Rozeti:**
   - Katman 0'da okunan bir sayfada kullanıcı giriş bağlantısı, yorum kutusu veya etkileşimli öğe tetiklediğinde sayfa sessizce Hızlı Uyanışlı CEF'e geçirilir.
   - İleri düzey kullanıcılar için adres çubuğunda kompakt bir `⚡ / 🌐` rozeti yer alır; tek tıklamayla `Lite ↔ Full` geçişi yapılır ve karar `site_prefs.render_mode` içine kaydedilir.

---

## 4. Bileşen Sınırları ve Veri Modelleri

### `crates/rastium-lite` (Yeni Crate, `#![forbid(unsafe_code)]`)
GTK ve CEF'ten tamamen bağımsız saf Rust okuma/ayrıştırma katmanıdır; birim testleriyle doğrudan doğrulanır.
- **Ağ ve Ön-Engelleme:** `http://`/`https://` isteğini alır; sayfa içi görsel/kaynak referanslarında `rastium-adblock` ile erken süzme uygular.
- **Veri Modeli:**
  - `LiteDocument`: `url`, `title`, `blocks: Vec<LiteBlock>`, `signal: ClassificationSignal`.
  - `LiteBlock`: `Heading { level, text }`, `Paragraph(Vec<InlineSpan>)`, `List { ordered, items }`, `CodeBlock(String)`, `Quote(String)`, `Table { headers, rows }`, `ImageMeta { src, alt }` (XSS riski olmadan düz metin + güvenli bağlantı çıkarımı).
  - `ClassificationSignal`: `RenderLite` | `NeedsFullEngine(UpgradeReason)` (`EmptySpaShell`, `AuthOrForm`, `RichMediaOrCanvas`, `CaptchaGate`, `NoscriptRequired`).

### `crates/rastium-core` (Sınıflayıcı ve Çift Bellek Profili)
- `MemoryProfile`:
  - `Standard`: Site Isolation ve ayrı GPU güvenliği korunur; dengeli arka plan sekmesi askıya alma politikası uygulanır.
  - `UltraLight`: `--enable-low-end-device-mode`, `--process-per-site`, `max_live = 1` (yalnız etkin Katman 1 sekmesi canlı tutulur), agresif V8 kırpma ve medya/betik frenleyici etkinleştirilir.
- `RenderMode`: `Auto` | `Lite` | `Full`.
- `EngineChoice`: `Lite` | `Full`.
- Saf işlevler: `classify_url(url, site_mode, profile) -> EngineChoice` ve `score_html_document(html, url) -> ClassificationSignal`.

### `crates/rastium-store` (SQLite Şema v4)
- `SCHEMA_VERSION = 4` ileri yönlü migrasyonu ile `site_prefs` tablosuna `render_mode TEXT NOT NULL DEFAULT 'auto'` sütunu eklenir; mevcut yakınlaştırma ve kalkan tercihleri korunur.

### `crates/rastium-app` (Hibrit Sekme Barındırıcı ve Uyanış Yönetimi)
- **Hızlı Uyanışlı CEF:** `init_cef()` başlangıçta CEF bağlamını hazır tutar, ancak ilk `Full` sekmesi açılana dek `Browser` ve renderer alt süreci oluşturulmaz (`0 ağır sekme = 0 renderer`). Tüm `Full` sekmeler askıya alındığında veya kapatıldığında renderer süreçleri boşalır.
- **Sekme İçi `gtk::Stack`:** Her `TabView` içinde `lite` görünümü (`gtk::ScrolledWindow` + Pango/Cairo metin/blok çizimi; bağlantı tıklama, metin seçimi, `Ctrl+F`, yakınlaştırma destekli) ve `full` görünümü (`gtk::DrawingArea` / Faz D'de `gtk::GLArea`) bulunur.
- **Medya / WebFont / 3P-JS Frenleyici (Faz C):** `UltraLight` profilinde veya site ayarına göre otomatik oynayan video, dev harici font dosyaları ve üçüncü taraf betikler tıklamayla yüklenecek biçimde frenlenir.
- **Hafif `.user.js` UserScript Katmanı (Faz C):** Yalnızca ana çerçeve yüklendiğinde (`on_load_end`) eşleşen kullanıcı betiklerini çalıştıran hafif mekanizma; arka plan Service Worker maliyeti yoktur.

---

## 5. Dürüst Kapsam ve Son Kullanıcı Sözleşmesi

1. **Web Uyumluluğu (~%99):** YouTube (ücretsiz VP9/AV1/Opus akışları), Gmail, GitHub, Figma, Discord, bankalar, E-Devlet ve tüm SPA uygulamaları Katman 1'de gerçek Chromium 158 (Blink + V8) ile birebir çalışır.
2. **DRM / Patentli Codec Sınırı:** Netflix, Disney+, Exxen, BluTV gibi **Widevine DRM + ticari H.264/AAC** gerektiren servisler standart açık kaynak CEF ikilisinde yer almadığından çalışmaz; bu sınır ürün belgelerinde açıkça belirtilir.
3. **Eklenti Stratejisi:** Rustium penceresiz OSR + Alloy stilini (`--use-alloy-style`) koruduğundan Chrome Web Store eklentileri doğrudan kurulmaz. Chrome kullanıcılarının en sık yüklediği eklentilerin karşılığı (reklam/izleyici engelleyici, kozmetik filtreleme, takip temizleme, koyu arayüz, sekme uyutucu, okuyucu görünümü) yerleşik Rust modülleri olarak **eklenti bellek vergisi olmadan** sunulur; ek özelleştirmeler için hafif `.user.js` UserScript desteği sağlanır.

---

## 6. 4 Bağımsız Alt Faz ve Ölçülebilir Başarı Kriterleri

| Faz | Sürüm | Kapsam | Ölçülebilir Başarı Kriteri |
|---|---|---|---|
| **Faz A** | **v0.6.2** | `rastium-lite` + 3 Kademeli Otomatik Sınıflayıcı + SQLite v4 `render_mode` + Hızlı Uyanışlı CEF + adres çubuğu `⚡/🌐` rozeti | `bench-compare.sh --release` (4 sekme): **≤ 180 MB PSS** (Chrome `588.9 MB`'a karşı **%70+** kazanç) |
| **Faz B** | **v0.6.3** | Çift Profil (`Standart` / `Ultra Hafif`) + 1 Canlı Sekme Kipi & Anında 0 MB Snapshot (önizleme + kaydırma/form geri yükleme) + 10-sekme benchmark modu | 10 karışık sekmede Chrome'un **≤ %40'ı** PSS |
| **Faz C** | **v0.6.4** | Sayfa içi Ağır Medya / WebFont / 3. Taraf JS Frenleyici (`click-to-load`) + Hafif `.user.js` UserScript desteği | Ağır haber/video sitelerinde ek **%20–35** renderer PSS düşüşü |
| **Faz D** | **v0.6.5** | DMA-BUF Sıfır-Kopya GPU OSR (`on_accelerated_paint` → `gtk::GLArea`, NVIDIA/VM için otomatik CPU `on_paint` fallback) | Canlı sekmede CPU piksel tamponu = **0 MB**, **60 fps** akıcı kaydırma |

---

## 7. Hata Yönetimi ve Doğrulama Stratejisi

- **`rastium-lite` Hata Koruması:** Zaman aşımı, geçersiz HTML, yönlendirme döngüsü veya ayrıştırılamayan içerik durumunda uygulama hata ekranı göstermek yerine otomatik olarak Katman 1'e (CEF) devreder; böylece bozuk veya eksik sayfa riski ortadan kalkar.
- **XSS ve Güvenlik Sınırı:** Katman 0'da hiçbir `<script>` etiketi, satır içi `on*` özniteliği veya `javascript:` bağlantısı yürütülmez.
- **Test Kapısı (Her Faz Sonu):**
  - `rastium-lite` birim testleri (HTML blok çıkarımı, SPA/giriş/video/captcha algılama, `rastium-adblock` ön-engelleme).
  - `rastium-core` sınıflayıcı/profil ve `rastium-store` şema v4 migrasyon testleri.
  - Tüm çalışma alanı doğrulaması (`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`).
  - Gerçek `scripts/bench-compare.sh --release` ile Chrome karşısında PSS/süreç ölçümü.
