#![no_main]
//! Fuzz RAR listing + bounded extraction through the formats API.
//! Both are file-based, so each input is written to a fixed temp path
//! (libFuzzer runs one process per target). Extraction uses tight
//! limits and a scratch dir wiped per iteration so a crafted input
//! cannot fill the disk.
use libfuzzer_sys::fuzz_target;
use std::sync::OnceLock;

fn scratch() -> &'static std::path::PathBuf {
    static DIR: OnceLock<std::path::PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        std::env::temp_dir().join(format!("jangmunzip-fuzz-rar-{}", std::process::id()))
    })
}

fuzz_target!(|data: &[u8]| {
    let dir = scratch();
    let _ = std::fs::remove_dir_all(dir);
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let path = dir.join("input.rar");
    if std::fs::write(&path, data).is_err() {
        return;
    }
    let limits = jangmunzip_formats::Limits {
        max_total_bytes: 16 * 1024 * 1024,
        max_entry_bytes: 16 * 1024 * 1024,
        max_ratio: 1000,
        max_entries: 1024,
    };
    let _ = jangmunzip_formats::list_rar(&path, &limits);
    let dest = dir.join("out");
    let _ = jangmunzip_formats::extract_rar(&path, &dest, None, &limits);
    let _ = jangmunzip_formats::extract_rar(&path, &dest, Some(b"fuzz"), &limits);
    let _ = std::fs::remove_dir_all(dir);
});
