//! CEF alt süreçleri (renderer, gpu, utility) bu ikili ile çalışır.
//!
//! Tarayıcı süreci `--type=...` argümanıyla bu dosyayı başlatır; CEF'in
//! `execute_process` çağrısı ilgili alt süreci kurar. Bu ikili olmadan
//! Chromium çok süreçli çalışamaz.

use cef::args::Args;
use cef::*;

fn main() {
    let args = Args::new();
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);

    execute_process(
        Some(args.as_main_args()),
        None::<&mut App>,
        std::ptr::null_mut(),
    );
}
