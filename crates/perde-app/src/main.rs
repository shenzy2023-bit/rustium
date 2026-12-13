//! Perde — Chromium (CEF) tabanlı, Rust ile yazılmış tarayıcı.
//!
//! Kabuk GTK3 ile çizilir (Chrome'a benzeyen sekme çubuğu + adres çubuğu),
//! sayfa içeriği CEF'in X11 çocuk penceresidir.

mod app;
mod ui;

fn main() {
    // CEF, Linux'ta gömülü çocuk pencere için X11 kullanmak zorunda. Oturum
    // Wayland olsa bile XWayland üzerinden çalışırız; switch'i CEF yalnızca
    // komut satırından okuduğu için kendimizi bir kez yeniden başlatırız.
    let has_switch = std::env::args().any(|a| a == "--ozone-platform=x11");
    if !has_switch && std::env::var_os("PERDE_REEXEC").is_none() {
        if let Ok(exe) = std::env::current_exe() {
            // --no-zygote: SELinux/namespace kısıtlı sistemlerde CEF'in zygote
            // fork'u renderer süreçlerini engelliyor; doğrudan spawn gerekiyor.
            let status = std::process::Command::new(exe)
                .args(std::env::args().skip(1))
                .args(["--ozone-platform=x11", "--no-zygote", "--use-alloy-style"])
                .env("PERDE_REEXEC", "1")
                .status();
            std::process::exit(status.ok().and_then(|s| s.code()).unwrap_or(1));
        }
    }

    app::run();
}
