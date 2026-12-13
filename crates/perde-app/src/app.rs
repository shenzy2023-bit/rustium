//! CEF yaşam döngüsü: başlatma, tarayıcı oluşturma, kapanış.
//!
//! Faz 1 kapsamı bilinçli olarak küçük: tek pencere, tek tarayıcı. Sekme
//! yöneticisi (Perde'nin `TabManager`'ı) Faz 2'de buraya bağlanacak; o zaman
//! her sekme kendi `CefBrowser`'ı olacak ve askıya alma = tarayıcıyı kapatma.

use cef::*;

/// Linux/macOS'ta libcef çalışma anında yüklenir; API sürümü burada sabitlenir.
pub fn load_cef() {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
}

pub fn run_main(main_args: &MainArgs, cmd_line: &CommandLine, sandbox_info: *mut u8) {
    let is_browser_process = cmd_line.has_switch(Some(&CefString::from("type"))) != 1;

    let ret = execute_process(Some(main_args), None, sandbox_info);
    if is_browser_process {
        assert_eq!(ret, -1, "tarayıcı süreci başlatılamadı");
    } else {
        // Alt süreç (renderer/gpu/utility) burada biter; CEF başlatılmaz.
        assert!(ret >= 0, "alt süreç çalıştırılamadı");
        return;
    }

    // CEF'in kendi önbellek/log dizinleri: kullanıcı profilini kirletmemek ve
    // "process singleton" uyarısını önlemek için açıkça verilir.
    let cache_root = std::env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        })
        .join("perde");
    let _ = std::fs::create_dir_all(&cache_root);
    let cache_path = cache_root.to_string_lossy().to_string();
    let log_path = cache_root.join("cef.log").to_string_lossy().to_string();

    let mut app = PerdeApp::new();
    let settings = Settings {
        no_sandbox: !cfg!(feature = "sandbox") as _,
        log_severity: LogSeverity::INFO,
        root_cache_path: CefString::from(cache_path.as_str()),
        cache_path: CefString::from(cache_path.as_str()),
        log_file: CefString::from(log_path.as_str()),
        ..Default::default()
    };

    assert_eq!(
        initialize(Some(main_args), Some(&settings), Some(&mut app), sandbox_info),
        1,
        "CEF başlatılamadı"
    );

    run_message_loop();
    shutdown();
}

wrap_app! {
    pub struct PerdeApp;

    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(PerdeBrowserProcessHandler::new())
        }
    }
}

wrap_browser_process_handler! {
    struct PerdeBrowserProcessHandler;

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            debug_assert_ne!(currently_on(ThreadId::UI), 0);

            let command_line = command_line_get_global().expect("komut satırı yok");

            // --url=... verilmişse onu, yoksa yerel karşılama sayfasını aç.
            let url = CefString::from(&command_line.switch_value(Some(&CefString::from("url"))))
                .to_string();
            let url = if url.is_empty() { "about:blank".to_owned() } else { url };

            let mut client = PerdeClient::new();
            let window_info = WindowInfo {
                runtime_style: RuntimeStyle::ALLOY,
                ..Default::default()
            };
            let settings = BrowserSettings::default();

            browser_host_create_browser(
                Some(&window_info),
                Some(&mut client),
                Some(&CefString::from(url.as_str())),
                Some(&settings),
                None,
                None,
            );
        }
    }
}

wrap_client! {
    struct PerdeClient;

    impl Client {
        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(PerdeLifeSpanHandler::new())
        }
    }
}

wrap_life_span_handler! {
    struct PerdeLifeSpanHandler;

    impl LifeSpanHandler {
        /// 0 döndür: pencereyi işletim sistemi kapatsın (CEF varsayılanı).
        fn do_close(&self, _browser: Option<&mut Browser>) -> i32 {
            0
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            debug_assert_ne!(currently_on(ThreadId::UI), 0);
            // Faz 1: tek pencere kapandıysa uygulamadan çık.
            quit_message_loop();
        }
    }
}
