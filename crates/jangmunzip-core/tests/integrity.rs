use jangmunzip_core::archive_ops::{create_archive, test_archive, CreateFormat};
use jangmunzip_core::ArchiveInput;
use std::path::PathBuf;

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "jangmunzip-integrity-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn integrity_ok_and_corrupt_detected() {
    let dir = tmp("zip");
    let src = dir.join("a.txt");
    std::fs::write(&src, "무결성 검사 내용 ".repeat(200)).unwrap();
    let inputs = vec![ArchiveInput {
        source: src,
        name: "a.txt".into(),
    }];
    let zip = dir.join("ok.zip");
    create_archive(&inputs, &zip, CreateFormat::Zip, 1, &mut |_| true).unwrap();
    let report = test_archive(&zip, None, &mut |_| true).unwrap();
    assert_eq!(report.entries, 1);
    assert!(report.total_size > 0);

    // Flip bytes in the middle of the archive: decoding or CRC must fail.
    let mut bytes = std::fs::read(&zip).unwrap();
    let mid = bytes.len() / 2;
    for b in &mut bytes[mid..mid + 16] {
        *b ^= 0xFF;
    }
    let bad = dir.join("bad.zip");
    std::fs::write(&bad, &bytes).unwrap();
    assert!(test_archive(&bad, None, &mut |_| true).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn integrity_single_stream_reports_actual_size() {
    // GZ 단일 스트림은 목록 크기가 0이라 실제 디코딩 크기로 보고해야 한다.
    let dir = tmp("gz");
    let gz = dir.join("hello.txt.gz");
    let bytes: [u8; 50] = [
        31, 139, 8, 0, 0, 0, 0, 0, 2, 3, 203, 72, 205, 201, 201, 87, 200, 204, 43, 73, 77, 47, 202,
        44, 169, 84, 200, 24, 229, 143, 242, 71, 249, 163, 252, 81, 254, 40, 159, 8, 62, 0, 121,
        172, 129, 155, 64, 6, 0, 0,
    ];
    std::fs::write(&gz, bytes).unwrap();
    let report = test_archive(&gz, None, &mut |_| true).unwrap();
    assert_eq!(report.entries, 1);
    assert_eq!(report.total_size, 1600);
    assert!(report.cleanup_warning.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}
