# Graph Report - rust chrome  (2026-12-14)

## Corpus Check
- 63 files · ~65,212 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 5 file(s) not represented in the graph (top: (none) 2, .css 1, .desktop 1)

## Summary
- 1226 nodes · 2400 edges · 92 communities (53 shown, 39 thin omitted)
- Extraction: 92% EXTRACTED · 8% INFERRED · 0% AMBIGUOUS · INFERRED: 188 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `8b966cc7`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- TabId
- super
- with
- Panel
- Ui
- Rustium — Yol Haritası
- memory.rs
- storage.rs
- org.rastium.Browser.yml
- tabs.rs
- tests/engine.rs
- lists.rs
- ui.rs
- Rustium — Linux paketleme
- steps
- handlers.rs
- permissions.rs
- ResourceKind
- downloads.rs
- Rustium — Mimari
- FilterEngine
- load_cached_from
- Rustium Hibrit Motor Mimarisi — Tasarım Belgesi
- Chromium'un hangi parçaları Rust'a çevrilebilir?
- OSR ve Linux alt süreç notları
- privacy.rs
- v0.1 sürüm kontrol listesi
- mod.rs
- ADR-005 — CEF penceresi GTK'ya gömülemiyor
- build-appimage.sh
- bench-compare.sh
- network.rs
- render.rs
- bench-ram.sh
- rastium-app
- AGENTS.md
- fetch-easylist.sh
- shield.rs
- panel.rs
- settings.rs
- input.rs
- 3. AppImage
- history.rs
- permissions.rs
- append_custom_rule
- adblock.rs
- show
- PanelPage
- site_prefs.rs
- README.md
- bookmarks.rs
- MouseKind
- build-deb.sh
- build-debian-container.sh
- [0.7.0] - 2026-12-13
- .conn
- favicon_label

## God Nodes (most connected - your core abstractions)
1. `Ui` - 33 edges
2. `TabId` - 27 edges
3. `AdblockError` - 26 edges
4. `store()` - 25 edges
5. `show()` - 22 edges
6. `TabManager` - 21 edges
7. `FilterEngine` - 20 edges
8. `https_upgrade_url()` - 20 edges
9. `run()` - 18 edges
10. `Panel` - 17 edges

## Surprising Connections (you probably didn't know these)
- `Mimari ve Crate Sınırları` --references--> `content_brake_blocks()`  [EXTRACTED]
  AGENTS.md → crates/rastium-app/src/app/handlers.rs
- `Mimari ve Crate Sınırları` --references--> `set_pointer_cursor()`  [EXTRACTED]
  AGENTS.md → crates/rastium-app/src/ui.rs
- `Mimari ve Crate Sınırları` --references--> `update_filters_now()`  [EXTRACTED]
  AGENTS.md → crates/rastium-app/src/app/adblock.rs
- `Mimari ve Crate Sınırları` --references--> `apply_network_preferences()`  [EXTRACTED]
  AGENTS.md → crates/rastium-app/src/app/settings.rs
- `Mimari ve Crate Sınırları` --references--> `toggle_reader_mode()`  [EXTRACTED]
  AGENTS.md → crates/rastium-app/src/app/mod.rs

## Import Cycles
- 2-file cycle: `crates/rastium-app/src/app/input.rs -> crates/rastium-app/src/app/mod.rs -> crates/rastium-app/src/app/input.rs`
- 2-file cycle: `crates/rastium-app/src/app/mod.rs -> crates/rastium-app/src/app/tabs.rs -> crates/rastium-app/src/app/mod.rs`
- 2-file cycle: `crates/rastium-app/src/panel.rs -> crates/rastium-app/src/ui.rs -> crates/rastium-app/src/panel.rs`
- 2-file cycle: `crates/rastium-adblock/src/engine.rs -> crates/rastium-adblock/src/lib.rs -> crates/rastium-adblock/src/engine.rs`
- 2-file cycle: `crates/rastium-adblock/src/lib.rs -> crates/rastium-adblock/src/lists.rs -> crates/rastium-adblock/src/lib.rs`
- 3-file cycle: `crates/rastium-app/src/app/input.rs -> crates/rastium-app/src/app/tabs.rs -> crates/rastium-app/src/app/mod.rs -> crates/rastium-app/src/app/input.rs`
- 3-file cycle: `crates/rastium-adblock/src/engine.rs -> crates/rastium-adblock/src/lists.rs -> crates/rastium-adblock/src/lib.rs -> crates/rastium-adblock/src/engine.rs`

## Communities (92 total, 39 thin omitted)

### Community 0 - "TabId"
Cohesion: 0.06
Nodes (35): Engine, engine_object_safe_and_suspend_frees_tab(), EngineCapabilities, EngineError, Failed, TabNotFound, Unsupported, EngineKind (+27 more)

### Community 1 - "super"
Cohesion: 0.06
Nodes (36): Result, StoreError, Io, Sqlite, UnsupportedSchema, ayni_dosya_iki_kez_acilir_yani_migrasyon_idempotent(), bellek_deposu_gecmis_ile_acilir(), cok_yeni_sema_reddedilir() (+28 more)

### Community 2 - "with"
Cohesion: 0.05
Nodes (42): name, runs-on, steps, timeout-minutes, concurrency, cancel-in-progress, group, env (+34 more)

### Community 3 - "Panel"
Cohesion: 0.20
Nodes (9): clear(), entry_row(), group_row(), list_box(), open_on_middle_click(), Panel, placeholder_row(), text_block() (+1 more)

### Community 4 - "Ui"
Cohesion: 0.13
Nodes (4): is_shield_enabled_for_url(), TabView, Ui, update_favicon()

### Community 5 - "Rustium — Yol Haritası"
Cohesion: 0.15
Nodes (13): 1. Hedef, 2. İlkeler, 3. Karar kayıtları, 4. Fazlar, 5. Ölçülebilir hedefler, 6. Teknik riskler, 7. Yasal, 8. Gereksinimler (Faz 1) (+5 more)

### Community 6 - "memory.rs"
Cohesion: 0.08
Nodes (27): main(), defaults_roundtrip_through_disk(), legacy_json_without_tuning_fields_uses_defaults(), protected_domain_covers_subdomains(), protected_domain_does_not_match_bare_suffix(), protected_domain_ignores_empty_entries(), protected_domain_matches_exact_host(), protected_domain_strips_port_userinfo_and_path() (+19 more)

### Community 7 - "storage.rs"
Cohesion: 0.10
Nodes (30): add_bookmark(), bookmarks(), clear_downloads(), clear_site_permissions(), download_entry(), DownloadEntry, downloads_recent(), DownloadStatus (+22 more)

### Community 8 - "org.rastium.Browser.yml"
Cohesion: 0.09
Nodes (21): app-id, build-args, env, prepend-path, command, CARGO_HOME, CEF_PATH, finish-args (+13 more)

### Community 9 - "tabs.rs"
Cohesion: 0.09
Nodes (27): Mimari ve Crate Sınırları, toggle_reader_mode(), wire_toolbar(), apply_frame_rates(), set_tab_visibility(), use_gpu_osr(), activate_tab(), apply_policy() (+19 more)

### Community 10 - "tests/engine.rs"
Cohesion: 0.13
Nodes (13): basit_kural_engeller(), gecersiz_url_engellenmez(), genel_sinif_ve_kimlik_secicileri_bulunur(), istisna_kurali_engellemez(), kaynak_turu_eslemesi_image_ile_sinirli(), kaynaksiz_istek_birinci_taraf_sayilir(), kozmetik_istisna_ve_generichide_uygulanir(), kozmetik_secici_doner() (+5 more)

### Community 12 - "lists.rs"
Cohesion: 0.19
Nodes (12): load_cached(), save_cached(), cache_dir(), CACHE_DIR_ENV, cache_root(), CUSTOM_RULES_FILE_NAME, EASYLIST_FILE_NAME, easylist_path() (+4 more)

### Community 13 - "ui.rs"
Cohesion: 0.11
Nodes (15): on_window_destroy(), app_logo_pixbuf(), APP_LOGO_PNG, apply_cursor(), domain_range(), map_button(), menu_item(), set_pointer_cursor() (+7 more)

### Community 14 - "Rustium — Linux paketleme"
Cohesion: 0.25
Nodes (8): 1. Ön koşullar, 2. CEF: neden bu kadar büyük, nereden geliyor, 4. Flatpak, 5. GitHub release hattı, 6. Lisanslar (yayın öncesi zorunlu), 7. Bilinen eksikler / yapılacaklar, 8. Sorun giderme, Rustium — Linux paketleme

### Community 15 - "steps"
Cohesion: 0.13
Nodes (14): jobs, test, name, on, pull_request, push, branches, name (+6 more)

### Community 16 - "handlers.rs"
Cohesion: 0.05
Nodes (42): ACCELERATED_PAINT_SEEN, ANTI_FINGERPRINT_JS, ask_site_permission(), cokme_kurtarma_sayfasi_uretilir_ve_html_kacislar(), content_brake_blocks(), COSMETIC_DOM_SCAN_JS, COSMETIC_SCAN_PREFIX, CRASH_PAGE_MARKER (+34 more)

### Community 17 - "permissions.rs"
Cohesion: 0.12
Nodes (12): PermissionDecision, Allow, Deny, PermissionKind, Camera, Clipboard, Geolocation, Microphone (+4 more)

### Community 18 - "ResourceKind"
Cohesion: 0.08
Nodes (13): CosmeticPlan, DAT_MAGIC, ResourceKind, Document, Font, Image, Media, Other (+5 more)

### Community 19 - "downloads.rs"
Cohesion: 0.22
Nodes (13): ayni_zamanda_baslayanlar_kimlige_gore_siralanir(), depo(), DownloadRecord, ilerleme_ve_durum_guncellenir(), indirme_kaydi_acilir_ve_okunur(), indirmeler_temizlenir_ve_sayiyi_dondurur(), limit_siniri(), olmayan_indirmeyi_guncellemek_hata_vermez() (+5 more)

### Community 20 - "Rustium — Mimari"
Cohesion: 0.22
Nodes (9): 1. Crate grafiği, 2. Motor yüzeyi, 3. Sekme yaşam döngüsü, 4. Bellek muhasebesi, 5. CEF entegrasyonu (Faz 1/2), 6. Arayüz, 7. Veri modeli (SQLite, M5), 8. Güvenlik (+1 more)

### Community 21 - "FilterEngine"
Cohesion: 0.11
Nodes (7): FilterEngine, AdblockError, Deserialization, EmptyFilterList, Io, read_easylist(), read_engine_dat()

### Community 22 - "load_cached_from"
Cohesion: 0.32
Nodes (12): load_cached_from(), save_cached_to(), save_list_to(), is_engine_dat_fresh(), bos_onbellek_dizini_none_doner(), bozuk_engine_dat_listeden_yeniden_derlenir(), cok_listeli_yukleme_iki_listenin_kuralini_uygular(), GeciciDizin (+4 more)

### Community 23 - "Rustium Hibrit Motor Mimarisi — Tasarım Belgesi"
Cohesion: 0.13
Nodes (14): 1. Problem Tanımı ve Hedefler, 2. Mimari Şema: Chrome vs Rustium Çift Katmanlı Hibrit Motoru, 3. Sıfır-Sürtünmeli 3 Kademeli Otomatik Motor Karar Algoritması, 4. Bileşen Sınırları ve Veri Modelleri, 5. Dürüst Kapsam ve Son Kullanıcı Sözleşmesi, 6. 4 Bağımsız Alt Faz ve Ölçülebilir Başarı Kriterleri, 7. Hata Yönetimi ve Doğrulama Stratejisi, Chrome'un Çoklu Süreç Maliyeti (+6 more)

### Community 24 - "Chromium'un hangi parçaları Rust'a çevrilebilir?"
Cohesion: 0.25
Nodes (7): Aday bileşenler ve gerçek durum, Chromium'un hangi parçaları Rust'a çevrilebilir?, Doğru sıra, Karar, Kısa cevap, Neden CEF ile olmaz, Soru

### Community 25 - "OSR ve Linux alt süreç notları"
Cohesion: 0.25
Nodes (7): 1. Sayfa neden görünmüyordu?, 2. Çalışan kombinasyon, 3. OSR akışı, 3 sekme (önceki ölçüm), 4 sekme (example.org, WebAssembly, CSS, Rust), 4. Ölçümler (13 Aralık 2026), OSR ve Linux alt süreç notları

### Community 26 - "privacy.rs"
Cohesion: 0.08
Nodes (45): ana_makine_adi_sadelestirilir(), benzer_genel_alan_adlari_yukseltilir(), bos_girdi_yerel_sayilir(), bos_host_reddedilir(), genel_adresler_yerel_sayilmaz(), genel_ipv4_adresi_yukseltilir(), genel_ipv6_adresi_yukseltilir(), https_upgrade_url() (+37 more)

### Community 27 - "v0.1 sürüm kontrol listesi"
Cohesion: 0.29
Nodes (6): 1. Derleme, 2. Duman testi (zorunlu), 3. Paketleme, 4. Bilinen sınırlar (README'ye yazılmalı), 5. Sürüm notu taslağı, v0.1 sürüm kontrol listesi

### Community 28 - "mod.rs"
Cohesion: 0.09
Nodes (30): apply_zoom(), clear_site_cookies(), close_find_bar(), current_shield_info(), ELEMENT_ZAPPER_JS, find_in_page(), init_cef(), open_dev_tools() (+22 more)

### Community 29 - "ADR-005 — CEF penceresi GTK'ya gömülemiyor"
Cohesion: 0.33
Nodes (5): ADR-005 — CEF penceresi GTK'ya gömülemiyor, Alternatif (yedek), Bulgu, Denenenler (hepsi başarısız), Karar

### Community 30 - "build-appimage.sh"
Cohesion: 0.80
Nodes (5): die(), ensure_appimagetool(), log(), build-appimage.sh script, warn()

### Community 31 - "bench-compare.sh"
Cohesion: 0.40
Nodes (4): DISPLAY, LD_LIBRARY_PATH, measure(), bench-compare.sh script

### Community 32 - "network.rs"
Cohesion: 0.15
Nodes (22): bos_ozel_proxy_etiketi_sistem_proxy_olur(), bos_ozel_proxy_sistem_moduna_duser(), dns_etiketleri_turkce_metin_dondurur(), dns_label_tr(), dogrudan_mod_proxy_kullanmaz(), gecersiz_ozel_dns_etiketi_sistem_dns_olur(), gecersiz_ozel_doh_adresi_none_dondurur(), hazir_doh_saglayicilari_sablon_dondurur() (+14 more)

### Community 33 - "render.rs"
Cohesion: 0.11
Nodes (23): ACTIVE_FPS, copy_dirty_rects(), downsample_bgra(), draw_tab(), ensure_frame_surface(), etkilesim_fps_varsayilan_altmis(), interactive_fps(), kare_kucultme_dortte_bir_olcek_verir() (+15 more)

### Community 36 - "rastium-app"
Cohesion: 0.40
Nodes (5): rastium-adblock, rastium-app, rastium-cli, rastium-core, rastium-store

### Community 37 - "AGENTS.md"
Cohesion: 0.25
Nodes (4): Bağlam İşaretçileri (Context Pointers), Derleme, Test ve Ölçüm, Kritik İnvariantlar ve Tuzaklar, Rustium — Ajan Rehberi

### Community 39 - "shield.rs"
Cohesion: 0.13
Nodes (37): settings(), blocked_cache(), blocked_count_for_browser(), BLOCKED_PER_BROWSER, browser_host(), BROWSER_HOSTS, browser_hosts_cache(), clear_pending_upgrade() (+29 more)

### Community 40 - "panel.rs"
Cohesion: 0.19
Nodes (9): day_label(), download_detail(), download_icon(), download_row(), format_size(), LIST_LIMIT, open_directory(), PANEL_WIDTH (+1 more)

### Community 41 - "settings.rs"
Cohesion: 0.10
Nodes (32): append_profile_switches(), append_switch_value_if_absent(), apply_memory_switches(), apply_network_preferences(), autoplay_policy(), bos_deger_eklenen_ozelliklerle_doldurulur(), bos_degerden_bayraklar_uretilir(), build_js_flags() (+24 more)

### Community 42 - "input.rs"
Cohesion: 0.16
Nodes (15): key_event(), modifiers(), mouse_event(), vk_for(), vk_mapping_covers_common_keys(), wheel_event(), wire_shortcuts(), AppState (+7 more)

### Community 44 - "3. AppImage"
Cohesion: 0.33
Nodes (6): 3.1 Derleme, 3.2 Paketleme, 3.3 AppDir düzeni, 3.4 appimagetool, 3.5 Doğrulama, 3. AppImage

### Community 45 - "history.rs"
Cohesion: 0.21
Nodes (17): arama_adres_ve_unvanda_bulur(), arama_limite_uyar(), arama_yuzde_ve_alt_cizgiyi_kacislar(), depo(), farkli_adresler_ayri_satir_olarak_kaydolur(), gecmis_temizlenir_ve_sayiyi_dondurur(), HistoryEntry, kayit_tutar_ve_ayni_adres_sayaci_artirir() (+9 more)

### Community 46 - "permissions.rs"
Cohesion: 0.22
Nodes (10): ayni_izin_ikinci_yazmada_guncellenir(), depo(), hostun_izinleri_temizlenir_ve_sayilir(), izin_silinir_ve_sonuc_bildirilir(), izin_yazilir_ve_okunur(), izinler_host_ve_ture_gore_siralanir(), kayit_yoksa_none_doner(), listeleme_hosta_gore_filtrelenir() (+2 more)

### Community 47 - "append_custom_rule"
Cohesion: 0.18
Nodes (21): append_custom_rule(), birlestirme_satir_sonlarini_tamamlar(), bos_ozel_kural_eklenmez(), count_rules(), eksik_satir_sonu_olan_dosyaya_kural_eklenir(), GeciciDizin, is_rule_line(), join() (+13 more)

### Community 52 - "adblock.rs"
Cohesion: 0.17
Nodes (16): adblock_blocks(), adblock_engine(), append_custom_rule_and_reload(), cef_istek_turleri_adblock_turlerine_eslenir(), ensure_filters(), FILTER, filter_slot(), FILTER_SOURCES (+8 more)

### Community 56 - "show"
Cohesion: 0.13
Nodes (20): clear_all_cookies(), apply_proxy_sensitivity(), combo(), combo_id(), DNS_MODES, entry(), hint(), option_u64() (+12 more)

### Community 57 - "PanelPage"
Cohesion: 0.33
Nodes (5): open_panel(), PanelPage, Bookmarks, Downloads, History

### Community 58 - "site_prefs.rs"
Cohesion: 0.34
Nodes (11): ayni_site_icin_ikinci_yazma_gunceller(), depo(), kalkan_etkinlestirmek_sifir_olmayan_orani_korur(), kalkan_kapali_hostlar_listelenir(), kalkan_kapatilip_yeniden_acilabilir(), kalkan_kayit_yoksa_varsayilan_olarak_etkindir(), kayit_yoksa_none_doner(), oran_yazilir_ve_okunur() (+3 more)

### Community 60 - "README.md"
Cohesion: 0.12
Nodes (15): 10 Tabs, 1 Tab, Architecture, Building from Source (Linux), Core workspace tests (no CEF download needed), Debian / Ubuntu / Linux Mint (`.deb` package), Features (v0.8.0), Full browser build, `.deb`, and AppImage packaging (+7 more)

### Community 61 - "bookmarks.rs"
Cohesion: 0.36
Nodes (9): ayni_adres_ikinci_kez_eklenince_guncellenir(), Bookmark, depo(), klasor_filtresi_ve_siralama(), satir_oku(), Store, yer_imi_eklenir_ve_okunur(), yer_imi_silinir_ve_ikinci_silme_false_doner() (+1 more)

### Community 62 - "MouseKind"
Cohesion: 0.40
Nodes (4): MouseKind, Down, Move, Up

### Community 66 - "build-deb.sh"
Cohesion: 0.70
Nodes (4): die(), log(), build-deb.sh script, warn()

### Community 68 - "build-debian-container.sh"
Cohesion: 0.60
Nodes (3): die(), log(), build-debian-container.sh script

### Community 69 - "[0.7.0] - 2026-12-13"
Cohesion: 0.20
Nodes (9): [0.0.4] - 2026-12-13, [0.7.0] - 2026-12-13, [0.8.0] - 2026-12-14, Added, Added, Added, Changed, Changed (+1 more)

## Knowledge Gaps
- **49 isolated node(s):** `TabNotFound`, `Unsupported`, `Cef`, `WebView2`, `WryWebKit` (+44 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 368 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **39 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Mimari ve Crate Sınırları` connect `tabs.rs` to `AGENTS.md`, `settings.rs`, `ui.rs`, `handlers.rs`, `adblock.rs`?**
  _High betweenness centrality (0.096) - this node is a cross-community bridge._
- **What connects `TabNotFound`, `Unsupported`, `Cef` to the rest of the system?**
  _49 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `TabId` be split into smaller, more focused modules?**
  _Cohesion score 0.06330988522769344 - nodes in this community are weakly interconnected._
- **Why does `Rustium — Ajan Rehberi` connect `AGENTS.md` to `tabs.rs`?**
  _High betweenness centrality (0.087) - this node is a cross-community bridge._
- **Should `super` be split into smaller, more focused modules?**
  _Cohesion score 0.06187202538339503 - nodes in this community are weakly interconnected._
- **Why does `Ui` connect `Ui` to `Panel`, `tabs.rs`, `input.rs`, `ui.rs`, `mod.rs`?**
  _High betweenness centrality (0.047) - this node is a cross-community bridge._
- **Should `with` be split into smaller, more focused modules?**
  _Cohesion score 0.046511627906976744 - nodes in this community are weakly interconnected._