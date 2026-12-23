//! MoTW propagation: parsing/filtering on every platform, real ADS
//! round-trip on Windows only.

use jangmunzip_core::motw::{is_executable_path, parse_zone_id, propagate_zone};
use std::path::{Path, PathBuf};

#[test]
fn zone_parse_and_filter() {
    assert_eq!(parse_zone_id(b"[ZoneTransfer]\r\nZoneId=3\r\n"), Some(3));
    assert_eq!(
        parse_zone_id(b"[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=x\r\n"),
        Some(3)
    );
    assert!(is_executable_path(Path::new("setup.exe")));
    assert!(is_executable_path(Path::new("script.PS1")));
    assert!(!is_executable_path(Path::new("notes.txt")));
    let files = vec![PathBuf::from("a.exe"), PathBuf::from("b.txt")];
    assert_eq!(propagate_zone(3, &files), 1);
}

#[cfg(windows)]
#[test]
fn extract_propagates_zone_to_executables() {
    use jangmunzip_core::archive_ops::extract_archive;
    use jangmunzip_core::zip_ops::create_zip;
    use jangmunzip_core::ArchiveInput;

    let dir = std::env::temp_dir().join(format!("jangmunzip-motw-it-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let exe_src = dir.join("setup.exe");
    let txt_src = dir.join("readme.txt");
    std::fs::write(&exe_src, b"MZ").unwrap();
    std::fs::write(&txt_src, b"hi").unwrap();
    let zip_path = dir.join("dl.zip");
    create_zip(
        &[
            ArchiveInput::new("setup.exe", exe_src),
            ArchiveInput::new("readme.txt", txt_src),
        ],
        &zip_path,
    )
    .unwrap();
    // Simulate a browser download stamp on the archive.
    std::fs::write(
        format!("{}:Zone.Identifier", zip_path.display()),
        "[ZoneTransfer]\r\nZoneId=3\r\n",
    )
    .unwrap();
    let out = dir.join("out");
    let files = extract_archive(&zip_path, &out, None, &mut |_| true).unwrap();
    assert_eq!(files.len(), 2);
    let exe_stamp = std::fs::read(format!(
        "{}:Zone.Identifier",
        out.join("setup.exe").display()
    ))
    .unwrap();
    assert_eq!(parse_zone_id(&exe_stamp), Some(3));
    // Non-executables are not stamped.
    assert!(std::fs::read(format!(
        "{}:Zone.Identifier",
        out.join("readme.txt").display()
    ))
    .is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Cancelling (or failing) after some files were already replaced must
/// still stamp those: they stay on disk with content from the archive.
#[test]
fn cancelled_overwrite_keeps_and_stamps_replaced_files() {
    use jangmunzip_core::archive_ops::{extract_archive_with_policy, OverwritePolicy};
    use jangmunzip_core::zip_ops::create_zip;
    use jangmunzip_core::ArchiveInput;

    let dir = std::env::temp_dir().join(format!("jangmunzip-motw-partial-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let src = dir.join("src.bin");
    std::fs::write(&src, b"new").unwrap();
    let zip_path = dir.join("dl.zip");
    create_zip(
        &[
            ArchiveInput::new("first.exe", src.clone()),
            ArchiveInput::new("second.exe", src),
        ],
        &zip_path,
    )
    .unwrap();
    #[cfg(windows)]
    std::fs::write(
        format!("{}:Zone.Identifier", zip_path.display()),
        "[ZoneTransfer]\r\nZoneId=3\r\n",
    )
    .unwrap();
    std::fs::write(out.join("first.exe"), b"old").unwrap();
    std::fs::write(out.join("second.exe"), b"old").unwrap();

    // Cancel as soon as the first entry is finished.
    let result = extract_archive_with_policy(
        &zip_path,
        &out,
        None,
        None,
        OverwritePolicy::Overwrite,
        &mut |p| p.done_entries < 1,
    );
    assert!(result.is_err());
    assert_eq!(std::fs::read(out.join("first.exe")).unwrap(), b"new");
    assert_eq!(std::fs::read(out.join("second.exe")).unwrap(), b"old");
    #[cfg(windows)]
    {
        let zone = |name: &str| {
            std::fs::read(format!("{}:Zone.Identifier", out.join(name).display()))
                .ok()
                .and_then(|s| parse_zone_id(&s))
        };
        assert_eq!(zone("first.exe"), Some(3));
        assert_eq!(zone("second.exe"), None);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
