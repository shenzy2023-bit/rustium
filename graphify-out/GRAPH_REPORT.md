# Graph Report - rust chrome  (2026-12-13)

## Corpus Check
- 59 files · ~55,199 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 5 file(s) not represented in the graph (top: (none) 2, .css 1, .desktop 1)

## Summary
- 1113 nodes · 2171 edges · 74 communities (46 shown, 28 thin omitted)
- Extraction: 93% EXTRACTED · 7% INFERRED · 0% AMBIGUOUS · INFERRED: 160 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `6327c85b`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- TabId
- super
- with
- panel.rs
- Ui
- Rustium — Yol Haritası
- memory.rs
- storage.rs
- org.rastium.Browser.yml
- tabs.rs
- tests/engine.rs
- lists.rs
- with_active_browser
- Rustium — Linux paketleme
- steps
- handlers.rs
- permissions.rs
- ResourceKind
- .conn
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
- Rustium
- render.rs
- bench-ram.sh
- rastium-app
- AGENTS.md
- fetch-easylist.sh
- shield.rs
- config.rs
- settings.rs
- input.rs
- 3. AppImage
- history.rs
- session.rs
- AdblockError
- adblock.rs
- get_site_permission
- DownloadEntry
- parse_dom_tokens
- draw_tab

## God Nodes (most connected - your core abstractions)
1. `Ui` - 33 edges
2. `TabId` - 27 edges
3. `store()` - 25 edges
4. `AdblockError` - 23 edges
5. `run()` - 21 edges
6. `TabManager` - 21 edges
7. `FilterEngine` - 20 edges
8. `https_upgrade_url()` - 20 edges
9. `Panel` - 17 edges
10. `show()` - 14 edges

## Surprising Connections (you probably didn't know these)
- `Mimari ve Crate Sınırları` --references--> `content_brake_blocks()`  [EXTRACTED]
  AGENTS.md → crates/rastium-app/src/app/handlers.rs
- `Mimari ve Crate Sınırları` --references--> `toggle_reader_mode()`  [EXTRACTED]
  AGENTS.md → crates/rastium-app/src/app/mod.rs
- `Mimari ve Crate Sınırları` --references--> `set_tab_visibility()`  [EXTRACTED]
  AGENTS.md → crates/rastium-app/src/app/render.rs
- `Mimari ve Crate Sınırları` --references--> `apply_policy()`  [EXTRACTED]
  AGENTS.md → crates/rastium-app/src/app/tabs.rs
- `Mimari ve Crate Sınırları` --references--> `trim_background_tab()`  [EXTRACTED]
  AGENTS.md → crates/rastium-app/src/app/tabs.rs

## Import Cycles
- 2-file cycle: `crates/rastium-adblock/src/engine.rs -> crates/rastium-adblock/src/lib.rs -> crates/rastium-adblock/src/engine.rs`
- 2-file cycle: `crates/rastium-adblock/src/lib.rs -> crates/rastium-adblock/src/lists.rs -> crates/rastium-adblock/src/lib.rs`
- 2-file cycle: `crates/rastium-app/src/app/input.rs -> crates/rastium-app/src/app/mod.rs -> crates/rastium-app/src/app/input.rs`
- 2-file cycle: `crates/rastium-app/src/app/mod.rs -> crates/rastium-app/src/app/tabs.rs -> crates/rastium-app/src/app/mod.rs`
- 3-file cycle: `crates/rastium-adblock/src/engine.rs -> crates/rastium-adblock/src/lists.rs -> crates/rastium-adblock/src/lib.rs -> crates/rastium-adblock/src/engine.rs`
- 3-file cycle: `crates/rastium-app/src/app/input.rs -> crates/rastium-app/src/app/tabs.rs -> crates/rastium-app/src/app/mod.rs -> crates/rastium-app/src/app/input.rs`

## Communities (74 total, 28 thin omitted)

### Community 0 - "TabId"
Cohesion: 0.06
Nodes (35): Engine, engine_object_safe_and_suspend_frees_tab(), EngineCapabilities, EngineError, Failed, TabNotFound, Unsupported, EngineKind (+27 more)

### Community 1 - "super"
Cohesion: 0.08
Nodes (27): Result, StoreError, Io, Sqlite, UnsupportedSchema, ayni_dosya_iki_kez_acilir_yani_migrasyon_idempotent(), bellek_deposu_gecmis_ile_acilir(), cok_yeni_sema_reddedilir() (+19 more)

### Community 2 - "with"
Cohesion: 0.05
Nodes (42): name, runs-on, steps, timeout-minutes, concurrency, cancel-in-progress, group, env (+34 more)

### Community 3 - "panel.rs"
Cohesion: 0.09
Nodes (24): clear(), day_label(), download_detail(), download_icon(), download_row(), entry_row(), favicon_label(), format_size() (+16 more)

### Community 4 - "Ui"
Cohesion: 0.06
Nodes (26): clear_site_cookies(), close_find_bar(), current_shield_info(), is_shield_enabled_for_url(), open_settings(), refresh_shield_badge(), ShieldInfo, stop_find() (+18 more)

### Community 5 - "Rustium — Yol Haritası"
Cohesion: 0.15
Nodes (13): 1. Hedef, 2. İlkeler, 3. Karar kayıtları, 4. Fazlar, 5. Ölçülebilir hedefler, 6. Teknik riskler, 7. Yasal, 8. Gereksinimler (Faz 1) (+5 more)

### Community 6 - "memory.rs"
Cohesion: 0.13
Nodes (16): main(), invalid_root_is_error(), measure_tree(), measures_own_process_tree(), MemoryReport, parse_memtotal_kb(), parse_ppid(), parse_pss_kb() (+8 more)

### Community 7 - "storage.rs"
Cohesion: 0.14
Nodes (20): add_bookmark(), bookmarks(), clear_downloads(), clear_site_permissions(), get_site_zoom(), history_recent(), history_search(), is_bookmarked() (+12 more)

### Community 8 - "org.rastium.Browser.yml"
Cohesion: 0.09
Nodes (21): app-id, build-args, env, prepend-path, command, CARGO_HOME, CEF_PATH, finish-args (+13 more)

### Community 9 - "tabs.rs"
Cohesion: 0.12
Nodes (26): Mimari ve Crate Sınırları, wire_toolbar(), with_browser(), set_tab_visibility(), shrink_frame(), use_gpu_osr(), activate_tab(), apply_policy() (+18 more)

### Community 10 - "tests/engine.rs"
Cohesion: 0.13
Nodes (13): basit_kural_engeller(), gecersiz_url_engellenmez(), genel_sinif_ve_kimlik_secicileri_bulunur(), istisna_kurali_engellemez(), kaynak_turu_eslemesi_image_ile_sinirli(), kaynaksiz_istek_birinci_taraf_sayilir(), kozmetik_istisna_ve_generichide_uygulanir(), kozmetik_secici_doner() (+5 more)

### Community 12 - "lists.rs"
Cohesion: 0.14
Nodes (18): load_cached(), save_cached(), birlestirme_satir_sonlarini_tamamlar(), cache_dir(), CACHE_DIR_ENV, cache_root(), count_rules(), EASYLIST_FILE_NAME (+10 more)

### Community 13 - "with_active_browser"
Cohesion: 0.29
Nodes (5): AppState, find_in_page(), open_dev_tools(), toggle_reader_mode(), with_active_browser()

### Community 14 - "Rustium — Linux paketleme"
Cohesion: 0.25
Nodes (8): 1. Ön koşullar, 2. CEF: neden bu kadar büyük, nereden geliyor, 4. Flatpak, 5. GitHub release hattı, 6. Lisanslar (yayın öncesi zorunlu), 7. Bilinen eksikler / yapılacaklar, 8. Sorun giderme, Rustium — Linux paketleme

### Community 15 - "steps"
Cohesion: 0.13
Nodes (14): jobs, test, name, on, pull_request, push, branches, name (+6 more)

### Community 16 - "handlers.rs"
Cohesion: 0.07
Nodes (28): ACCELERATED_PAINT_SEEN, cokme_kurtarma_sayfasi_uretilir_ve_html_kacislar(), content_brake_blocks(), COSMETIC_DOM_SCAN_JS, COSMETIC_SCAN_PREFIX, CRASH_PAGE_MARKER, crash_recovery_data_url(), download_ids() (+20 more)

### Community 17 - "permissions.rs"
Cohesion: 0.10
Nodes (22): ayni_izin_ikinci_yazmada_guncellenir(), depo(), hostun_izinleri_temizlenir_ve_sayilir(), izin_silinir_ve_sonuc_bildirilir(), izin_yazilir_ve_okunur(), izinler_host_ve_ture_gore_siralanir(), kayit_yoksa_none_doner(), listeleme_hosta_gore_filtrelenir() (+14 more)

### Community 18 - "ResourceKind"
Cohesion: 0.10
Nodes (12): CosmeticPlan, DAT_MAGIC, ResourceKind, Document, Font, Image, Media, Other (+4 more)

### Community 19 - ".conn"
Cohesion: 0.08
Nodes (34): ayni_adres_ikinci_kez_eklenince_guncellenir(), Bookmark, depo(), klasor_filtresi_ve_siralama(), satir_oku(), Store, yer_imi_eklenir_ve_okunur(), yer_imi_silinir_ve_ikinci_silme_false_doner() (+26 more)

### Community 20 - "Rustium — Mimari"
Cohesion: 0.22
Nodes (9): 1. Crate grafiği, 2. Motor yüzeyi, 3. Sekme yaşam döngüsü, 4. Bellek muhasebesi, 5. CEF entegrasyonu (Faz 1/2), 6. Arayüz, 7. Veri modeli (SQLite, M5), 8. Güvenlik (+1 more)

### Community 22 - "load_cached_from"
Cohesion: 0.38
Nodes (9): load_cached_from(), save_cached_to(), save_list_to(), bos_onbellek_dizini_none_doner(), bozuk_engine_dat_listeden_yeniden_derlenir(), cok_listeli_yukleme_iki_listenin_kuralini_uygular(), GeciciDizin, onbellek_engine_dat_olusturur_ve_kullanir() (+1 more)

### Community 23 - "Rustium Hibrit Motor Mimarisi — Tasarım Belgesi"
Cohesion: 0.13
Nodes (14): 1. Problem Tanımı ve Hedefler, 2. Mimari Şema: Chrome vs Rustium Çift Katmanlı Hibrit Motoru, 3. Sıfır-Sürtünmeli 3 Kademeli Otomatik Motor Karar Algoritması, 4. Bileşen Sınırları ve Veri Modelleri, 5. Dürüst Kapsam ve Son Kullanıcı Sözleşmesi, 6. 4 Bağımsız Alt Faz ve Ölçülebilir Başarı Kriterleri, 7. Hata Yönetimi ve Doğrulama Stratejisi, Chrome'un Çoklu Süreç Maliyeti (+6 more)

### Community 24 - "Chromium'un hangi parçaları Rust'a çevrilebilir?"
Cohesion: 0.25
Nodes (7): Aday bileşenler ve gerçek durum, Chromium'un hangi parçaları Rust'a çevrilebilir?, Doğru sıra, Karar, Kısa cevap, Neden CEF ile olmaz, Soru

### Community 25 - "OSR ve Linux alt süreç notları"
Cohesion: 0.29
Nodes (7): 1. Sayfa neden görünmüyordu?, 2. Çalışan kombinasyon, 3. OSR akışı, 3 sekme (önceki ölçüm), 4 sekme (example.org, WebAssembly, CSS, Rust), 4. Ölçümler (13 Aralık 2026), OSR ve Linux alt süreç notları

### Community 26 - "privacy.rs"
Cohesion: 0.08
Nodes (45): ana_makine_adi_sadelestirilir(), benzer_genel_alan_adlari_yukseltilir(), bos_girdi_yerel_sayilir(), bos_host_reddedilir(), genel_adresler_yerel_sayilmaz(), genel_ipv4_adresi_yukseltilir(), genel_ipv6_adresi_yukseltilir(), https_upgrade_url() (+37 more)

### Community 27 - "v0.1 sürüm kontrol listesi"
Cohesion: 0.29
Nodes (6): 1. Derleme, 2. Duman testi (zorunlu), 3. Paketleme, 4. Bilinen sınırlar (README'ye yazılmalı), 5. Sürüm notu taslağı, v0.1 sürüm kontrol listesi

### Community 28 - "mod.rs"
Cohesion: 0.13
Nodes (20): apply_zoom(), init_cef(), on_window_destroy(), quit_app(), READER_MODE_JS, run(), shutdown(), zoom_active() (+12 more)

### Community 29 - "ADR-005 — CEF penceresi GTK'ya gömülemiyor"
Cohesion: 0.33
Nodes (5): ADR-005 — CEF penceresi GTK'ya gömülemiyor, Alternatif (yedek), Bulgu, Denenenler (hepsi başarısız), Karar

### Community 30 - "build-appimage.sh"
Cohesion: 0.80
Nodes (5): die(), ensure_appimagetool(), log(), build-appimage.sh script, warn()

### Community 31 - "bench-compare.sh"
Cohesion: 0.40
Nodes (4): DISPLAY, LD_LIBRARY_PATH, measure(), bench-compare.sh script

### Community 32 - "Rustium"
Cohesion: 0.25
Nodes (8): Hızlı başlangıç, Kurulum (AppImage), Kısayollar, Lisans, Mimari (kısa), Neden, Rustium, Özellikler (v0.0.4)

### Community 33 - "render.rs"
Cohesion: 0.14
Nodes (19): ACTIVE_FPS, copy_dirty_rects(), downsample_bgra(), ensure_frame_surface(), etkilesim_fps_varsayilan_altmis(), interactive_fps(), kare_kucultme_dortte_bir_olcek_verir(), kare_kucultme_sinirlari_korur() (+11 more)

### Community 36 - "rastium-app"
Cohesion: 0.40
Nodes (5): rastium-adblock, rastium-app, rastium-cli, rastium-core, rastium-store

### Community 37 - "AGENTS.md"
Cohesion: 0.22
Nodes (4): Bağlam İşaretçileri (Context Pointers), Derleme, Test ve Ölçüm, Kritik İnvariantlar ve Tuzaklar, Rustium — Ajan Rehberi

### Community 39 - "shield.rs"
Cohesion: 0.11
Nodes (38): allow_cookie(), settings(), blocked_cache(), blocked_count_for_browser(), BLOCKED_PER_BROWSER, browser_host(), BROWSER_HOSTS, browser_hosts_cache() (+30 more)

### Community 40 - "config.rs"
Cohesion: 0.09
Nodes (23): clear_all_cookies(), attach(), check(), entry(), field_label(), option_u64(), option_usize(), positive() (+15 more)

### Community 41 - "settings.rs"
Cohesion: 0.10
Nodes (30): append_profile_switches(), append_switch_value_if_absent(), apply_memory_switches(), autoplay_policy(), bos_deger_eklenen_ozelliklerle_doldurulur(), bos_degerden_bayraklar_uretilir(), build_js_flags(), DISABLED_FEATURES (+22 more)

### Community 42 - "input.rs"
Cohesion: 0.11
Nodes (18): key_event(), modifiers(), mouse_event(), MouseKind, Down, Move, Up, vk_for() (+10 more)

### Community 44 - "3. AppImage"
Cohesion: 0.33
Nodes (6): 3.1 Derleme, 3.2 Paketleme, 3.3 AppDir düzeni, 3.4 appimagetool, 3.5 Doğrulama, 3. AppImage

### Community 45 - "history.rs"
Cohesion: 0.23
Nodes (17): arama_adres_ve_unvanda_bulur(), arama_limite_uyar(), arama_yuzde_ve_alt_cizgiyi_kacislar(), depo(), farkli_adresler_ayri_satir_olarak_kaydolur(), gecmis_temizlenir_ve_sayiyi_dondurur(), HistoryEntry, kayit_tutar_ve_ayni_adres_sayaci_artirir() (+9 more)

### Community 46 - "session.rs"
Cohesion: 0.37
Nodes (9): bos_depoda_oturum_bostur(), bos_liste_oturumu_temizler(), depo(), ikinci_kayit_oturumu_bastan_yazar(), oturum_kaydedilir_ve_sirayla_geri_gelir(), satir_oku(), sekme(), Store (+1 more)

### Community 47 - "AdblockError"
Cohesion: 0.20
Nodes (8): AdblockError, Deserialization, EmptyFilterList, Io, read_all_lists(), write_easylist(), write_engine_dat(), write_list()

### Community 52 - "adblock.rs"
Cohesion: 0.23
Nodes (10): adblock_blocks(), adblock_engine(), cef_istek_turleri_adblock_turlerine_eslenir(), ensure_filters(), FILTER, filter_slot(), FILTER_SOURCES, map_resource_type() (+2 more)

### Community 57 - "get_site_permission"
Cohesion: 0.24
Nodes (7): ask_site_permission(), map_media_permissions(), medya_izin_bitmaskesi_kamera_ve_mikrofonu_ayirir(), prompt_site_permission(), saved_permission_decision(), get_site_permission(), set_site_permission()

### Community 62 - "DownloadEntry"
Cohesion: 0.29
Nodes (7): download_entry(), DownloadEntry, downloads_recent(), DownloadStatus, Cancelled, Completed, InProgress

### Community 66 - "parse_dom_tokens"
Cohesion: 0.40
Nodes (4): dom_token_gecersiz_satirlari_reddeder(), dom_token_list(), dom_token_satiri_cozulur(), parse_dom_tokens()

## Knowledge Gaps
- **46 isolated node(s):** `Completed`, `InProgress`, `Cancelled`, `Camera`, `Microphone` (+41 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 332 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **28 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `Mimari ve Crate Sınırları` connect `tabs.rs` to `handlers.rs`, `AGENTS.md`, `with_active_browser`?**
  _High betweenness centrality (0.084) - this node is a cross-community bridge._
- **What connects `Completed`, `InProgress`, `Cancelled` to the rest of the system?**
  _46 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `TabId` be split into smaller, more focused modules?**
  _Cohesion score 0.06468797564687975 - nodes in this community are weakly interconnected._
- **Why does `Rustium — Ajan Rehberi` connect `AGENTS.md` to `tabs.rs`?**
  _High betweenness centrality (0.083) - this node is a cross-community bridge._
- **Should `super` be split into smaller, more focused modules?**
  _Cohesion score 0.07585568917668825 - nodes in this community are weakly interconnected._
- **Why does `Ui` connect `Ui` to `tabs.rs`, `panel.rs`, `mod.rs`, `with_active_browser`?**
  _High betweenness centrality (0.054) - this node is a cross-community bridge._
- **Should `with` be split into smaller, more focused modules?**
  _Cohesion score 0.046511627906976744 - nodes in this community are weakly interconnected._