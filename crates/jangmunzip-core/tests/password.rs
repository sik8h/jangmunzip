//! Password flow through the unified archive_ops API, using the
//! EggDotNet AES-256 fixture (MIT) from the alz-egg crate.

use jangmunzip_core::archive_ops::{
    extract_archive, extract_archive_with_password, list_archive, smart_extract,
    smart_extract_with_password, verify_password,
};
use jangmunzip_core::Error;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

/// Unique suffix per call: parallel tests in one process must never
/// share a fixture/output path, or one test truncating the file while
/// another reads it yields "truncated archive at 0" (CI #9, Windows).
fn unique() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

fn fixture() -> PathBuf {
    // Small fixtures are committed as base64 under fixtures/small/ and
    // are NOT downloaded by fetch-fixtures.sh, so materialize the file
    // from the base64 copy (same approach as alz-egg/tests/fixtures.rs).
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let downloaded = manifest.join("../jangmunzip-alz-egg/tests/fixtures/lorem_long_aes256.egg");
    if downloaded.exists() {
        return downloaded;
    }
    let b64 = manifest.join("../../fixtures/small/lorem_long_aes256.egg.b64");
    let text = std::fs::read_to_string(&b64)
        .unwrap_or_else(|e| panic!("fixture base64 {}: {e}", b64.display()));
    let dir = std::env::temp_dir().join(format!(
        "jangmunzip-pw-fixture-{}-{}",
        std::process::id(),
        unique()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("lorem_long_aes256.egg");
    std::fs::write(&out, base64_decode(&text)).unwrap();
    out
}

fn base64_decode(text: &str) -> Vec<u8> {
    fn val(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits = 0;
    for &c in text.as_bytes() {
        if c == b'=' {
            break;
        }
        let Some(v) = val(c) else { continue };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "jangmunzip-pw-{tag}-{}-{}",
        std::process::id(),
        unique()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn encrypted_egg_password_flow() {
    let src = fixture();
    let listing = list_archive(&src).unwrap();
    assert!(listing.encrypted, "fixture must list as encrypted");

    // No password: typed prompt signal, nothing written.
    let dest = temp_dir("none");
    let err = extract_archive(&src, &dest, None, &mut |_| true).unwrap_err();
    assert!(matches!(err, Error::PasswordRequired), "{err:?}");
    assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 0);

    // Wrong password: typed error + verify rejects.
    assert!(matches!(
        verify_password(&src, "wrong-password"),
        Err(Error::WrongPassword)
    ));
    let dest = temp_dir("wrong");
    let err =
        extract_archive_with_password(&src, &dest, None, Some("wrong-password"), &mut |_| true)
            .unwrap_err();
    assert!(matches!(err, Error::WrongPassword), "{err:?}");

    // Correct password: verify passes and extraction writes the entry.
    assert!(verify_password(&src, "password12345!").unwrap());
    let dest = temp_dir("ok");
    let files =
        extract_archive_with_password(&src, &dest, None, Some("password12345!"), &mut |_| true)
            .unwrap();
    assert_eq!(files.len(), listing.entries.len());
    for f in &files {
        assert!(f.exists(), "{}", f.display());
    }
}

#[test]
fn smart_extract_password_gate() {
    // Copy the fixture into a scratch folder so smart-extract's
    // destination planning runs there.
    let dir = temp_dir("smart");
    let src = dir.join("lorem_long_aes256.egg");
    std::fs::copy(fixture(), &src).unwrap();

    let err = smart_extract(&src, &mut |_| true).unwrap_err();
    assert!(matches!(err, Error::PasswordRequired), "{err:?}");

    let (_dest, files, _warnings) =
        smart_extract_with_password(&src, Some("password12345!"), &mut |_| true).unwrap();
    assert!(!files.is_empty());
    for f in &files {
        assert!(f.exists(), "{}", f.display());
    }
}

/// WinZip AES fixture (method 99): AES-128 `aes128.txt`, AES-256
/// `폴더/aes256.txt`, plus one plain entry. Password `jangmunzip-aes`.
/// Generated with the zip crate's writer (MIT); see fixtures/README.md.
fn aes_zip_fixture() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let b64 = manifest.join("../../fixtures/small/aes_zip.zip.b64");
    let text = std::fs::read_to_string(&b64)
        .unwrap_or_else(|e| panic!("fixture base64 {}: {e}", b64.display()));
    let dir = std::env::temp_dir().join(format!(
        "jangmunzip-aes-zip-fixture-{}-{}",
        std::process::id(),
        unique()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("aes_zip.zip");
    std::fs::write(&out, base64_decode(&text)).unwrap();
    out
}

#[test]
fn encrypted_zip_aes_password_flow() {
    let src = aes_zip_fixture();
    let listing = list_archive(&src).unwrap();
    assert!(listing.encrypted, "AES zip must list as encrypted");
    assert_eq!(listing.entries.len(), 3);

    // No password: typed prompt signal, nothing written.
    let dest = temp_dir("zip-aes-none");
    let err = extract_archive(&src, &dest, None, &mut |_| true).unwrap_err();
    assert!(matches!(err, Error::PasswordRequired), "{err:?}");
    assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 0);

    // Wrong password: typed error from both verify and extract,
    // and no partial output survives.
    assert!(matches!(
        verify_password(&src, "wrong-password"),
        Err(Error::WrongPassword)
    ));
    let dest = temp_dir("zip-aes-wrong");
    let err =
        extract_archive_with_password(&src, &dest, None, Some("wrong-password"), &mut |_| true)
            .unwrap_err();
    assert!(matches!(err, Error::WrongPassword), "{err:?}");
    assert_eq!(std::fs::read_dir(&dest).unwrap().count(), 0);

    // Correct password: AES-128, AES-256 (Korean path) and the plain
    // entry all extract with exact contents.
    assert!(verify_password(&src, "jangmunzip-aes").unwrap());
    let dest = temp_dir("zip-aes-ok");
    let files =
        extract_archive_with_password(&src, &dest, None, Some("jangmunzip-aes"), &mut |_| true)
            .unwrap();
    assert_eq!(files.len(), 3);
    assert_eq!(
        std::fs::read_to_string(dest.join("aes128.txt")).unwrap(),
        "AES-128 본문\n".repeat(50)
    );
    assert_eq!(
        std::fs::read_to_string(dest.join("폴더/aes256.txt")).unwrap(),
        "AES-256 본문, 한글 파일명\n".repeat(50)
    );
    assert_eq!(
        std::fs::read_to_string(dest.join("plain.txt")).unwrap(),
        "plain entry\n"
    );
}
