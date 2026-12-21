//! Split-archive and password-archive roundtrips through the unified
//! archive_ops API: create with options, then list/extract with the
//! same library (the volumes must reassemble transparently).

use jangmunzip_core::archive_ops::*;
use jangmunzip_core::{ArchiveInput, Error};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("jangmunzip-split-pw-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sha256(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Incompressible-ish payload so split volumes actually multiply.
fn payload(seed: u8, len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut x = seed as u32 | 1;
    while out.len() < len {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        out.extend_from_slice(&x.to_le_bytes());
    }
    out.truncate(len);
    out
}

fn make_inputs(dir: &Path) -> (Vec<ArchiveInput>, Vec<u8>, Vec<u8>) {
    let doc = "안녕하세요, 장문집입니다.\n".repeat(200).into_bytes();
    let bin = payload(7, 60_000);
    let src_doc = dir.join("문서.txt");
    let src_bin = dir.join("자료.bin");
    std::fs::write(&src_doc, &doc).unwrap();
    std::fs::write(&src_bin, &bin).unwrap();
    let inputs = vec![
        ArchiveInput::new("자료/문서.txt", src_doc),
        ArchiveInput::new("자료/자료.bin", src_bin),
    ];
    (inputs, doc, bin)
}

fn assert_extracted(dest: &Path, doc: &[u8], bin: &[u8]) {
    assert_eq!(
        sha256(&std::fs::read(dest.join("자료/문서.txt")).unwrap()),
        sha256(doc)
    );
    assert_eq!(
        sha256(&std::fs::read(dest.join("자료/자료.bin")).unwrap()),
        sha256(bin)
    );
}

#[test]
fn split_zip_roundtrip() {
    let dir = tmp("split-zip");
    let (inputs, doc, bin) = make_inputs(&dir);
    let out = dir.join("자료.zip");
    let options = CreateOptions {
        split_size: Some(16 * 1024),
        password: None,
    };
    let volumes =
        create_archive_with_options(&inputs, &out, CreateFormat::Zip, 1, &options, &mut |_| true)
            .unwrap();
    assert!(volumes.len() >= 3, "volumes: {volumes:?}");
    assert!(!out.exists(), "split archive has no unsplit file");
    for (i, vol) in volumes.iter().enumerate() {
        assert_eq!(
            vol.file_name().unwrap().to_string_lossy(),
            format!("자료.zip.{:03}", i + 1)
        );
        assert!(std::fs::metadata(vol).unwrap().len() <= 16 * 1024);
    }

    let listing = list_archive(&volumes[0]).unwrap();
    assert_eq!(listing.format, Format::Zip);
    assert!(listing.split);
    assert_eq!(listing.entries.len(), 2);

    let dest = dir.join("out");
    let files = extract_archive(&volumes[0], &dest, None, &mut |_| true).unwrap();
    assert_eq!(files.len(), 2);
    assert_extracted(&dest, &doc, &bin);

    // Opening a later volume also reassembles from .001.
    let dest2 = dir.join("out2");
    extract_archive(&volumes[1], &dest2, None, &mut |_| true).unwrap();
    assert_extracted(&dest2, &doc, &bin);
}

#[test]
fn split_sevenz_roundtrip_and_smart_extract() {
    let dir = tmp("split-7z");
    let (inputs, doc, bin) = make_inputs(&dir);
    let out = dir.join("자료.7z");
    let options = CreateOptions {
        split_size: Some(16 * 1024),
        password: None,
    };
    let volumes = create_archive_with_options(
        &inputs,
        &out,
        CreateFormat::SevenZ,
        0,
        &options,
        &mut |_| true,
    )
    .unwrap();
    assert!(volumes.len() >= 2, "volumes: {volumes:?}");
    assert_eq!(
        volumes[0].file_name().unwrap().to_string_lossy(),
        "자료.7z.001"
    );

    let listing = list_archive(&volumes[0]).unwrap();
    assert_eq!(listing.format, Format::SevenZ);
    assert!(listing.split);

    let (_dest, files, _) = smart_extract(&volumes[0], &mut |_| true).unwrap();
    assert_eq!(files.len(), 2);
    assert_extracted(&dir, &doc, &bin);
}

#[test]
fn split_missing_volume_and_no_overwrite() {
    let dir = tmp("split-missing");
    let (inputs, _, _) = make_inputs(&dir);
    let out = dir.join("자료.zip");
    let options = CreateOptions {
        split_size: Some(16 * 1024),
        password: None,
    };
    let volumes =
        create_archive_with_options(&inputs, &out, CreateFormat::Zip, 1, &options, &mut |_| true)
            .unwrap();
    // Re-creating over existing volumes is refused, volumes preserved.
    let before = std::fs::read(&volumes[0]).unwrap();
    assert!(create_archive_with_options(
        &inputs,
        &out,
        CreateFormat::Zip,
        1,
        &options,
        &mut |_| true
    )
    .is_err());
    assert_eq!(std::fs::read(&volumes[0]).unwrap(), before);

    // Missing middle volume: list/extract fail before writing.
    std::fs::remove_file(&volumes[1]).unwrap();
    assert!(list_archive(&volumes[0]).is_err());
    let dest = dir.join("out");
    assert!(extract_archive(&volumes[0], &dest, None, &mut |_| true).is_err());
    assert!(!dest.join("자료/문서.txt").exists());
}

#[test]
fn password_sevenz_aes256_roundtrip() {
    let dir = tmp("pw-7z");
    let (inputs, doc, bin) = make_inputs(&dir);
    let out = dir.join("비밀.7z");
    let options = CreateOptions {
        split_size: None,
        password: Some("비밀번호-1234!".to_string()),
    };
    let created = create_archive_with_options(
        &inputs,
        &out,
        CreateFormat::SevenZ,
        1,
        &options,
        &mut |_| true,
    )
    .unwrap();
    assert_eq!(created, vec![out.clone()]);

    let listing = list_archive(&out).unwrap();
    assert!(listing.encrypted, "listing must flag encryption");

    // No password: prompt signal, nothing written.
    let dest = dir.join("none");
    let err = extract_archive(&out, &dest, None, &mut |_| true).unwrap_err();
    assert!(matches!(err, Error::PasswordRequired), "{err:?}");

    // Wrong password: verify and extract both refuse.
    assert!(verify_password(&out, "틀린비밀번호").is_err());
    let dest = dir.join("wrong");
    assert!(
        extract_archive_with_password(&out, &dest, None, Some("틀린비밀번호"), &mut |_| true)
            .is_err()
    );
    assert!(!dest.join("자료/문서.txt").exists());

    // Correct password: verify + extract + hash match.
    assert!(verify_password(&out, "비밀번호-1234!").unwrap());
    let dest = dir.join("ok");
    let files =
        extract_archive_with_password(&out, &dest, None, Some("비밀번호-1234!"), &mut |_| true)
            .unwrap();
    assert_eq!(files.len(), 2);
    assert_extracted(&dest, &doc, &bin);
}

#[test]
fn password_zip_rejected_with_guidance() {
    let dir = tmp("pw-zip-reject");
    let (inputs, _, _) = make_inputs(&dir);
    let out = dir.join("비밀.zip");
    let options = CreateOptions {
        split_size: None,
        password: Some("비밀번호-1234!".to_string()),
    };
    let err =
        create_archive_with_options(&inputs, &out, CreateFormat::Zip, 1, &options, &mut |_| true)
            .unwrap_err();
    assert!(err.to_string().contains("7Z"), "{err}");
    assert!(!out.exists());
}

#[test]
fn split_and_password_sevenz_roundtrip() {
    let dir = tmp("split-pw");
    let (inputs, doc, bin) = make_inputs(&dir);
    let out = dir.join("비밀자료.7z");
    let options = CreateOptions {
        split_size: Some(16 * 1024),
        password: Some("비밀번호-1234!".to_string()),
    };
    let volumes = create_archive_with_options(
        &inputs,
        &out,
        CreateFormat::SevenZ,
        0,
        &options,
        &mut |_| true,
    )
    .unwrap();
    assert!(volumes.len() >= 2);
    let listing = list_archive(&volumes[0]).unwrap();
    assert!(listing.split && listing.encrypted);
    let dest = dir.join("out");
    extract_archive_with_password(
        &volumes[0],
        &dest,
        None,
        Some("비밀번호-1234!"),
        &mut |_| true,
    )
    .unwrap();
    assert_extracted(&dest, &doc, &bin);
}

// ---------- 분할·암호 경계 (레인 20) ----------

fn lane20_split_zip(name: &str) -> (PathBuf, Vec<PathBuf>) {
    let dir = tmp(name);
    let (inputs, _, _) = make_inputs(&dir);
    let out = dir.join("자료.zip");
    let options = CreateOptions {
        split_size: Some(16 * 1024),
        password: None,
    };
    let volumes =
        create_archive_with_options(&inputs, &out, CreateFormat::Zip, 1, &options, &mut |_| true)
            .unwrap();
    assert!(volumes.len() >= 3, "volumes: {volumes:?}");
    (dir, volumes)
}

#[test]
fn lane20_split_missing_first_volume() {
    let (dir, volumes) = lane20_split_zip("lane20-split-no-first");
    std::fs::remove_file(&volumes[0]).unwrap();
    // 둘째 볼륨으로 열어도 첫 볼륨 누락을 명시하고 쓰지 않는다.
    let err = list_archive(&volumes[1]).unwrap_err();
    assert!(err.to_string().contains("첫 볼륨"), "{err}");
    let dest = dir.join("out");
    assert!(extract_archive(&volumes[1], &dest, None, &mut |_| true).is_err());
    assert!(!dest.join("자료/문서.txt").exists());
}

#[test]
fn lane20_split_gap_names_missing_volume() {
    let (_dir, volumes) = lane20_split_zip("lane20-split-gap");
    std::fs::remove_file(&volumes[1]).unwrap();
    let err = list_archive(&volumes[0]).unwrap_err();
    assert!(err.to_string().contains(".002"), "{err}");
}

#[test]
fn lane20_split_stray_far_volume_is_gap() {
    let (dir, volumes) = lane20_split_zip("lane20-split-stray");
    // 엉뚱한 .999가 있으면 연속성 검사가 중간 누락으로 막는다.
    std::fs::write(dir.join("자료.zip.999"), b"stray").unwrap();
    let err = list_archive(&volumes[0]).unwrap_err();
    assert!(err.to_string().contains("누락"), "{err}");
}

#[test]
fn lane20_split_truncated_last_volume() {
    let (dir, volumes) = lane20_split_zip("lane20-split-truncated");
    let last = volumes.last().unwrap();
    let data = std::fs::read(last).unwrap();
    std::fs::write(last, &data[..data.len() / 2]).unwrap();
    assert!(list_archive(&volumes[0]).is_err());
    let dest = dir.join("out");
    assert!(extract_archive(&volumes[0], &dest, None, &mut |_| true).is_err());
    assert!(!dest.join("자료/문서.txt").exists());
}

#[test]
fn lane20_verify_password_unencrypted_always_ok() {
    let dir = tmp("lane20-verify-plain");
    let (inputs, _, _) = make_inputs(&dir);
    for (format, name) in [
        (CreateFormat::Zip, "plain.zip"),
        (CreateFormat::SevenZ, "plain.7z"),
    ] {
        let out = dir.join(name);
        create_archive_with_options(
            &inputs,
            &out,
            format,
            1,
            &CreateOptions {
                split_size: None,
                password: None,
            },
            &mut |_| true,
        )
        .unwrap();
        // 암호가 없으면 빈 비밀번호를 포함해 무엇이든 통과로 본다.
        assert!(verify_password(&out, "").unwrap(), "{name}");
        assert!(verify_password(&out, "아무거나").unwrap(), "{name}");
    }
}

#[test]
fn lane20_empty_password_rejected_on_encrypted_sevenz() {
    let dir = tmp("lane20-empty-pw");
    let (inputs, _, _) = make_inputs(&dir);
    let out = dir.join("비밀.7z");
    let options = CreateOptions {
        split_size: None,
        password: Some("비밀번호-1234!".to_string()),
    };
    create_archive_with_options(
        &inputs,
        &out,
        CreateFormat::SevenZ,
        1,
        &options,
        &mut |_| true,
    )
    .unwrap();
    assert!(verify_password(&out, "").is_err());
    let dest = dir.join("out");
    assert!(extract_archive_with_password(&out, &dest, None, Some(""), &mut |_| true).is_err());
    assert!(!dest.join("자료/문서.txt").exists());
}

#[test]
fn lane20_split_encrypted_wrong_password_and_missing_volume() {
    let dir = tmp("lane20-split-pw-errors");
    let (inputs, _, _) = make_inputs(&dir);
    let out = dir.join("비밀자료.7z");
    let options = CreateOptions {
        split_size: Some(16 * 1024),
        password: Some("비밀번호-1234!".to_string()),
    };
    let volumes = create_archive_with_options(
        &inputs,
        &out,
        CreateFormat::SevenZ,
        0,
        &options,
        &mut |_| true,
    )
    .unwrap();
    assert!(volumes.len() >= 2);
    // 틀린 비밀번호: 분할 합본 후에도 거부되고 아무것도 쓰지 않는다.
    assert!(verify_password(&volumes[0], "틀린비밀번호").is_err());
    let dest = dir.join("wrong");
    assert!(extract_archive_with_password(
        &volumes[0],
        &dest,
        None,
        Some("틀린비밀번호"),
        &mut |_| { true }
    )
    .is_err());
    assert!(!dest.join("자료/문서.txt").exists());
    // 볼륨이 빠지면 맞는 비밀번호여도 합본 단계에서 막힌다.
    std::fs::remove_file(&volumes[1]).unwrap();
    let err = verify_password(&volumes[0], "비밀번호-1234!").unwrap_err();
    assert!(err.to_string().contains("누락"), "{err}");
}

/// 압축 불가 데이터는 COPY로 저장돼야 한다(LZMA 시도 후 저장으로
/// 되돌리는 경로가 random50에서 120초를 넘겼다). 암호 체인
/// (COPY+AES)도 함께 왕복 확인한다.
#[test]
fn sevenz_incompressible_copy_roundtrip() {
    let dir = tmp("copy-7z");
    let data = payload(99, 2 * 1024 * 1024);
    let src = dir.join("난수.bin");
    std::fs::write(&src, &data).unwrap();
    let inputs = vec![ArchiveInput::new("난수.bin", src)];

    let out = dir.join("난수.7z");
    create_archive(&inputs, &out, CreateFormat::SevenZ, 1, &mut |_| true).unwrap();
    let packed = std::fs::metadata(&out).unwrap().len();
    assert!(
        packed < data.len() as u64 + 64 * 1024,
        "packed {packed} vs raw {}",
        data.len()
    );
    let dest = dir.join("out");
    extract_archive(&out, &dest, None, &mut |_| true).unwrap();
    assert_eq!(
        sha256(&std::fs::read(dest.join("난수.bin")).unwrap()),
        sha256(&data)
    );

    let secret = dir.join("비밀난수.7z");
    let options = CreateOptions {
        split_size: None,
        password: Some("비밀번호-1234!".to_string()),
    };
    create_archive_with_options(
        &inputs,
        &secret,
        CreateFormat::SevenZ,
        2,
        &options,
        &mut |_| true,
    )
    .unwrap();
    let dest = dir.join("secret-out");
    extract_archive_with_password(&secret, &dest, None, Some("비밀번호-1234!"), &mut |_| true)
        .unwrap();
    assert_eq!(
        sha256(&std::fs::read(dest.join("난수.bin")).unwrap()),
        sha256(&data)
    );
}

/// 헤더 암호화(파일명 은닉) 7Z: 비밀번호 없이는 목록 자체를 못 읽고,
/// 올바른 비밀번호로 목록·검증·해제·스마트 해제가 모두 돼야 한다.
#[test]
fn header_encrypted_sevenz_password_flow() {
    let dir = tmp("pw-7z-header");
    let (inputs, doc, bin) = make_inputs(&dir);
    let out = dir.join("은닉.7z");
    {
        let mut writer = sevenz_rust2::ArchiveWriter::create(&out).unwrap();
        writer.set_encrypt_header(true);
        for input in &inputs {
            writer.set_content_methods(vec![
                sevenz_rust2::encoder_options::Lzma2Options::from_level(3).into(),
                sevenz_rust2::encoder_options::AesEncoderOptions::new(sevenz_rust2::Password::new(
                    "비밀번호-1234!",
                ))
                .into(),
            ]);
            let entry = sevenz_rust2::ArchiveEntry::from_path(&input.source, input.name.clone());
            let src = std::fs::File::open(&input.source).unwrap();
            writer.push_archive_entry(entry, Some(src)).unwrap();
        }
        writer.finish().unwrap();
    }
    // 파일명이 평문으로 새지 않는다.
    let raw = std::fs::read(&out).unwrap();
    assert!(
        !raw.windows(6).any(|w| w == "문서".as_bytes()),
        "header encryption must hide entry names"
    );

    // 비밀번호 없음: 목록·해제 모두 PasswordRequired, 쓰기 없음.
    let err = list_archive(&out).unwrap_err();
    assert!(matches!(err, Error::PasswordRequired), "{err:?}");
    let dest = dir.join("none");
    let err = extract_archive(&out, &dest, None, &mut |_| true).unwrap_err();
    assert!(matches!(err, Error::PasswordRequired), "{err:?}");
    assert!(!dest.join("자료/문서.txt").exists());
    let err = smart_extract(&out, &mut |_| true).unwrap_err();
    assert!(matches!(err, Error::PasswordRequired), "{err:?}");

    // 틀린 비밀번호: 목록·검증·해제 모두 거부.
    assert!(list_archive_with_password(&out, Some("틀린비밀번호")).is_err());
    assert!(verify_password(&out, "틀린비밀번호").is_err());
    let dest = dir.join("wrong");
    assert!(
        extract_archive_with_password(&out, &dest, None, Some("틀린비밀번호"), &mut |_| true)
            .is_err()
    );
    assert!(!dest.join("자료/문서.txt").exists());

    // 올바른 비밀번호: 목록·검증·해제·스마트 해제.
    let listing = list_archive_with_password(&out, Some("비밀번호-1234!")).unwrap();
    assert!(listing.encrypted, "listing must flag encryption");
    assert_eq!(listing.entries.len(), 2);
    assert!(verify_password(&out, "비밀번호-1234!").unwrap());
    let dest = dir.join("ok");
    let files =
        extract_archive_with_password(&out, &dest, None, Some("비밀번호-1234!"), &mut |_| true)
            .unwrap();
    assert_eq!(files.len(), 2);
    assert_extracted(&dest, &doc, &bin);
    let (smart_dest, smart_files, _) =
        smart_extract_with_password(&out, Some("비밀번호-1234!"), &mut |_| true).unwrap();
    assert_eq!(smart_files.len(), 2);
    assert_extracted(&smart_dest, &doc, &bin);

    // NFD(분해형, macOS 입력)로 넣어도 NFC로 합쳐 시도한다.
    let nfd =
        "\u{1107}\u{1175}\u{1106}\u{1175}\u{11af}\u{1107}\u{1165}\u{11ab}\u{1112}\u{1169}-1234!";
    assert_eq!(
        list_archive_with_password(&out, Some(nfd))
            .unwrap()
            .entries
            .len(),
        2
    );
    assert!(verify_password(&out, nfd).unwrap());
    let dest = dir.join("nfd");
    let files = extract_archive_with_password(&out, &dest, None, Some(nfd), &mut |_| true).unwrap();
    assert_eq!(files.len(), 2);
    assert_extracted(&dest, &doc, &bin);
}
