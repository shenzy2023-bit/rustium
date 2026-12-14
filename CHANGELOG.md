# Changelog

All notable changes to Rustium are documented in this file.

## [0.8.0] - 2026-12-14

### Added
- **Debian & Universal Linux Packaging:**
  - Added `packaging/linux/build-deb.sh` producing `rustium_<version>_amd64.deb` with `t64`-compatible Debian 12+ / Ubuntu 22.04+ / Mint dependencies, desktop integration, icons, and `/usr/bin/rustium` + `/usr/bin/rastium` entrypoints.
  - Added `packaging/linux/build-debian-container.sh` to compile inside Ubuntu 22.04 (`glibc 2.35`, verified `<= GLIBC_2.34` binary symbols) and output both `.deb` and portable `.AppImage`.
  - Updated `.github/workflows/release.yml` to build on `ubuntu-22.04` and publish both `.deb` and `.AppImage` assets.
  - Updated `CEF_PATH` discovery in `build-deb.sh` and `build-appimage.sh` to use pre-cached `CEF_PATH` trees directly.
- **Built-in Encrypted DNS (DoH) & VPN / Proxy Tunnel:**
  - Added `rastium_core::network` (`resolve_doh_template`, `resolve_proxy_config`) supporting System DNS, Cloudflare, Quad9, AdGuard DNS, and custom HTTPS DoH templates, plus System Proxy, Direct, Tor (`socks5://127.0.0.1:9050`), and custom Proxy/VPN servers with bypass lists.
  - Applied network preferences live via CEF `RequestContext::set_preference` without requiring a restart.
- **Custom Adblock Rules, Element Zapper & Live Updater:**
  - Added `custom-rules.txt` persistence and cache invalidation in `rastium-adblock`, live in-app filter updating via Settings, and an interactive **Element Zapper** (`__RUSTIUM_ZAP__`) launched from Rustium Shield.
- **Anti-Fingerprinting & Global Privacy Control:** Sends `Sec-GPC: 1` and `DNT: 1` headers and sets `navigator.globalPrivacyControl` / `navigator.doNotTrack` when Rustium Shield is enabled.
- **UI Redesign & Cursor Fixes:**
  - Wired CEF `DisplayHandler::on_cursor_change` to GDK cursors (`pointer`, `text`, `wait`, `grab`, resize handles) and added GTK pointer cursors across all clickable toolbar, tab, menu, Shield, sidebar, and settings controls.
  - Fixed Shield button CSS specificity, zero-count badge visibility/centering, per-tab blocked counter synchronization on tab switch, and `gtk::Switch` toggle state handling.
  - Redesigned the Settings dialog into a 5-category dark sidebar layout (`General`, `Shield & Privacy`, `Network`, `Content & Media`, `Memory & Performance`) with custom filter editor and dark GTK3 CSS styling.

### Changed
- Bumped workspace version from `0.7.0` to `0.8.0`.

## [0.7.0] - 2026-12-13

### Added
- **Branding & Logo:** Embedded the new custom Rustium logo across the GTK main window icon, default application dialog icons, About dialog, embedded New Tab page (`logo.png` + favicon), SVG icon wrapper, desktop entry, and AppImage `.DirIcon` / `docs/logo.png`.
- **Site Permission Manager:**
  - Upgraded SQLite schema to `v4` (`site_permissions` table indexed by host).
  - Implemented `PermissionKind` (`Camera`, `Microphone`, `Geolocation`, `Notifications`, `Clipboard`) and `PermissionDecision` (`Allow`, `Deny`) in `rastium-store`.
  - Implemented CEF `PermissionHandler` (`on_show_permission_prompt` and `on_request_media_access_permission`) with a GTK confirmation dialog and remember-per-site persistence.
  - Added saved site permissions summary and one-click permission reset inside Rustium Shield.
- **Cookie Control:** Added per-site cookie clearing in Rustium Shield and global cookie store clearing in Settings.
- **Zero-Copy Cairo OSR & DMA-BUF Path:**
  - Replaced per-redraw `Vec<u8>` buffer cloning in `draw_tab` with a persistent per-tab `cairo::ImageSurface`.
  - Added dirty-rectangle blitting (`copy_dirty_rects`) in `update_frame_cpu` when frame dimensions remain unchanged.
  - Implemented Linux linear DMA-BUF mapping (`update_frame_dmabuf`) inside `on_accelerated_paint` with automatic fallback to CPU OSR.
  - Raised interactive rendering boost from 30 fps to **60 fps** (configurable via `RASTIUM_FPS`, idle `3 fps`, background `1 fps`).
- **Content Brakes & Reader Mode (`F9`) (`v0.6.3` work included in `v0.7.0`):**
  - Added `block_autoplay` (`--autoplay-policy=document-user-activation-required`), `block_remote_fonts` (`RASTIUM_BLOCK_FONTS=1`), and `block_third_party_media` (`RASTIUM_BLOCK_MEDIA=1`).
  - Added Reader Mode via `F9` or the main menu (`toggle_reader_mode`), pausing page media and rendering a dark reading overlay.
- **Process & Buffer Optimizations (`v0.6.2` work included in `v0.7.0`):**
  - Replaced Unix self-reexec child spawning with `CommandExt::exec()` so no idle parent process lingers.
  - Added immediate `was_hidden` + 1/4-scale `shrink_frame` buffer reduction on tab switches.
  - Added Ultra low-RAM settings: `in_process_gpu` (`RASTIUM_IN_PROCESS_GPU=1`) and `process_per_site` (`RASTIUM_PROCESS_PER_SITE=1`).
- **Privacy Hardening & Browser UI (`v0.5`–`v0.6.1` work included in `v0.7.0`):**
  - Rustium Shield popover with per-site adblock toggle and live per-tab/session blocked counters.
  - EasyPrivacy integration alongside EasyList and FlatBuffers `engine.dat` zero-copy cache, plus cosmetic `##` DOM hiding.
  - Automatic HTTPS-First upgrade with local/private exception handling and HTTP fallback.
  - URL tracking parameter stripping, third-party cookie blocking (`CookieAccessFilter`), WebRTC IP protection, and renderer crash recovery page.
  - Settings dialog, Find-in-Page (`Ctrl+F`), CEF Context Menu, OSR DevTools (`F12`), per-site zoom (`Ctrl++`/`-`/`0`), and SQLite-backed Downloads panel (`Ctrl+J`).
- **English GitHub Documentation:** Rewrote `README.md` and `CHANGELOG.md` in English with verified Chrome 159 vs. Firefox 162 vs. Rustium benchmarks and Linux-only / upcoming Windows support notice.

### Changed
- Bumped workspace version from `0.0.4` to `0.7.0`.

## [0.0.4] - 2026-12-13

### Added
- Initial GTK3 + CEF 158 windowless OSR browser shell, tab suspension, `/proc` PSS memory budget, EasyList adblocking, SQLite WAL storage (`history`, `bookmarks`, `session`), and Linux AppImage/Flatpak packaging scripts.
