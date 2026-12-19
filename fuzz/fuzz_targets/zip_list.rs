#![no_main]
//! Fuzz ZIP listing through the core API (duplicate scan + raw metadata
//! listing + filename recovery). Listing is file-based, so each input is
//! written to a fixed temp path (libFuzzer runs one process per target).
use libfuzzer_sys::fuzz_target;
use std::sync::OnceLock;

fn temp_path() -> &'static std::path::PathBuf {
    static PATH: OnceLock<std::path::PathBuf> = OnceLock::new();
    PATH.get_or_init(|| {
        std::env::temp_dir().join(format!("jangmunzip-fuzz-{}.zip", std::process::id()))
    })
}

fuzz_target!(|data: &[u8]| {
    let path = temp_path();
    if std::fs::write(path, data).is_err() {
        return;
    }
    let _ = jangmunzip_core::check_zip_duplicates(path);
    let _ = jangmunzip_core::archive_ops::list_archive(path);
});
