use jangmunzip_core::archive_ops::*;
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "jangmunzip-archive-ops-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn make_folder(dir: &Path) -> PathBuf {
    let folder = dir.join("자료폴더");
    std::fs::create_dir_all(folder.join("하위")).unwrap();
    std::fs::write(folder.join("문서.txt"), "안녕하세요".repeat(100)).unwrap();
    std::fs::write(folder.join("하위/자료.bin"), vec![7u8; 50_000]).unwrap();
    folder
}

#[test]
fn zip_create_list_selected_extract_progress() {
    let dir = tmp("zip");
    let folder = make_folder(&dir);
    let inputs = collect_inputs(&folder).unwrap();
    assert_eq!(inputs.len(), 2);
    let out = dir.join("자료폴더.zip");
    let mut fractions = Vec::new();
    create_archive(&inputs, &out, CreateFormat::Zip, 1, &mut |p| {
        fractions.push(p.fraction());
        true
    })
    .unwrap();
    assert!(fractions.len() > 1);
    assert_eq!(*fractions.last().unwrap(), 1.0);

    let listing = list_archive(&out).unwrap();
    assert_eq!(listing.format, Format::Zip);
    assert_eq!(listing.entries.len(), 2);
    assert!(listing
        .entries
        .iter()
        .any(|e| e.name == "자료폴더/문서.txt"));

    let dest = dir.join("selected");
    let files = extract_archive(
        &out,
        &dest,
        Some(&["자료폴더/문서.txt".to_string()]),
        &mut |_| true,
    )
    .unwrap();
    assert_eq!(files.len(), 1);
    assert!(files.iter().all(|f| f.exists()));
    assert!(dest.join("자료폴더/문서.txt").exists() || dir.join("자료폴더/문서.txt").exists());
    assert!(!dest.join("자료폴더/하위/자료.bin").exists());
}

#[test]
fn sevenz_create_list_smart_extract() {
    let dir = tmp("7z");
    let folder = make_folder(&dir);
    let inputs = collect_inputs(&folder).unwrap();
    let out = dir.join("자료폴더.7z");
    create_archive(&inputs, &out, CreateFormat::SevenZ, 0, &mut |_| true).unwrap();
    let listing = list_archive(&out).unwrap();
    assert_eq!(listing.format, Format::SevenZ);
    assert_eq!(listing.entries.len(), 2);
    let (dest, files, _) = smart_extract(&out, &mut |_| true).unwrap();
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|f| f.exists()));
    assert!(dest.join("자료폴더/문서.txt").exists() || dir.join("자료폴더/문서.txt").exists());
}

#[test]
fn cancel_stops_create_and_removes_output() {
    let dir = tmp("cancel");
    let folder = make_folder(&dir);
    let inputs = collect_inputs(&folder).unwrap();
    let out = dir.join("cancel.zip");
    let mut calls = 0;
    let result = create_archive(&inputs, &out, CreateFormat::Zip, 1, &mut |_| {
        calls += 1;
        calls < 2
    });
    assert!(result.is_err());
    assert!(!out.exists());
}

#[test]
fn detect_by_magic_and_reject_unknown() {
    let dir = tmp("detect");
    let folder = make_folder(&dir);
    let inputs = collect_inputs(&folder).unwrap();
    let out = dir.join("noext");
    create_archive(&inputs, &out, CreateFormat::Zip, 1, &mut |_| true).unwrap();
    assert_eq!(detect_format(&out), Some(Format::Zip));
    let junk = dir.join("junk.bin");
    std::fs::write(&junk, b"not an archive at all").unwrap();
    assert_eq!(detect_format(&junk), None);
    assert!(list_archive(&junk).is_err());
}

#[test]
fn egg_fixture_list_and_extract() {
    // Read-only use of the alz-egg fixture (do not modify fixtures).
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../jangmunzip-alz-egg/tests/fixtures/defaults.egg");
    if !fixture.exists() {
        return;
    }
    let listing = list_archive(&fixture).unwrap();
    assert_eq!(listing.format, Format::Egg);
    assert!(!listing.entries.is_empty());
    let dir = tmp("egg");
    let files = extract_archive(&fixture, &dir, None, &mut |_| true).unwrap();
    assert!(!files.is_empty());
}

/// Regression: bare relative archive name ("big.zip", parent == "")
/// made smart_extract fail with ENOENT. Top folder + 1000 files,
/// ZIP and tar.gz, extracted via a relative path from inside the dir.
#[test]
fn smart_extract_relative_name_top_folder_1000_files() {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }
    fn gzip_stored(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
        for (i, chunk) in data.chunks(65535).enumerate() {
            let last = (i + 1) * 65535 >= data.len();
            out.push(if last { 1 } else { 0 });
            let len = chunk.len() as u16;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(chunk);
        }
        out.extend_from_slice(&crc32(data).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out
    }

    let dir = tmp("smart-rel-1000");
    // ZIP via create_archive from a top folder with 1000 files.
    let top = dir.join("top");
    std::fs::create_dir_all(&top).unwrap();
    for i in 0..1000 {
        std::fs::write(
            top.join(format!("file{i:04}.txt")),
            format!("content {i}\n"),
        )
        .unwrap();
    }
    let zip_out = dir.join("big.zip");
    let inputs = collect_inputs(&top).unwrap();
    assert_eq!(inputs.len(), 1000);
    create_archive(&inputs, &zip_out, CreateFormat::Zip, 1, &mut |_| true).unwrap();
    std::fs::remove_dir_all(&top).unwrap();

    // tar.gz with the same shape, built with the tar dev-dependency.
    let mut tar_bytes = Vec::new();
    {
        let mut builder = tar::Builder::new(&mut tar_bytes);
        for i in 0..1000 {
            let data = format!("content {i}\n").into_bytes();
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, format!("top/file{i:04}.txt"), &data[..])
                .unwrap();
        }
        builder.finish().unwrap();
    }
    std::fs::write(dir.join("big.tar.gz"), gzip_stored(&tar_bytes)).unwrap();

    // Extract both by bare relative name from inside the directory.
    // Other tests use absolute temp paths, so the cwd switch is safe;
    // restore it before asserting.
    let prev = std::env::current_dir().unwrap();
    std::env::set_current_dir(&dir).unwrap();
    let zip_result = smart_extract(std::path::Path::new("big.zip"), &mut |_| true);
    let zip_count = std::fs::read_dir(dir.join("top"))
        .map(|r| r.count())
        .unwrap_or(0);
    let _ = std::fs::remove_dir_all(dir.join("top"));
    let tar_result = smart_extract(std::path::Path::new("big.tar.gz"), &mut |_| true);
    let tar_count = std::fs::read_dir(dir.join("top"))
        .map(|r| r.count())
        .unwrap_or(0);
    std::env::set_current_dir(prev).unwrap();

    let (_, zip_files, _) = zip_result.unwrap();
    assert_eq!(zip_files.len(), 1000);
    assert_eq!(zip_count, 1000);
    let (_, tar_files, _) = tar_result.unwrap();
    assert_eq!(tar_files.len(), 1000);
    assert_eq!(tar_count, 1000);
}

#[test]
fn lane11_tar_selected_extract_direct_with_policies() {
    // RAR/TAR/ISO 선택 해제는 임시 폴더 전체 해제를 거치지 않고
    // 선택 항목만 목적지에 쓴다. 덮어쓰기·건너뛰기 정책도 직접 적용.
    let dir = tmp("tar-selected");
    let mut builder = tar::Builder::new(Vec::new());
    for (name, data) in [
        ("a.txt", b"alpha".as_slice()),
        ("b.txt", b"beta".as_slice()),
    ] {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, name, data).unwrap();
    }
    let archive = dir.join("sample.tar");
    std::fs::write(&archive, builder.into_inner().unwrap()).unwrap();

    let dest = dir.join("out");
    let files =
        extract_archive(&archive, &dest, Some(&["a.txt".to_string()]), &mut |_| true).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(std::fs::read(dest.join("a.txt")).unwrap(), b"alpha");
    assert!(!dest.join("b.txt").exists());

    // Skip 정책: 기존 파일 유지, 선택하지 않은 항목은 여전히 없음.
    let files = extract_archive_with_policy(
        &archive,
        &dest,
        Some(&["a.txt".to_string()]),
        None,
        OverwritePolicy::Skip,
        &mut |_| true,
    )
    .unwrap();
    assert!(files.is_empty());
    assert_eq!(std::fs::read(dest.join("a.txt")).unwrap(), b"alpha");
    assert!(!dest.join("b.txt").exists());

    // Overwrite 정책: 임시 형제 파일 교체로 새 내용 반영.
    std::fs::write(dest.join("a.txt"), b"old").unwrap();
    let files = extract_archive_with_policy(
        &archive,
        &dest,
        Some(&["a.txt".to_string()]),
        None,
        OverwritePolicy::Overwrite,
        &mut |_| true,
    )
    .unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(std::fs::read(dest.join("a.txt")).unwrap(), b"alpha");
    assert!(!dest.join("b.txt").exists());
}
