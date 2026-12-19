//! Overwrite policy: refuse (default) / overwrite / skip, plus
//! conflict pre-scan used by the app dialog.

use jangmunzip_core::archive_ops::{
    collect_inputs, create_archive, extract_archive, extract_archive_with_policy, find_conflicts,
    CreateFormat, OverwritePolicy,
};
use std::path::PathBuf;

fn fixture() -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "jangmunzip-overwrite-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("a.txt"), b"new-a").unwrap();
    std::fs::write(src.join("b.txt"), b"new-b").unwrap();
    let zip = dir.join("test.zip");
    let inputs = collect_inputs(&src).unwrap();
    create_archive(&inputs, &zip, CreateFormat::Zip, 1, &mut |_| true).unwrap();
    (dir, zip)
}

fn dest_with_existing(dir: &std::path::Path) -> PathBuf {
    let dest = dir.join("dest");
    std::fs::create_dir_all(dest.join("src")).unwrap();
    std::fs::write(dest.join("src/a.txt"), b"old-a").unwrap();
    dest
}

#[test]
fn conflicts_prescan_and_refuse_default() {
    let (dir, zip) = fixture();
    let dest = dest_with_existing(&dir);
    let conflicts = find_conflicts(&zip, &dest, None).unwrap();
    assert_eq!(conflicts, vec!["src/a.txt".to_string()]);
    // Default refuses and preserves the existing file.
    assert!(extract_archive(&zip, &dest, None, &mut |_| true).is_err());
    assert_eq!(std::fs::read(dest.join("src/a.txt")).unwrap(), b"old-a");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn overwrite_replaces_existing() {
    let (dir, zip) = fixture();
    let dest = dest_with_existing(&dir);
    let files = extract_archive_with_policy(
        &zip,
        &dest,
        None,
        None,
        OverwritePolicy::Overwrite,
        &mut |_| true,
    )
    .unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(std::fs::read(dest.join("src/a.txt")).unwrap(), b"new-a");
    assert_eq!(std::fs::read(dest.join("src/b.txt")).unwrap(), b"new-b");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn skip_keeps_existing_and_extracts_rest() {
    let (dir, zip) = fixture();
    let dest = dest_with_existing(&dir);
    let files = extract_archive_with_policy(
        &zip,
        &dest,
        None,
        None,
        OverwritePolicy::Skip,
        &mut |_| true,
    )
    .unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(std::fs::read(dest.join("src/a.txt")).unwrap(), b"old-a");
    assert_eq!(std::fs::read(dest.join("src/b.txt")).unwrap(), b"new-b");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn overwrite_never_follows_symlink() {
    let (dir, zip) = fixture();
    let dest = dir.join("dest");
    std::fs::create_dir_all(dest.join("src")).unwrap();
    let victim = dir.join("victim.txt");
    std::fs::write(&victim, b"victim").unwrap();
    std::os::unix::fs::symlink(&victim, dest.join("src/a.txt")).unwrap();
    assert!(extract_archive_with_policy(
        &zip,
        &dest,
        None,
        None,
        OverwritePolicy::Overwrite,
        &mut |_| true,
    )
    .is_err());
    assert_eq!(std::fs::read(&victim).unwrap(), b"victim");
    let _ = std::fs::remove_dir_all(&dir);
}
