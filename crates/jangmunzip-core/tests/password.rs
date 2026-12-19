//! Password flow through the unified archive_ops API, using the
//! EggDotNet AES-256 fixture (MIT) from the alz-egg crate.

use jangmunzip_core::archive_ops::{
    extract_archive, extract_archive_with_password, list_archive, smart_extract,
    smart_extract_with_password, verify_password,
};
use jangmunzip_core::Error;
use std::path::PathBuf;

fn fixture() -> PathBuf {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    p.push("../jangmunzip-alz-egg/tests/fixtures/lorem_long_aes256.egg");
    p
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "jangmunzip-pw-{tag}-{}",
        std::process::id()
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
