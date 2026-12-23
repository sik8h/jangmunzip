use jangmunzip_formats::*;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("jangmunzip-formats-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn assert_file_hash(path: &Path, expected: &[u8]) {
    let got = std::fs::read(path).unwrap();
    assert_eq!(hash(&got), hash(expected), "hash mismatch: {path:?}");
}

fn payload_text() -> Vec<u8> {
    "장문집 해제 시험 문서입니다.\n".repeat(200).into_bytes()
}

fn payload_bin() -> Vec<u8> {
    (0..300_000u32).map(|i| (i % 251) as u8).collect()
}

fn make_tar() -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (name, data) in [
        ("문서.txt", payload_text()),
        ("하위/자료.bin", payload_bin()),
        ("empty.dat", Vec::new()),
    ] {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(&mut header, name, data.as_slice())
            .unwrap();
    }
    builder.into_inner().unwrap()
}

fn assert_tar_contents(dest: &Path) {
    assert_file_hash(&dest.join("문서.txt"), &payload_text());
    assert_file_hash(&dest.join("하위/자료.bin"), &payload_bin());
    assert_file_hash(&dest.join("empty.dat"), &[]);
}

#[test]
fn tar_roundtrip() {
    let dir = tmp("tar");
    let bytes = make_tar();
    let report = extract_tar(
        bytes.as_slice(),
        &dir,
        Some(bytes.len() as u64),
        &Limits::default(),
    )
    .unwrap();
    assert_eq!(report.entries.len(), 3);
    assert_tar_contents(&dir);
}

#[test]
fn tar_gz_roundtrip() {
    let dir = tmp("targz");
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(&make_tar()).unwrap();
    let bytes = enc.finish().unwrap();
    extract_tar_gz(
        bytes.as_slice(),
        &dir,
        Some(bytes.len() as u64),
        &Limits::default(),
    )
    .unwrap();
    assert_tar_contents(&dir);
}

#[test]
fn tar_bz2_roundtrip() {
    let dir = tmp("tarbz2");
    let mut enc = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::default());
    enc.write_all(&make_tar()).unwrap();
    let bytes = enc.finish().unwrap();
    extract_tar_bz2(
        bytes.as_slice(),
        &dir,
        Some(bytes.len() as u64),
        &Limits::default(),
    )
    .unwrap();
    assert_tar_contents(&dir);
}

#[test]
fn tar_xz_roundtrip() {
    let dir = tmp("tarxz");
    let mut enc =
        lzma_rust2::XzWriter::new(Vec::new(), lzma_rust2::XzOptions::with_preset(6)).unwrap();
    enc.write_all(&make_tar()).unwrap();
    let bytes = enc.finish().unwrap();
    extract_tar_xz(
        bytes.as_slice(),
        &dir,
        Some(bytes.len() as u64),
        &Limits::default(),
    )
    .unwrap();
    assert_tar_contents(&dir);
}

#[test]
fn tar_zst_roundtrip() {
    let dir = tmp("tarzst");
    let bytes = zstd::encode_all(make_tar().as_slice(), 3).unwrap();
    extract_tar_zst(
        bytes.as_slice(),
        &dir,
        Some(bytes.len() as u64),
        &Limits::default(),
    )
    .unwrap();
    assert_tar_contents(&dir);
}

#[test]
fn single_gz_bz2_xz_zst_roundtrip() {
    let dir = tmp("single");
    let data = payload_bin();

    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(&data).unwrap();
    let bytes = enc.finish().unwrap();
    let out = dir.join("a.bin");
    extract_gz(
        bytes.as_slice(),
        &out,
        Some(bytes.len() as u64),
        &Limits::default(),
    )
    .unwrap();
    assert_file_hash(&out, &data);

    let mut enc = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::default());
    enc.write_all(&data).unwrap();
    let bytes = enc.finish().unwrap();
    let out = dir.join("b.bin");
    extract_bz2(
        bytes.as_slice(),
        &out,
        Some(bytes.len() as u64),
        &Limits::default(),
    )
    .unwrap();
    assert_file_hash(&out, &data);

    let mut enc =
        lzma_rust2::XzWriter::new(Vec::new(), lzma_rust2::XzOptions::with_preset(6)).unwrap();
    enc.write_all(&data).unwrap();
    let bytes = enc.finish().unwrap();
    let out = dir.join("c.bin");
    extract_xz(
        bytes.as_slice(),
        &out,
        Some(bytes.len() as u64),
        &Limits::default(),
    )
    .unwrap();
    assert_file_hash(&out, &data);

    let bytes = zstd::encode_all(data.as_slice(), 3).unwrap();
    let out = dir.join("d.bin");
    extract_zst(
        bytes.as_slice(),
        &out,
        Some(bytes.len() as u64),
        &Limits::default(),
    )
    .unwrap();
    assert_file_hash(&out, &data);
}

#[test]
fn rar_roundtrip() {
    // 샘플 생성은 dev-dependency의 write 기능으로만 한다(제품 API에는 없음).
    let dir = tmp("rar");
    let mut builder = rars::Builder::new(rars::ArchiveVersion::Rar50);
    builder
        .add_bytes("문서.txt".as_bytes().to_vec(), payload_text(), None, None)
        .unwrap();
    builder
        .add_bytes(
            "하위/자료.bin".as_bytes().to_vec(),
            payload_bin(),
            None,
            None,
        )
        .unwrap();
    let archive_path = dir.join("sample.rar");
    std::fs::write(&archive_path, builder.to_bytes().unwrap()).unwrap();
    let dest = dir.join("out");
    let report = extract_rar(&archive_path, &dest, None, &Limits::default()).unwrap();
    assert_eq!(report.entries.len(), 2);
    assert_file_hash(&dest.join("문서.txt"), &payload_text());
    assert_file_hash(&dest.join("하위/자료.bin"), &payload_bin());
}

// ---------- ISO 샘플 직접 제작(최소 ISO9660) ----------

fn dual32(v: u32) -> [u8; 8] {
    let mut b = [0u8; 8];
    b[..4].copy_from_slice(&v.to_le_bytes());
    b[4..].copy_from_slice(&v.to_be_bytes());
    b
}

fn dual16(v: u16) -> [u8; 4] {
    let mut b = [0u8; 4];
    b[..2].copy_from_slice(&v.to_le_bytes());
    b[2..].copy_from_slice(&v.to_be_bytes());
    b
}

fn dir_record(id: &[u8], block: u32, len: u32, is_dir: bool) -> Vec<u8> {
    let rec_len = 33 + id.len() + if id.len().is_multiple_of(2) { 1 } else { 0 };
    let mut r = vec![0u8; rec_len];
    r[0] = rec_len as u8;
    r[2..10].copy_from_slice(&dual32(block));
    r[10..18].copy_from_slice(&dual32(len));
    r[18..25].copy_from_slice(&[125, 1, 1, 0, 0, 0, 0]); // 2025-01-01
    r[25] = if is_dir { 0x02 } else { 0x00 };
    r[28..32].copy_from_slice(&dual16(1));
    r[32] = id.len() as u8;
    r[33..33 + id.len()].copy_from_slice(id);
    r
}

fn make_iso() -> Vec<u8> {
    const BLOCK: usize = 2048;
    let total_sectors = 24u32;
    let mut img = vec![0u8; total_sectors as usize * BLOCK];
    let hello = payload_text()[..1500].to_vec();
    let data = payload_bin();

    // PVD (sector 16)
    let pvd = 16 * BLOCK;
    img[pvd] = 1;
    img[pvd + 1..pvd + 6].copy_from_slice(b"CD001");
    img[pvd + 6] = 1;
    img[pvd + 80..pvd + 88].copy_from_slice(&dual32(total_sectors));
    img[pvd + 120..pvd + 124].copy_from_slice(&dual16(1));
    img[pvd + 124..pvd + 128].copy_from_slice(&dual16(1));
    img[pvd + 128..pvd + 132].copy_from_slice(&dual16(2048));
    img[pvd + 132..pvd + 140].copy_from_slice(&dual32(10));
    img[pvd + 140..pvd + 144].copy_from_slice(&18u32.to_le_bytes()); // L path table
    img[pvd + 148..pvd + 152].copy_from_slice(&19u32.to_be_bytes()); // M path table
    let root_rec = dir_record(&[0], 20, BLOCK as u32, true);
    img[pvd + 156..pvd + 156 + root_rec.len()].copy_from_slice(&root_rec);
    img[pvd + 881] = 1;

    // Terminator (sector 17)
    let term = 17 * BLOCK;
    img[term] = 255;
    img[term + 1..term + 6].copy_from_slice(b"CD001");
    img[term + 6] = 1;

    // Path tables (sector 18 L, 19 M): root 항목 10바이트
    for (sector, be) in [(18usize, false), (19usize, true)] {
        let base = sector * BLOCK;
        img[base] = 1; // 이름 길이
        img[base + 1] = 0; // 확장 속성 길이
        if be {
            img[base + 2..base + 6].copy_from_slice(&20u32.to_be_bytes());
            img[base + 6..base + 8].copy_from_slice(&1u16.to_be_bytes());
        } else {
            img[base + 2..base + 6].copy_from_slice(&20u32.to_le_bytes());
            img[base + 6..base + 8].copy_from_slice(&1u16.to_le_bytes());
        }
        img[base + 8] = 0;
        img[base + 9] = 0;
    }

    // Root dir (sector 20): ., .., HELLO.TXT;1 (21), DOCS (22)
    let mut root = Vec::new();
    root.extend(dir_record(&[0], 20, BLOCK as u32, true));
    root.extend(dir_record(&[1], 20, BLOCK as u32, true));
    root.extend(dir_record(b"HELLO.TXT;1", 21, hello.len() as u32, false));
    root.extend(dir_record(b"DOCS", 22, BLOCK as u32, true));
    img[20 * BLOCK..20 * BLOCK + root.len()].copy_from_slice(&root);

    // HELLO.TXT 데이터 (sector 21)
    img[21 * BLOCK..21 * BLOCK + hello.len()].copy_from_slice(&hello);

    // DOCS dir (sector 22): ., .., DATA.BIN;1 (23)
    let mut docs = Vec::new();
    docs.extend(dir_record(&[0], 22, BLOCK as u32, true));
    docs.extend(dir_record(&[1], 20, BLOCK as u32, true));
    docs.extend(dir_record(b"DATA.BIN;1", 23, BLOCK as u32, false));
    img[22 * BLOCK..22 * BLOCK + docs.len()].copy_from_slice(&docs);

    // DATA.BIN 데이터 (sector 23) — 300KB는 24섹터 이미지에 안 들어가므로 앞부분만 쓴다.
    // (아래 테스트에서 같은 앞부분과 해시를 대조한다)
    let fit = BLOCK; // 마지막 섹터 1개
    img[23 * BLOCK..23 * BLOCK + fit].copy_from_slice(&data[..fit]);
    img
}

#[test]
fn iso_roundtrip() {
    let dir = tmp("iso");
    let image_path = dir.join("sample.iso");
    std::fs::write(&image_path, make_iso()).unwrap();
    let dest = dir.join("out");
    let report = extract_iso(&image_path, &dest, &Limits::default()).unwrap();
    assert!(report.entries.len() >= 3, "{report:?}");
    assert_file_hash(&dest.join("HELLO.TXT"), &payload_text()[..1500]);
    assert_file_hash(&dest.join("DOCS/DATA.BIN"), &payload_bin()[..2048]);
}

// ---------- 방어선 ----------

#[test]
fn safe_join_rejects_escape() {
    let dest = Path::new("/tmp/dest");
    for bad in [
        "../evil.txt",
        "a/../../evil.txt",
        "/etc/passwd",
        "C:\\evil.txt",
        "..\\evil.txt",
        "",
    ] {
        assert!(safe_join(dest, bad).is_err(), "should reject {bad:?}");
    }
    assert!(safe_join(dest, "하위/문서.txt").is_ok());
}

#[test]
fn tar_path_escape_rejected() {
    let dir = tmp("escape");
    // Builder가 .. 경로를 거부하므로 tar 헤더를 원본 바이트로 직접 만든다.
    let data = b"evil";
    let mut header = [0u8; 512];
    header[..11].copy_from_slice(b"../evil.txt");
    header[100..108].copy_from_slice(b"0000644\0");
    header[124..136].copy_from_slice(format!("{:011o}\0", data.len()).as_bytes());
    header[148..156].copy_from_slice(b"        ");
    header[156] = b'0';
    header[257..263].copy_from_slice(b"ustar\0");
    let sum: u32 = header.iter().map(|b| *b as u32).sum();
    header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    let mut bytes = header.to_vec();
    bytes.extend_from_slice(data);
    bytes.resize(1024, 0);
    bytes.resize(2048, 0);
    let result = extract_tar(bytes.as_slice(), &dir.join("out"), None, &Limits::default());
    assert!(result.is_err(), "escape entry must be rejected: {result:?}");
    assert!(!dir.join("evil.txt").exists());
}

#[test]
fn bomb_ratio_and_total_rejected() {
    // 0으로 채운 4MiB를 gzip하면 비율이 수천 배가 된다.
    let dir = tmp("bomb");
    let zeros = vec![0u8; 4 * 1024 * 1024];
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    enc.write_all(&zeros).unwrap();
    let bytes = enc.finish().unwrap();
    let out = dir.join("zeros.bin");
    let result = extract_gz(
        bytes.as_slice(),
        &out,
        Some(bytes.len() as u64),
        &Limits::default(),
    );
    assert!(matches!(result, Err(Error::Bomb(_))), "{result:?}");
    assert!(!out.exists(), "partial bomb output must be removed");

    // 전체 상한 검사(선언 기준).
    let limits = Limits {
        max_total_bytes: 1024,
        ..Limits::default()
    };
    assert!(matches!(
        check_declared(Some(10), 2048, &limits),
        Err(Error::Bomb(_))
    ));
}

#[test]
fn list_tar_and_rar() {
    let bytes = make_tar();
    let listed = list_tar(bytes.as_slice(), None, &Limits::default()).unwrap();
    assert_eq!(listed.len(), 3);
    assert!(listed.iter().any(|e| e.name == "문서.txt" && e.size > 0));
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(&bytes).unwrap();
    let gz = enc.finish().unwrap();
    assert_eq!(
        list_tar_gz(gz.as_slice(), Some(gz.len() as u64), &Limits::default())
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn review20261220_tar_listing_stream_capped() {
    // Listing must not decompress an unbounded stream: with a tiny
    // total limit the stream cap trips instead of listing entries.
    let bytes = make_tar();
    let limits = Limits {
        max_total_bytes: 1024,
        max_entries: 10,
        ..Limits::default()
    };
    assert!(matches!(
        list_tar(bytes.as_slice(), None, &limits),
        Err(Error::Bomb(_))
    ));
    let dir = tmp("tar-stream-cap");
    assert!(matches!(
        extract_tar(bytes.as_slice(), &dir.join("out"), None, &limits),
        Err(Error::Bomb(_))
    ));
}

/// 읽힌 바이트를 세는 0 스트림: tar 헤더 하나 뒤로 끝없이 0을 낸다.
struct CountingZeros<'a> {
    head: &'a [u8],
    read: &'a std::cell::Cell<u64>,
}

impl std::io::Read for CountingZeros<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = if self.head.is_empty() {
            buf.fill(0);
            buf.len()
        } else {
            std::io::Read::read(&mut self.head, buf)?
        };
        self.read.set(self.read.get() + n as u64);
        Ok(n)
    }
}

#[test]
fn tar_listing_stops_at_ratio_before_reading_payload() {
    // 작은 압축 파일이 4GiB 항목을 선언하면, 목록을 읽을 때 데이터를
    // 풀지 않고 헤더에서 바로 끊어야 한다(열기 화면 멈춤 방지).
    let mut header = tar::Header::new_gnu();
    header.set_path("zeros.bin").unwrap();
    header.set_size(4 * 1024 * 1024 * 1024);
    header.set_mode(0o644);
    header.set_cksum();
    let read = std::cell::Cell::new(0u64);
    let reader = CountingZeros {
        head: header.as_bytes(),
        read: &read,
    };
    let result = list_tar(reader, Some(100_000), &Limits::default());
    assert!(matches!(result, Err(Error::Bomb(_))), "{result:?}");
    assert!(read.get() < 1024 * 1024, "read {} bytes", read.get());

    // 비율 안의 정상 고압축 tar.gz는 그대로 나열된다.
    let data = vec![0u8; 900 * 1024];
    let bytes = make_tar_entries(&[("zeros.bin", &data)]);
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    enc.write_all(&bytes).unwrap();
    let gz = enc.finish().unwrap();
    let listed = list_tar_gz(gz.as_slice(), Some(gz.len() as u64), &Limits::default()).unwrap();
    assert_eq!(listed.len(), 1);
}

#[test]
fn review20261220_safe_join_reserved_and_bidi() {
    let dest = Path::new("out");
    for name in ["COM0.txt", "LPT0", "CONIN$", "file\u{202E}exe.txt"] {
        assert!(safe_join(dest, name).is_err(), "{name:?} must be refused");
    }
    assert!(safe_join(dest, "정상.txt").is_ok());
}

// ---------- 선택 해제 (레인 11) ----------

#[test]
fn lane11_tar_selective_writes_only_selected() {
    let dir = tmp("tar-selective");
    let bytes = make_tar();
    let dest = dir.join("out");
    let mut selector = |meta: &EntryMeta<'_>| -> Result<EntryDisposition> {
        if meta.name == "하위/자료.bin" {
            Ok(EntryDisposition::Write)
        } else {
            Ok(EntryDisposition::Skip)
        }
    };
    let report = extract_tar_with_selector(
        bytes.as_slice(),
        &dest,
        Some(bytes.len() as u64),
        &Limits::default(),
        Some(&mut selector),
    )
    .unwrap();
    assert_eq!(report.entries.len(), 1);
    assert_eq!(report.skipped, 2);
    assert_file_hash(&dest.join("하위/자료.bin"), &payload_bin());
    assert!(!dest.join("문서.txt").exists());
    assert!(!dest.join("empty.dat").exists());
}

#[test]
fn lane11_tar_selective_unselected_bomb_and_duplicate_ignored() {
    // 선택하지 않은 거대 선언·중복 항목은 선택 해제를 막지 않는다.
    let dir = tmp("tar-selective-guard");
    let mut builder = tar::Builder::new(Vec::new());
    for (name, data) in [
        ("keep.txt", b"keep".as_slice()),
        ("keep.txt", b"dup".as_slice()),
    ] {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, name, data).unwrap();
    }
    let bytes = builder.into_inner().unwrap();
    let dest = dir.join("out");
    let mut seen = 0;
    let mut selector = |meta: &EntryMeta<'_>| -> Result<EntryDisposition> {
        seen += 1;
        if meta.name == "keep.txt" && seen == 1 {
            Ok(EntryDisposition::Write)
        } else {
            Ok(EntryDisposition::Skip)
        }
    };
    let report = extract_tar_with_selector(
        bytes.as_slice(),
        &dest,
        Some(bytes.len() as u64),
        &Limits::default(),
        Some(&mut selector),
    )
    .unwrap();
    assert_eq!(report.entries.len(), 1);
    assert_eq!(std::fs::read(dest.join("keep.txt")).unwrap(), b"keep");
}

#[test]
fn lane11_rar_selective_solid_writes_only_selected() {
    let dir = tmp("rar-selective");
    let mut builder = rars::Builder::new(rars::ArchiveVersion::Rar50).solid(true);
    builder
        .add_bytes("첫째.txt".as_bytes().to_vec(), payload_text(), None, None)
        .unwrap();
    builder
        .add_bytes("둘째.bin".as_bytes().to_vec(), payload_bin(), None, None)
        .unwrap();
    let archive_path = dir.join("solid.rar");
    std::fs::write(&archive_path, builder.to_bytes().unwrap()).unwrap();
    let dest = dir.join("out");
    let mut selector = |meta: &EntryMeta<'_>| -> Result<EntryDisposition> {
        if meta.name == "둘째.bin" {
            Ok(EntryDisposition::Write)
        } else {
            Ok(EntryDisposition::Skip)
        }
    };
    let report = extract_rar_with_selector(
        &archive_path,
        &dest,
        None,
        &Limits::default(),
        Some(&mut selector),
    )
    .unwrap();
    assert_eq!(report.entries.len(), 1);
    assert_file_hash(&dest.join("둘째.bin"), &payload_bin());
    assert!(!dest.join("첫째.txt").exists());
}

#[test]
fn lane11_iso_selective_writes_only_selected() {
    let dir = tmp("iso-selective");
    let image_path = dir.join("sample.iso");
    std::fs::write(&image_path, make_iso()).unwrap();
    let dest = dir.join("out");
    let mut selector = |meta: &EntryMeta<'_>| -> Result<EntryDisposition> {
        if meta.name == "HELLO.TXT" {
            Ok(EntryDisposition::Write)
        } else {
            Ok(EntryDisposition::Skip)
        }
    };
    let report =
        extract_iso_with_selector(&image_path, &dest, &Limits::default(), Some(&mut selector))
            .unwrap();
    assert_eq!(report.entries.len(), 1);
    assert_file_hash(&dest.join("HELLO.TXT"), &payload_text()[..1500]);
    assert!(!dest.join("DOCS").exists());
}

// ---------- ISO 경계 (레인 20) ----------

#[test]
fn lane20_iso_list_and_entry_limit_boundary() {
    let dir = tmp("iso-list-limit");
    let image_path = dir.join("sample.iso");
    std::fs::write(&image_path, make_iso()).unwrap();
    let listed = list_iso(&image_path, &Limits::default()).unwrap();
    let names: Vec<&str> = listed.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"HELLO.TXT"), "{names:?}");
    assert!(names.contains(&"DOCS/DATA.BIN"), "{names:?}");
    let hello = listed.iter().find(|e| e.name == "HELLO.TXT").unwrap();
    assert_eq!(hello.size, 1500);
    assert!(!hello.is_dir);
    // 상한과 정확히 같으면 통과, 하나 모자라면 폭탄으로 차단.
    let exact = Limits {
        max_entries: listed.len(),
        ..Limits::default()
    };
    assert_eq!(list_iso(&image_path, &exact).unwrap().len(), listed.len());
    let under = Limits {
        max_entries: listed.len() - 1,
        ..Limits::default()
    };
    assert!(matches!(list_iso(&image_path, &under), Err(Error::Bomb(_))));
    assert!(matches!(
        extract_iso(&image_path, &dir.join("out"), &under),
        Err(Error::Bomb(_))
    ));
}

#[test]
fn lane20_iso_declared_size_limit_boundary() {
    let dir = tmp("iso-size-limit");
    let image_path = dir.join("sample.iso");
    std::fs::write(&image_path, make_iso()).unwrap();
    // 선언 합계 = HELLO.TXT 1500 + DATA.BIN 2048 = 3548, 최대 항목 2048.
    let exact = Limits {
        max_total_bytes: 3548,
        max_entry_bytes: 2048,
        ..Limits::default()
    };
    let report = extract_iso(&image_path, &dir.join("exact"), &exact).unwrap();
    assert_eq!(report.total_bytes, 3548);
    let under_total = Limits {
        max_total_bytes: 3547,
        ..Limits::default()
    };
    assert!(matches!(
        extract_iso(&image_path, &dir.join("under-total"), &under_total),
        Err(Error::Bomb(_))
    ));
    assert!(!dir.join("under-total/HELLO.TXT").exists());
    let under_entry = Limits {
        max_entry_bytes: 2047,
        ..Limits::default()
    };
    assert!(matches!(
        extract_iso(&image_path, &dir.join("under-entry"), &under_entry),
        Err(Error::Bomb(_))
    ));
    assert!(!dir.join("under-entry/HELLO.TXT").exists());
}

#[test]
fn lane20_iso_rejects_empty_truncated_and_garbage() {
    let dir = tmp("iso-invalid");
    for (name, bytes) in [
        ("empty.iso", Vec::new()),
        ("short.iso", vec![0u8; 2048]),
        // PVD 섹터(16) 직전에서 잘린 이미지.
        ("truncated.iso", make_iso()[..16 * 2048].to_vec()),
        ("garbage.iso", vec![0xA5u8; 24 * 2048]),
    ] {
        let image_path = dir.join(name);
        std::fs::write(&image_path, &bytes).unwrap();
        assert!(
            list_iso(&image_path, &Limits::default()).is_err(),
            "{name} list"
        );
        assert!(
            extract_iso(
                &image_path,
                &dir.join(format!("{name}-out")),
                &Limits::default()
            )
            .is_err(),
            "{name} extract"
        );
    }
    // 없는 파일은 형식 오류가 아니라 입출력 오류로 구분된다.
    let missing = dir.join("no-such.iso");
    assert!(matches!(
        list_iso(&missing, &Limits::default()),
        Err(Error::Io(_))
    ));
}

#[test]
fn lane20_iso_existing_file_not_overwritten() {
    let dir = tmp("iso-no-overwrite");
    let image_path = dir.join("sample.iso");
    std::fs::write(&image_path, make_iso()).unwrap();
    let dest = dir.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join("HELLO.TXT"), b"keep me").unwrap();
    let result = extract_iso(&image_path, &dest, &Limits::default());
    assert!(matches!(result, Err(Error::UnsafePath(_))), "{result:?}");
    // 계획 단계에서 막히므로 기존 파일 보존 + 다른 항목도 쓰지 않는다.
    assert_eq!(std::fs::read(dest.join("HELLO.TXT")).unwrap(), b"keep me");
    assert!(!dest.join("DOCS").exists());
}

// ---------- 독립 검토 레인 22 FAIL 재현 (레인 24) ----------

#[test]
fn lane24_tar_existing_file_preserved_on_refusal() {
    // 덮어쓰기 거부 시 오류 정리가 기존 원본을 지우면 안 된다.
    let dir = tmp("tar-existing-preserved");
    let dest = dir.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join("문서.txt"), b"keep me").unwrap();
    let bytes = make_tar();
    let result = extract_tar(bytes.as_slice(), &dest, None, &Limits::default());
    assert!(matches!(result, Err(Error::UnsafePath(_))), "{result:?}");
    assert_eq!(
        std::fs::read(dest.join("문서.txt")).unwrap(),
        b"keep me",
        "existing file must survive overwrite refusal"
    );
}

#[test]
fn lane24_writeto_parent_dir_escape_rejected() {
    // WriteTo 대상 dest/../evil.txt는 어휘 접두사가 일치해도 거부해야 한다.
    let dir = tmp("writeto-escape");
    let dest = dir.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    let bytes = make_tar();
    let evil = dest.join("..").join("evil.txt");
    let mut first = true;
    let mut selector = |_meta: &EntryMeta<'_>| -> Result<EntryDisposition> {
        if first {
            first = false;
            Ok(EntryDisposition::WriteTo(evil.clone()))
        } else {
            Ok(EntryDisposition::Skip)
        }
    };
    let result = extract_tar_with_selector(
        bytes.as_slice(),
        &dest,
        None,
        &Limits::default(),
        Some(&mut selector),
    );
    assert!(matches!(result, Err(Error::UnsafePath(_))), "{result:?}");
    assert!(
        !dir.join("evil.txt").exists(),
        "must not write outside dest"
    );
}

#[test]
fn audit20261221_safe_join_83_and_depth() {
    let dest = Path::new("/tmp/dest");
    assert!(safe_join(dest, "PROGRA~1/evil.txt").is_err());
    assert!(safe_join(dest, "LONGFI~1.TXT").is_err());
    assert!(safe_join(dest, &vec!["a"; 65].join("/")).is_err());
    assert!(safe_join(dest, "backup~final.txt").is_ok());
}

// ---------- TAR Skip 바이트 계수 가드 ----------

fn make_tar_entries(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (name, data) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, name, *data).unwrap();
    }
    builder.into_inner().unwrap()
}

#[test]
fn tar_skip_bytes_count_toward_total_guard() {
    // 건너뛴 항목도 디코딩하므로 전체 상한에 계수해야 한다.
    // 쓰기 바이트만 세면 선택 해제 뒤에 폭탄을 숨길 수 있다.
    let dir = tmp("tar-skip-total-guard");
    let skipped = vec![0u8; 2048];
    let bytes = make_tar_entries(&[("keep.txt", b"keep"), ("skip.bin", &skipped)]);
    let dest = dir.join("out");
    let limits = Limits {
        max_total_bytes: 1024,
        ..Limits::default()
    };
    let mut selector = |meta: &EntryMeta<'_>| -> Result<EntryDisposition> {
        if meta.name == "keep.txt" {
            Ok(EntryDisposition::Write)
        } else {
            Ok(EntryDisposition::Skip)
        }
    };
    let result =
        extract_tar_with_selector(bytes.as_slice(), &dest, None, &limits, Some(&mut selector));
    assert!(matches!(result, Err(Error::Bomb(_))), "{result:?}");
    assert!(!dest.join("keep.txt").exists(), "partial output cleaned up");
}

#[test]
fn tar_skip_bytes_count_toward_ratio_guard() {
    // tar.gz에서 건너뛴 고압축 데이터도 비율 가드에 계수해야 한다.
    let dir = tmp("tar-skip-ratio-guard");
    let skipped = vec![0u8; 4 * 1024 * 1024];
    let tar_bytes = make_tar_entries(&[("keep.txt", b"keep"), ("skip.bin", &skipped)]);
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    enc.write_all(&tar_bytes).unwrap();
    let gz = enc.finish().unwrap();
    let dest = dir.join("out");
    let mut selector = |meta: &EntryMeta<'_>| -> Result<EntryDisposition> {
        if meta.name == "keep.txt" {
            Ok(EntryDisposition::Write)
        } else {
            Ok(EntryDisposition::Skip)
        }
    };
    let result = extract_tar_gz_with_selector(
        gz.as_slice(),
        &dest,
        Some(gz.len() as u64),
        &Limits::default(),
        Some(&mut selector),
    );
    assert!(matches!(result, Err(Error::Bomb(_))), "{result:?}");
    assert!(!dest.join("keep.txt").exists(), "partial output cleaned up");
}

#[test]
fn tar_skip_entry_limit_and_link_data_counted() {
    // 항목 상한을 넘는 Skip 항목과, 데이터가 실린 링크 항목도
    // 건너뛰기 전에 가드에 걸려야 한다.
    let dir = tmp("tar-skip-entry-guard");
    let skipped = vec![0u8; 2048];
    let bytes = make_tar_entries(&[("skip.bin", &skipped)]);
    let limits = Limits {
        max_entry_bytes: 1024,
        ..Limits::default()
    };
    let mut selector =
        |_meta: &EntryMeta<'_>| -> Result<EntryDisposition> { Ok(EntryDisposition::Skip) };
    let result = extract_tar_with_selector(
        bytes.as_slice(),
        &dir.join("out"),
        None,
        &limits,
        Some(&mut selector),
    );
    assert!(matches!(result, Err(Error::Bomb(_))), "{result:?}");

    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(tar::EntryType::Symlink);
    header.set_size(skipped.len() as u64);
    header.set_mode(0o777);
    header.set_link_name("target").unwrap();
    header.set_cksum();
    builder
        .append_data(&mut header, "link", skipped.as_slice())
        .unwrap();
    let link_bytes = builder.into_inner().unwrap();
    let total_limits = Limits {
        max_total_bytes: 1024,
        ..Limits::default()
    };
    let result = extract_tar(
        link_bytes.as_slice(),
        &dir.join("link-out"),
        None,
        &total_limits,
    );
    assert!(matches!(result, Err(Error::Bomb(_))), "{result:?}");
}

#[test]
fn tar_skip_report_total_is_written_only() {
    // 가드 계수와 달리 보고서 total_bytes는 실제 쓴 바이트만 센다.
    let dir = tmp("tar-skip-report-total");
    let skipped = vec![0u8; 2048];
    let bytes = make_tar_entries(&[("keep.txt", b"keep"), ("skip.bin", &skipped)]);
    let dest = dir.join("out");
    let mut selector = |meta: &EntryMeta<'_>| -> Result<EntryDisposition> {
        if meta.name == "keep.txt" {
            Ok(EntryDisposition::Write)
        } else {
            Ok(EntryDisposition::Skip)
        }
    };
    let report = extract_tar_with_selector(
        bytes.as_slice(),
        &dest,
        None,
        &Limits::default(),
        Some(&mut selector),
    )
    .unwrap();
    assert_eq!(report.total_bytes, 4);
    assert_eq!(report.skipped, 1);
}

#[test]
fn tar_dir_entry_data_counted() {
    // 데이터가 실린 폴더 항목도 쓰지 않는 바이트를 가드에 계수한다.
    let dir = tmp("tar-dir-data-guard");
    let data = vec![0u8; 2048];
    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(tar::EntryType::Directory);
    header.set_size(data.len() as u64);
    header.set_mode(0o755);
    header.set_cksum();
    builder
        .append_data(&mut header, "folder/", data.as_slice())
        .unwrap();
    let bytes = builder.into_inner().unwrap();
    let limits = Limits {
        max_total_bytes: 1024,
        ..Limits::default()
    };
    let result = extract_tar(bytes.as_slice(), &dir.join("out"), None, &limits);
    assert!(matches!(result, Err(Error::Bomb(_))), "{result:?}");
}
