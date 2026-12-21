//! Fixture tests against the EggDotNet repository test archives (MIT,
//! Copyright (c) 2026 Andrew Kolman (akolman),
//! https://github.com/akolman/EggDotNet). Expected sizes/SHA-256 values
//! come from EggDotNet.Tests/UnitTest1.cs TestFileInfos (MIT).
//! Extraction is verified by archive CRC32 + expected size/SHA-256.

use jangmunzip_alz_egg::{crc32, Archive, Error, Method};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

fn fixture(name: &str) -> Vec<u8> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let downloaded = manifest.join("tests/fixtures").join(name);
    if let Ok(data) = std::fs::read(&downloaded) {
        return data;
    }
    let b64 = manifest
        .join("../../fixtures/small")
        .join(format!("{name}.b64"));
    if let Ok(text) = std::fs::read_to_string(&b64) {
        return base64_decode(&text);
    }
    panic!(
        "fixture {name} not found. Run fixtures/fetch-fixtures.sh \
         (or fetch-fixtures.ps1 on Windows) from the repository root first."
    );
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

fn expected(name: &str) -> Option<(u64, &'static str)> {
    Some(match name {
        "lorem_ipsum_short.txt" => (
            525,
            "ACFE59AFCFFCBE68A4DEE454D11F5BF78DFDEE32C77A03C1A50CF384418FE38F",
        ),
        "lorem_ipsum_long.pdf" => (
            66431,
            "4B3E49290B2399C2AB63886B0585B819AE7C6D9FA947F1B3DB53BD9DA62A2B10",
        ),
        "lorem_ipsum_long.tif" => (
            1195080,
            "162D8B99FD7E695BD3E8C790493C93B649A76996F4E129C818A366614977EC67",
        ),
        "lorem_ipsum_medium.txt" => (
            3950,
            "5DEA92AB15A3A73AF46B0AFBF793C109B576E35C62CE9DB703E7F4088F2E8A07",
        ),
        "lorem_ipsum_long.txt" => (
            15238,
            "D63CFF6C64AB12F1C08A298F7B3A0C27F19A9822D2C6C7156D676D62265DB46E",
        ),
        "lorem_ipsum.zip" => (
            1242971,
            "F7E4474594F6B6C8EB4A38A86C5391761AC8C8B8F8CFE2D35101A1B43B467BCC",
        ),
        // azomulti.egg stores the lorem entries under .sys names.
        "lorem_ipsum_short_txt.sys" => (
            525,
            "ACFE59AFCFFCBE68A4DEE454D11F5BF78DFDEE32C77A03C1A50CF384418FE38F",
        ),
        "lorem_ipsum_medium_txt.sys" => (
            3950,
            "5DEA92AB15A3A73AF46B0AFBF793C109B576E35C62CE9DB703E7F4088F2E8A07",
        ),
        "lorem_ipsum_long_tif.sys" => (
            1195080,
            "162D8B99FD7E695BD3E8C790493C93B649A76996F4E129C818A366614977EC67",
        ),
        _ => return None,
    })
}

fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect()
}

/// Extract everything; assert size, archive CRC32, and known SHA-256.
fn check_all(arc: &Archive) -> Vec<(String, Vec<u8>)> {
    check_all_password(arc, None)
}

fn check_all_password(arc: &Archive, password: Option<&str>) -> Vec<(String, Vec<u8>)> {
    let files = arc
        .extract_all_with_password(password)
        .expect("extract_all_with_password");
    assert_eq!(files.len(), arc.entries.len());
    for (entry, (name, data)) in arc.entries.iter().zip(&files) {
        assert_eq!(&entry.name, name);
        assert_eq!(data.len() as u64, entry.uncompressed_size, "{name} size");
        if entry.crc32 != 0 {
            assert_eq!(crc32(data), entry.crc32, "{name} crc32");
        }
        let base = name.rsplit(['/', '\\']).next().unwrap();
        if let Some((size, sha)) = expected(base) {
            assert_eq!(data.len() as u64, size, "{name} expected size");
            assert_eq!(sha256_hex(data), sha, "{name} expected sha256");
        }
    }
    files
}

fn egg(name: &str) -> Archive {
    Archive::parse_egg(&[&fixture(name)]).unwrap_or_else(|e| panic!("parse {name}: {e}"))
}

#[test]
fn alz_deflate() {
    let arc = Archive::parse_alz(&fixture("defaults.alz")).expect("parse alz");
    assert_eq!(arc.kind, "alz");
    assert_eq!(arc.entries.len(), 6);
    assert!(arc.entries.iter().all(|e| e.method == Method::Deflate));
    check_all(&arc);
}

#[test]
fn egg_store_and_deflate() {
    for name in [
        "defaults.egg",
        "defaults_nocompress.egg",
        "defaults_normal.egg",
    ] {
        let arc = egg(name);
        assert_eq!(arc.entries.len(), 6, "{name}");
        check_all(&arc);
    }
}

#[test]
fn egg_bzip2() {
    let arc = egg("defaults_bz_optimized.egg");
    assert!(arc.entries.iter().any(|e| e.method == Method::Bzip2));
    check_all(&arc);
}

#[test]
fn egg_lzma() {
    for name in ["default_lzma_pri_compress_ratio.egg", "lzma_simple.egg"] {
        let arc = egg(name);
        assert!(
            arc.entries.iter().any(|e| e.method == Method::Lzma),
            "{name}"
        );
        check_all(&arc);
    }
}

#[test]
fn egg_folders_and_attributes() {
    for name in [
        "basic_deflate_folders.egg",
        "directories.egg",
        "extattr.egg",
        "posix.egg",
        "posix_small.egg",
        "lorem_short_readonlyhidden.egg",
    ] {
        check_all(&egg(name));
    }
}

#[test]
fn egg_locale_filenames() {
    let arc = egg("small_kor.egg");
    assert_eq!(arc.entries[0].name, "작은.txt");
    assert_eq!(arc.entries[0].codepage, 949);
    check_all(&arc);

    let arc = egg("small_shift.egg");
    assert_eq!(arc.entries[0].codepage, 932);
    check_all(&arc);
}

#[test]
fn egg_global_comment() {
    let arc = egg("globalcomment.egg");
    assert!(!arc.comment.is_empty(), "global comment parsed");
    check_all(&arc);
}

#[test]
fn egg_solid() {
    for name in ["solid.egg", "solid_defaults.egg"] {
        let arc = egg(name);
        assert!(arc.is_solid, "{name}");
        check_all(&arc);
    }
}

#[test]
fn egg_split_volumes() {
    let v1 = fixture("number.vol1.egg");
    let v2 = fixture("number.vol2.egg");
    let arc = Archive::parse_egg(&[&v1, &v2]).expect("parse split");
    assert!(arc.is_split);
    check_all(&arc);
    // Missing second volume must error, not silently truncate.
    assert!(Archive::parse_egg(&[&v1]).is_err());
}

#[test]
fn egg_zeros_parse_only() {
    // 338-byte archive claiming ~188MB uncompressed: parse metadata only.
    let arc = egg("zeros.egg");
    assert_eq!(arc.entries.len(), 1);
    assert_eq!(arc.entries[0].uncompressed_size, 197_540_460);
}

const PASSWORD: &str = "password12345!";

#[test]
fn egg_zipcrypto() {
    for name in ["lorem_long_zipEnc.egg", "testzipenc.egg"] {
        let arc = egg(name);
        assert!(
            arc.entries.iter().all(|e| e.encryption == Some(0)),
            "{name}"
        );
        assert!(
            arc.entries.iter().all(|e| e.enc_header.len() == 12),
            "{name}"
        );
        check_all_password(&arc, Some(PASSWORD));
    }
}

#[test]
fn egg_aes128_aes256() {
    for (name, method, header_len) in [
        ("lorem_long_aes128.egg", 1u8, 10usize),
        ("test128.egg", 1, 10),
        ("lorem_long_aes256.egg", 2, 18),
        ("test256.egg", 2, 18),
        ("globalencrypt.egg", 2, 18),
    ] {
        let arc = egg(name);
        assert!(
            arc.entries.iter().all(|e| e.encryption == Some(method)),
            "{name}"
        );
        assert!(
            arc.entries.iter().all(|e| e.enc_header.len() == header_len),
            "{name}"
        );
        assert!(
            arc.entries.iter().all(|e| e.enc_footer.len() == 10),
            "{name}"
        );
        check_all_password(&arc, Some(PASSWORD));
    }
}

#[test]
fn egg_encrypted_password_errors() {
    for name in [
        "lorem_long_zipEnc.egg",
        "testzipenc.egg",
        "lorem_long_aes128.egg",
        "lorem_long_aes256.egg",
        "globalencrypt.egg",
        "lorem_long_store_lea128.egg",
        "lorem_long_store_lea256.egg",
    ] {
        let arc = egg(name);
        assert!(
            matches!(arc.extract_all(), Err(Error::PasswordRequired)),
            "{name} no password"
        );
        // ZipCrypto verifies only 1 byte, so a wrong password can slip
        // past verification with probability 1/256 and then fail CRC;
        // accept either rejection. AES verification is exact.
        let wrong = arc.extract_all_with_password(Some("wrong-password"));
        assert!(
            matches!(
                wrong,
                Err(Error::WrongPassword) | Err(Error::CrcMismatch { .. })
            ),
            "{name} wrong password: {wrong:?}"
        );
    }
}

#[test]
fn egg_lea128_lea256() {
    for (name, method, header_len) in [
        ("lorem_long_store_lea128.egg", 5u8, 10usize),
        ("test_lea128_store.egg", 5, 10),
        ("lorem_long_store_lea256.egg", 6, 18),
        ("test_lea256_store.egg", 6, 18),
    ] {
        let arc = egg(name);
        assert!(
            arc.entries.iter().all(|e| e.encryption == Some(method)),
            "{name}"
        );
        assert!(
            arc.entries.iter().all(|e| e.enc_header.len() == header_len),
            "{name}"
        );
        assert!(
            arc.entries.iter().all(|e| e.enc_footer.len() == 10),
            "{name}"
        );
        check_all_password(&arc, Some(PASSWORD));
    }
}

#[test]
fn egg_azo() {
    // AZO extraction via jangmunzip-azo (decompress_limited capped at the
    // entry's declared size). check_all verifies size + archive CRC32 for
    // every entry and SHA-256 where TestFileInfos has an expectation
    // (azomulti.egg's three lorem entries; azoshort/azonumbers entries
    // have no SHA-256 expectation upstream).
    for (name, want_entries) in [
        ("azoshort_txt.egg", 1),
        ("azonumbers.egg", 1),
        ("azomulti.egg", 3),
    ] {
        let arc = egg(name);
        assert_eq!(arc.entries.len(), want_entries, "{name}");
        assert!(
            arc.entries.iter().all(|e| e.method == Method::Azo),
            "{name} all AZO"
        );
        check_all(&arc);
    }
}

#[test]
fn rejects_garbage() {
    assert!(Archive::parse_egg(&[b"not an egg archive"]).is_err());
    assert!(Archive::parse_alz(b"not an alz archive").is_err());
    assert!(Archive::parse_egg(&[]).is_err());
}

// ---------- 암호·디코더 경계 (레인 20) ----------

#[test]
fn lane20_egg_empty_password_rejected_all_encryption() {
    for name in [
        "lorem_long_zipEnc.egg",
        "lorem_long_aes128.egg",
        "lorem_long_aes256.egg",
        "lorem_long_store_lea128.egg",
        "lorem_long_store_lea256.egg",
    ] {
        let arc = egg(name);
        let result = arc.extract_all_with_password(Some(""));
        assert!(
            matches!(
                result,
                Err(Error::WrongPassword) | Err(Error::CrcMismatch { .. })
            ),
            "{name} empty password: {result:?}"
        );
    }
}

#[test]
fn lane20_egg_split_volume_order_and_duplicate() {
    let v1 = fixture("number.vol1.egg");
    let v2 = fixture("number.vol2.egg");
    // 순서가 바뀌거나 같은 볼륨이 중복되면 조용히 합치지 않는다.
    assert!(Archive::parse_egg(&[&v2, &v1]).is_err());
    assert!(Archive::parse_egg(&[&v1, &v1]).is_err());
    // 둘째 볼륨만으로는 전체와 같은 결과가 나오지 않는다.
    let full = Archive::parse_egg(&[&v1, &v2])
        .unwrap()
        .extract_all()
        .unwrap();
    if let Ok(arc) = Archive::parse_egg(&[&v2]) {
        assert_ne!(arc.extract_all().unwrap_or_default(), full)
    }
}

#[test]
fn lane20_decode_public_boundaries() {
    use jangmunzip_alz_egg::{decode_cp949, decode_shift_jis, decode_single_byte};
    // 빈 입력은 오류 없이 빈 문자열.
    assert_eq!(decode_cp949(b""), (String::new(), false));
    assert_eq!(decode_shift_jis(b""), (String::new(), false));
    assert_eq!(decode_single_byte(b"", 1252), Some((String::new(), false)));
    // 지원하지 않는 코드페이지는 None (936/950은 의도적 미지원).
    for cp in [0u16, 936, 949, 950, 1259, 65001] {
        assert_eq!(decode_single_byte(b"abc", cp), None, "cp{cp}");
    }
    // CP1252 0x80 = 유로 기호, 미정의 바이트(0x81)는 오류 표시.
    let (text, errors) = decode_single_byte(&[0x80, b'A'], 1252).unwrap();
    assert_eq!(text, "\u{20AC}A");
    assert!(!errors);
    let (text, errors) = decode_single_byte(&[0x81], 1252).unwrap();
    assert_eq!(text, "\u{FFFD}");
    assert!(errors);
    // Shift-JIS 반각 가타카나와 잘린 선행 바이트.
    let (text, errors) = decode_shift_jis(&[0xB6]);
    assert_eq!(text, "\u{FF76}");
    assert!(!errors);
    let (text, errors) = decode_shift_jis(&[0x82]);
    assert_eq!(text, "\u{FFFD}");
    assert!(errors);
    // CP949 잘린 선행 바이트와 0x80 경계.
    let (text, errors) = decode_cp949(&[0x81]);
    assert_eq!(text, "\u{FFFD}");
    assert!(errors);
    let (text, errors) = decode_cp949(&[0x80]);
    assert_eq!(text, "\u{80}");
    assert!(!errors);
}

#[test]
fn audit20261221_alz_wide_size_field_rejected_not_panic() {
    // flags 0x90: rfs=9 exceeds the 8-byte size fields.
    let mut data = Vec::new();
    data.extend_from_slice(&0x015A_4C41u32.to_le_bytes()); // ALZ magic
    data.extend_from_slice(&10i16.to_le_bytes()); // version
    data.extend_from_slice(&0i16.to_le_bytes()); // header id
    data.extend_from_slice(&0x015A_4C42u32.to_le_bytes()); // file header
    data.extend_from_slice(&1i16.to_le_bytes()); // name len
    data.push(0);
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&0x90i16.to_le_bytes()); // flags
    data.extend_from_slice(&[0u8; 64]);
    assert!(Archive::parse_alz(&data).is_err());
}

#[test]
fn fuzz20261221_solid_huge_declared_size_rejected_not_oom() {
    // Fuzz OOM artifact oom-5252a797...: solid EGG whose entries declare
    // 275 GB total against a few hundred compressed bytes. Extracting
    // even the small entry decompresses the whole solid block, so the
    // declared total must be rejected before allocation.
    fn entry(data: &mut Vec<u8>, name: &str, uncompressed: i64) {
        data.extend_from_slice(&0x0A85_90E3u32.to_le_bytes()); // FILE_MAGIC
        data.extend_from_slice(&0i32.to_le_bytes());
        data.extend_from_slice(&uncompressed.to_le_bytes());
        data.extend_from_slice(&0x0A85_91ACu32.to_le_bytes()); // FILENAME_MAGIC
        data.push(0); // flag: UTF-8, no codepage field
        data.extend_from_slice(&(name.len() as i16).to_le_bytes());
        data.extend_from_slice(name.as_bytes());
        data.extend_from_slice(&0x08E2_8222u32.to_le_bytes()); // END_MAGIC
    }
    let mut data = Vec::new();
    data.extend_from_slice(&0x4147_4745u32.to_le_bytes()); // EGG_MAGIC
    data.extend_from_slice(&256i16.to_le_bytes()); // version
    data.extend_from_slice(&1i32.to_le_bytes()); // header id
    data.extend_from_slice(&0i32.to_le_bytes()); // reserved
    data.extend_from_slice(&0x24E5_A060u32.to_le_bytes()); // SOLID_MAGIC
    data.extend_from_slice(&[0u8; 3]);
    data.extend_from_slice(&0x08E2_8222u32.to_le_bytes()); // END_MAGIC
    entry(&mut data, "small.txt", 525);
    entry(&mut data, "huge.txt", 275_012_125_197);
    data.extend_from_slice(&0x02B5_0C13u32.to_le_bytes()); // BLOCK_MAGIC
    data.extend_from_slice(&3i16.to_le_bytes()); // method: AZO
    data.extend_from_slice(&0i32.to_le_bytes()); // block uncompressed (ignored)
    data.extend_from_slice(&4i32.to_le_bytes()); // compressed size
    data.extend_from_slice(&0u32.to_le_bytes()); // crc
    data.extend_from_slice(&[0u8; 4]); // unknown
    data.extend_from_slice(&[b'1', 0, 0, 0]); // tiny AZO payload
    let arc = Archive::parse_egg(&[&data]).unwrap();
    assert!(arc.is_solid);
    assert_eq!(arc.entries.len(), 2);
    assert!(matches!(
        arc.extract(&arc.entries[0]),
        Err(Error::Invalid(_))
    ));
}
