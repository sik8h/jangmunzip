use std::fs;
use std::path::{Path, PathBuf};

use jangmunzip_core::{sevenz_ops, zip_ops, ArchiveInput};
use sha2::{Digest, Sha256};

fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("jangmunzip-test-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Deterministic pseudo-random payload (compressible + incompressible mix).
fn payload() -> Vec<u8> {
    let mut v = Vec::with_capacity(300_000);
    let mut state: u32 = 0x1234_5678;
    for i in 0..300_000 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        v.push(if i % 3 == 0 {
            (state >> 24) as u8
        } else {
            (i % 251) as u8
        });
    }
    v
}

fn make_inputs(dir: &Path) -> (Vec<ArchiveInput>, Vec<(String, String)>) {
    let src = dir.join("src");
    fs::create_dir_all(src.join("하위폴더")).unwrap();
    let files: Vec<(&str, Vec<u8>)> = vec![
        ("자료.bin", payload()),
        (
            "하위폴더/문서.txt",
            "장문집 테스트 문서\n".repeat(500).into_bytes(),
        ),
        ("empty.dat", Vec::new()),
    ];
    let mut inputs = Vec::new();
    let mut hashes = Vec::new();
    for (name, data) in &files {
        let path = src.join(name);
        fs::write(&path, data).unwrap();
        inputs.push(ArchiveInput::new(*name, path));
        hashes.push((name.to_string(), sha256_hex(data)));
    }
    (inputs, hashes)
}

fn assert_extracted(dest: &Path, hashes: &[(String, String)]) {
    for (name, expected) in hashes {
        let data =
            fs::read(dest.join(name)).unwrap_or_else(|e| panic!("missing extracted {name}: {e}"));
        assert_eq!(&sha256_hex(&data), expected, "hash mismatch for {name}");
    }
}

#[test]
fn zip_roundtrip_hash_match() {
    let dir = test_dir("zip");
    let (inputs, hashes) = make_inputs(&dir);
    let archive = dir.join("test.zip");
    zip_ops::create_zip(&inputs, &archive).unwrap();
    let dest = dir.join("out");
    let extracted = zip_ops::extract_zip(&archive, &dest).unwrap();
    assert_eq!(extracted.len(), 3);
    assert_extracted(&dest, &hashes);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sevenz_roundtrip_hash_match() {
    let dir = test_dir("7z");
    let (inputs, hashes) = make_inputs(&dir);
    let archive = dir.join("test.7z");
    sevenz_ops::create_7z(&inputs, &archive).unwrap();
    let dest = dir.join("out");
    let extracted = sevenz_ops::extract_7z(&archive, &dest).unwrap();
    assert_eq!(extracted.len(), 3);
    assert_extracted(&dest, &hashes);
    let _ = fs::remove_dir_all(&dir);
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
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

/// Build a minimal stored-method ZIP whose entry name is raw CP949 bytes
/// with the UTF-8 flag clear, like a legacy Korean archive.
fn craft_cp949_zip(name_raw: &[u8], data: &[u8]) -> Vec<u8> {
    let crc = crc32(data);
    let mut out = Vec::new();
    // Local file header
    out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes()); // version needed
    out.extend_from_slice(&0u16.to_le_bytes()); // flags: UTF-8 bit clear
    out.extend_from_slice(&0u16.to_le_bytes()); // method: stored
    out.extend_from_slice(&0u16.to_le_bytes()); // time
    out.extend_from_slice(&0x21u16.to_le_bytes()); // date 1980-01-01
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&(name_raw.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // extra len
    out.extend_from_slice(name_raw);
    out.extend_from_slice(data);
    // Central directory
    let cd_start = out.len() as u32;
    out.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes()); // version made by
    out.extend_from_slice(&20u16.to_le_bytes()); // version needed
    out.extend_from_slice(&0u16.to_le_bytes()); // flags
    out.extend_from_slice(&0u16.to_le_bytes()); // method
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0x21u16.to_le_bytes());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&(name_raw.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // extra
    out.extend_from_slice(&0u16.to_le_bytes()); // comment
    out.extend_from_slice(&0u16.to_le_bytes()); // disk
    out.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
    out.extend_from_slice(&0u32.to_le_bytes()); // external attrs
    out.extend_from_slice(&0u32.to_le_bytes()); // local header offset
    out.extend_from_slice(name_raw);
    let cd_size = out.len() as u32 - cd_start;
    // End of central directory
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_start.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[test]
fn cp949_zip_entry_name_recovers_on_extract() {
    let dir = test_dir("cp949");
    // "한글자료.txt" as CP949 bytes
    let name_raw: &[u8] = &[
        0xC7, 0xD1, 0xB1, 0xDB, 0xC0, 0xDA, 0xB7, 0xE1, b'.', b't', b'x', b't',
    ];
    let data = b"legacy korean archive payload";
    let archive = dir.join("legacy.zip");
    fs::write(&archive, craft_cp949_zip(name_raw, data)).unwrap();
    let dest = dir.join("out");
    let extracted = zip_ops::extract_zip(&archive, &dest).unwrap();
    assert_eq!(extracted.len(), 1);
    assert_eq!(extracted[0], dest.join("한글자료.txt"));
    assert_eq!(fs::read(&extracted[0]).unwrap(), data);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn unsafe_entry_path_rejected() {
    let dir = test_dir("unsafe");
    let archive = dir.join("evil.zip");
    fs::write(&archive, craft_cp949_zip(b"../evil.txt", b"x")).unwrap();
    let dest = dir.join("out");
    let result = zip_ops::extract_zip(&archive, &dest);
    assert!(result.is_err(), "path escape must be rejected");
    assert!(!dir.join("evil.txt").exists());
    let _ = fs::remove_dir_all(&dir);
}
