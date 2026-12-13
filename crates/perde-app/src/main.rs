//! Perde tarayıcı — CEF (Chromium) tabanlı kabuk.
//!
//! Faz 1: tek pencere, tek tarayıcı, adres çubuğu olmadan URL ile açılış.
//! Sekmeler ve arayüz sonraki fazlarda.

mod app;

fn main() -> Result<(), &'static str> {
    let _library = app::load_cef();

    let args = cef::args::Args::new();
    let Some(cmd_line) = args.as_cmd_line() else {
        return Err("komut satırı okunamadı");
    };

    app::run_main(args.as_main_args(), &cmd_line, std::ptr::null_mut());
    Ok(())
}
