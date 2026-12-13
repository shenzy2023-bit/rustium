//! Rastium — Chromium (CEF) tabanlı, Rust ile yazılmış tarayıcı.
//!
//! Kabuk GTK3 ile çizilir (Chrome'a benzeyen sekme çubuğu + adres çubuğu),
//! sayfa içeriği CEF'in X11 çocuk penceresidir.

mod app;
mod panel;
mod settings_dialog;
mod ui;

fn main() {
    // CEF, Linux'ta gömülü çocuk pencere için X11 kullanmak zorunda. Oturum
    // Wayland olsa bile XWayland üzerinden çalışırız; switch'i CEF yalnızca
    // komut satırından okuduğu için kendimizi bir kez yeniden başlatırız.
    let has_switch = std::env::args().any(|a| a == "--ozone-platform=x11");
    if !has_switch
        && std::env::var_os("RASTIUM_REEXEC").is_none()
        && let Ok(exe) = std::env::current_exe()
    {
        // --no-zygote: SELinux/namespace kısıtlı sistemlerde CEF'in zygote
        // fork'u renderer süreçlerini engelliyor; doğrudan spawn gerekiyor.
        let mut cmd = std::process::Command::new(exe);
        cmd.args(std::env::args().skip(1))
            .args(["--ozone-platform=x11", "--no-zygote", "--use-alloy-style"])
            .env("RASTIUM_REEXEC", "1");
        // glibc, süreç başına malloc arena sayısını çekirdek sayısına göre
        // açar; tarayıcı ve tüm CEF alt süreçlerinde bunu 2 ile sınırlayarak
        // sanal bellek şişmesini engelleriz. Kullanıcı değeri ezilmez.
        if std::env::var_os("MALLOC_ARENA_MAX").is_none() {
            cmd.env("MALLOC_ARENA_MAX", "2");
        }

        // Unix'te cmd.status() kullanmak, yeni tarayıcı sürecini çocuk olarak
        // spawn edip bu süreci de canlı (uykuda) bırakır; RAM ölçümünde
        // ~22-24 MB'lik hayalet bir üst süreç olarak görünür. exec ile mevcut
        // süreç imgesini execve(2) üzerinden yerinde değiştiririz, böylece
        // geriye hiçbir ebeveyn süreç kalmaz.
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;

            // exec yalnızca hata durumunda döner; döndüyse yeniden başlatma
            // başarısız olmuştur.
            let hata = cmd.exec();
            eprintln!("Rastium yeniden başlatılamadı: {hata}");
            std::process::exit(1);
        }

        // Unix dışında süreç imgesini değiştirmenin taşınabilir bir yolu
        // yok; eski davranışı (çocuk süreç + ebeveynin çıkışı) koruruz.
        #[cfg(not(unix))]
        {
            let status = cmd.status();
            std::process::exit(status.ok().and_then(|s| s.code()).unwrap_or(1));
        }
    }

    app::run();
}
