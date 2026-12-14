<div align="center">
  <img src="docs/logo.png" alt="Rustium logo" width="140" height="140">
  <h1>Rustium</h1>
  <p>
    A lightweight desktop web browser written in Rust with GTK3 and Chromium (CEF 158 windowless OSR), built for full web compatibility at a fraction of standard browser RAM usage.
  </p>
  <p>
    <strong>Latest release:</strong> <code>v0.8.0</code> &nbsp;|&nbsp;
    <strong>Platform:</strong> Linux (<code>x86_64</code> &mdash; <code>.deb</code> &amp; AppImage) &mdash; <em>Windows support coming soon</em>
  </p>
</div>

> **Platform support:** Rustium currently targets **Linux (`x86_64`)** (distributed as a native Debian/Ubuntu `.deb` package, a portable `glibc 2.35+` AppImage, or built from source — supporting Debian 12+, Ubuntu 22.04+, Linux Mint 21+, and Fedora). **Windows support is planned and coming soon.**

![Rustium browser displaying Wikipedia](docs/screenshots/wikipedia.png)

---

## Memory & Process Benchmarks

Measured on Fedora 44 (`x86_64`) against real **HTTP 200** local test pages serving HTML, JavaScript, SVG, and a `@font-face` WebFont (`WOFF2`), using `rastium-mem` (full process-tree PSS from `/proc/<pid>/smaps_rollup`, where shared memory pages are counted once).

### 1 Tab

| Browser / Profile | Processes | Total PSS | Requests Loaded | RAM Saved vs Competitor |
|---|---:|---:|---|---|
| **Mozilla Firefox 162.0** | 14 | 712.4 MB | 1 HTML, 1 WebFont | Baseline |
| **Google Chrome 159.0.8154.58** | 16 | 580.8 MB | 1 HTML, 1 WebFont | Baseline |
| **Rustium (Standard)** | 8 | **450.8 MB** | 1 HTML, 1 WebFont | **22.4% less than Chrome**, **36.7% less than Firefox** |
| **Rustium (Ultra)** | 7 | **436.2 MB** | 1 HTML, **0 WebFont** | **24.9% less than Chrome**, **38.8% less than Firefox** |

### 10 Tabs

| Browser / Profile | Processes | Total PSS | Requests Loaded | RAM Saved vs Competitor |
|---|---:|---:|---|---|
| **Mozilla Firefox 162.0** | 17 | 746.0 MB | 10 HTML, 10 WebFont | Baseline |
| **Google Chrome 159.0.8154.58** | 25 | 653.3 MB | 10 HTML, 10 WebFont | Baseline |
| **Rustium (Standard, `MAX_LIVE=2`) — Live** | 10 | 579.6 MB | 10 pages | 11.3% less than Chrome, 22.3% less than Firefox |
| **Rustium (Standard, `MAX_LIVE=2`) — Suspended** | 5 | **489.3 MB** | 10 pages | **25.1% less than Chrome**, **34.4% less than Firefox** |
| **Rustium (Ultra) — Live** | 7 | 506.3 MB | 10 pages | 22.5% less than Chrome, 32.1% less than Firefox |
| **Rustium (Ultra) — Suspended** | 4 | **481.0 MB** | 10 pages (**0 WebFont**) | **26.4% less than Chrome**, **35.5% less than Firefox** |

*Ultra profile enables `in_process_gpu` plus remote WebFont and third-party media content brakes. Benchmark measurements above were captured on v0.6.3; v0.8.0 preserves the same memory optimizations alongside Debian packaging, built-in DoH DNS, proxy/VPN tunneling, and UI polish.*

---

## Why Rustium Uses Less RAM

1. **Tab Suspension & PSS Memory Budget:** Inactive tabs tear down their underlying Chromium browser instance once idle (`suspend_idle_secs`, `suspend_max_live`) or when total process-tree PSS exceeds `memory_budget_mb`, while keeping a 1/4-scale preview frame and restoring scroll position on return.
2. **Built-in Ad & Tracker Blocking (`adblock-rust`):** Combines EasyList and EasyPrivacy with zero-copy FlatBuffers `engine.dat` caching, cosmetic `##` DOM hiding, and per-site toggles via Rustium Shield.
3. **Zero Bloat & Content Brakes:** No Google background sync, store, or speculative preloading (`Prerender2`, `BackForwardCache`, and `SpareRenderer` disabled; V8 `--optimize-for-size` and background heap/memory pressure trimming). Optional content brakes block autoplay, remote WebFonts, and third-party media streams.

---

## Features (v0.8.0)

- **Built-in Encrypted DNS (DoH) & VPN / Proxy Tunnel:** Live switching via `RequestContext::set_preference` (no restart required) for **Cloudflare**, **Quad9**, **AdGuard DNS**, or custom HTTPS DoH endpoints, plus **Tor (`socks5://127.0.0.1:9050`)**, direct mode, system proxy, or custom proxy/VPN tunnels with bypass lists.
- **Custom Filter Rules, Element Zapper & Live Updater:** Click **Hide element on page** inside Rustium Shield to visually pick and hide annoying page elements (saved as `<host>##<selector>` in `custom-rules.txt`), edit rules directly in Settings, and update EasyList/EasyPrivacy on demand.
- **Anti-Fingerprinting & Global Privacy Control:** Sends `Sec-GPC: 1` and `DNT: 1` headers and sets `navigator.globalPrivacyControl` / `navigator.doNotTrack` when Rustium Shield is active.
- **Full Cursor Sync & 5-Tab Dark Settings UI:** Proper CEF OSR web cursor feedback (`pointer`, `text`, `grab`, `wait`, resize handles), GTK pointer cursors across all clickable controls, a fixed Shield badge/popover, and a 5-category dark Settings dialog (`General`, `Shield & Privacy`, `Network`, `Content & Media`, `Memory & Performance`).
- **Zero-Copy Cairo OSR & DMA-BUF Path:** Per-tab reusable `cairo::ImageSurface` with dirty-rect blitting (no per-redraw buffer cloning), Linux linear DMA-BUF handling in `on_accelerated_paint`, and adaptive FPS (`60 fps` during interaction, `3 fps` idle, `1 fps` background).
- **Site Permission Manager & Cookie Control:** SQLite-backed permissions (`camera`, `microphone`, `geolocation`, `notifications`, `clipboard`) with interactive GTK prompts, remember-per-site persistence, per-site permission reset in Rustium Shield, and one-click per-site or global cookie clearing.
- **Rustium Shield & Privacy Hardening:**
  - Network and cosmetic (`##`) ad/tracker filtering with per-tab blocked counters.
  - Automatic HTTPS-First upgrades with local/private network exemptions and HTTP fallback on errors.
  - URL tracking parameter stripping (`utm_*`, `fbclid`, `gclid`, etc.), third-party cookie blocking, and WebRTC local IP leak protection.
- **Content Brakes & Reader Mode (`F9`):** Disable autoplay, remote WebFonts, and third-party media streams; press `F9` to switch into a clean dark reader overlay that pauses page audio/video.
- **Ultra Low-RAM Profile:** Settings checkboxes and env overrides for `in_process_gpu` (`RASTIUM_IN_PROCESS_GPU=1`), `process_per_site` (`RASTIUM_PROCESS_PER_SITE=1`), V8 heap limit (`RASTIUM_V8_MAX_MB`), and renderer process limits.
- **Desktop Browser Essentials:** Tab pinning/muting/sleeping, session restore, find-in-page (`Ctrl+F`), per-site zoom persistence, download manager, right-click context menu, DevTools (`F12`), and SQLite (`WAL`) history, bookmarks, downloads, and preferences.

---

## Architecture

```text
crates/
├── rastium-core    # Engine-agnostic core: Engine trait, TabManager, SuspendPolicy,
│                   # /proc PSS measurement, Settings, HTTPS-First, URL privacy cleaning
├── rastium-store   # SQLite (WAL, forward migrations v1..v4): history, bookmarks,
│                   # session, downloads, site_prefs, site_permissions
├── rastium-adblock # adblock-rust wrapper: multi-list compilation, FlatBuffers engine.dat
│                   # cache, ResourceKind mapping, cosmetic CSS & DOM selector matching
├── rastium-cli     # rastium-mem: process-tree PSS inspection CLI
└── rastium-app     # GTK3 desktop shell, zero-copy CEF 158 OSR renderer & rastium_helper
```

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+T` | Open new tab |
| `Ctrl+W` | Close active tab |
| `Ctrl+Shift+T` | Reopen last closed tab |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| `Ctrl+L` | Focus address bar |
| `Ctrl+R` / `F5` | Reload active tab |
| `Alt+Left` / `Alt+Right` | Back / forward |
| `Ctrl+D` | Bookmark current page |
| `Ctrl+F` | Find in page (`Escape` closes) |
| `Ctrl+H` | History side panel |
| `Ctrl+Shift+O` | Bookmarks side panel |
| `Ctrl+J` | Downloads side panel |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset |
| `Ctrl+,` | Open settings dialog |
| `F9` | Toggle Reader Mode |
| `F12` / `Ctrl+Shift+I` | Open DevTools |

---

## Installation (Linux)

### Debian / Ubuntu / Linux Mint (`.deb` package)

Built inside an Ubuntu 22.04 (`glibc 2.35`) environment for **Debian 12+**, **Ubuntu 22.04+**, **Linux Mint 21+**, and **Pop!_OS 22.04+**.

Download `rustium_0.8.0_amd64.deb` (and `SHA256SUMS`) from the [GitHub Releases](https://github.com/shenzy2023-bit/rustium/releases) page:

```sh
sha256sum -c --ignore-missing SHA256SUMS
sudo apt update
sudo apt install ./rustium_0.8.0_amd64.deb
```

Launch from your application menu (**Rustium**) or via `rustium` / `rastium` in the terminal.

### Portable Linux AppImage (`x86_64`)

Works across **Debian 12+**, **Ubuntu 22.04+**, **Fedora**, **Arch**, and most modern Linux distributions (`glibc >= 2.34`):

```sh
sha256sum -c --ignore-missing SHA256SUMS
chmod +x Rustium-0.8.0-x86_64.AppImage
./Rustium-0.8.0-x86_64.AppImage
```

If FUSE is unavailable on your system:

```sh
./Rustium-0.8.0-x86_64.AppImage --appimage-extract-and-run
```

---

## Building from Source (Linux)

### Core workspace tests (no CEF download needed)

```sh
cargo test
cargo run -p rastium-cli --bin rastium-mem -- --self
cargo run -p rastium-cli --bin rastium-mem -- <pid>
```

### Full browser build, `.deb`, and AppImage packaging

Requires Rust stable (`2024` edition) and Linux development headers for GTK3, NSS, ALSA, X11/XCB, xkbcommon, GBM, OpenGL/Mesa, and DRM (see [docs/PACKAGING.md](docs/PACKAGING.md) for distro package lists).

Set `CEF_PATH` to a persistent directory so Chromium/CEF is downloaded once and cached:

```sh
export CEF_PATH="$HOME/.cache/rastium-cef"
CARGO_BUILD_JOBS=2 cargo build --release --locked -p rastium-app -p rastium-cli
RASTIUM_VERSION=0.8.0 packaging/linux/build-appimage.sh --strip-cef
RASTIUM_VERSION=0.8.0 packaging/linux/build-deb.sh --strip-cef   # on Debian/Ubuntu with dpkg-dev
```

Or build both `.deb` and universal `glibc 2.35` AppImage from any Linux host using `podman` or `docker`:

```sh
RASTIUM_VERSION=0.8.0 packaging/linux/build-debian-container.sh
```

The packaged files are written to `dist/rustium_0.8.0_amd64.deb` and `dist/Rustium-0.8.0-x86_64.AppImage`.

---

## Platform Roadmap

- **Linux (`x86_64`)**: Supported now via native `.deb` (Debian 12+, Ubuntu 22.04+, Mint 21+), universal AppImage, and source builds.
- **Windows (`x86_64`)**: Coming soon.

---

## License

Licensed under the MIT License ([LICENSE](LICENSE)). Redistributed AppImage packages bundle Chromium / CEF third-party BSD-3-Clause notices and `CREDITS.html` inside `LICENSES/` (`LICENSES/CEF-BSD-3-Clause.txt`, `LICENSES/Chromium-BSD-3-Clause.txt`).
