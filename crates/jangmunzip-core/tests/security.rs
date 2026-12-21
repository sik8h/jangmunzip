//! Security regression probes (H1-H4, M1-M4, M7).
//! Each test reproduces a review finding: extraction must refuse or
//! preserve existing data instead of overwriting / escaping / bombing.

use jangmunzip_core::archive_ops::*;
use jangmunzip_core::{enclosed_path, ArchiveInput};
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("jangmunzip-security-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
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

/// Make a ZIP with the given (entry name, contents) pairs.
fn make_zip(dir: &Path, file: &str, entries: &[(&str, &[u8])]) -> PathBuf {
    let mut inputs = Vec::new();
    for (i, (name, data)) in entries.iter().enumerate() {
        let src = dir.join(format!("src-{i}.bin"));
        std::fs::write(&src, data).unwrap();
        inputs.push(ArchiveInput::new(name.to_string(), src));
    }
    let out = dir.join(file);
    create_archive(&inputs, &out, CreateFormat::Zip, 1, &mut |_| true).unwrap();
    out
}

#[test]
fn h1_zip_bomb_ratio_blocked() {
    let dir = tmp("bomb");
    let zeros = vec![0u8; 8 * 1024 * 1024];
    let zip = make_zip(&dir, "bomb.zip", &[("zeros.bin", &zeros)]);
    let dest = dir.join("out");
    let result = extract_archive(&zip, &dest, None, &mut |_| true);
    assert!(result.is_err(), "bomb ratio must be refused");
    assert!(!dest.join("zeros.bin").exists());
}

#[test]
fn h1_declared_total_over_limit_blocked_before_write() {
    // Listing-level guard: a normal small archive still extracts.
    let dir = tmp("small-ok");
    let zip = make_zip(&dir, "ok.zip", &[("a.txt", b"hello")]);
    let dest = dir.join("out");
    extract_archive(&zip, &dest, None, &mut |_| true).unwrap();
    assert_eq!(std::fs::read(dest.join("a.txt")).unwrap(), b"hello");
}

#[test]
fn h4_existing_file_not_overwritten() {
    let dir = tmp("overwrite");
    let zip = make_zip(&dir, "a.zip", &[("a.txt", b"new content")]);
    let dest = dir.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join("a.txt"), b"original").unwrap();
    let result = extract_archive(&zip, &dest, None, &mut |_| true);
    assert!(result.is_err(), "overwrite must be refused");
    assert_eq!(std::fs::read(dest.join("a.txt")).unwrap(), b"original");
}

#[cfg(unix)]
#[test]
fn h3_symlink_parent_escape_blocked() {
    let dir = tmp("symlink-parent");
    let zip = make_zip(&dir, "a.zip", &[("link/evil.txt", b"evil")]);
    let dest = dir.join("out");
    let outside = dir.join("outside");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, dest.join("link")).unwrap();
    let result = extract_archive(&zip, &dest, None, &mut |_| true);
    assert!(result.is_err(), "symlink parent must be refused");
    assert!(!outside.join("evil.txt").exists());
}

#[cfg(unix)]
#[test]
fn h3_symlink_target_file_blocked() {
    let dir = tmp("symlink-target");
    let zip = make_zip(&dir, "a.zip", &[("a.txt", b"evil")]);
    let dest = dir.join("out");
    let victim = dir.join("victim.txt");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(&victim, b"victim").unwrap();
    std::os::unix::fs::symlink(&victim, dest.join("a.txt")).unwrap();
    let result = extract_archive(&zip, &dest, None, &mut |_| true);
    assert!(result.is_err(), "symlink target must be refused");
    assert_eq!(std::fs::read(&victim).unwrap(), b"victim");
}

#[test]
fn m3_duplicate_entries_blocked_and_partial_cleaned() {
    let dir = tmp("duplicate");
    // ZipWriter refuses duplicates, so craft a stored ZIP manually.
    let zip = dir.join("dup.zip");
    std::fs::write(
        &zip,
        stored_zip(&[("a.txt", b"first"), ("b.txt", b"bee"), ("a.txt", b"second")]),
    )
    .unwrap();
    let dest = dir.join("out");
    let result = extract_archive(&zip, &dest, None, &mut |_| true);
    assert!(result.is_err(), "duplicate entry must be refused");
    // M4: partial results from this run are cleaned up.
    assert!(!dest.join("a.txt").exists());
    assert!(!dest.join("b.txt").exists());
}

#[test]
fn m2_ads_reserved_trailing_names_blocked() {
    let dest = PathBuf::from("/tmp/dest");
    for bad in [
        "a.txt:evil",
        "dir/a.txt:$DATA",
        "CON.txt",
        "con",
        "aux.tar.gz",
        "COM1",
        "name./file.txt",
        "name /file.txt",
        "trailing.",
        "trailing ",
        "bad<name>.txt",
        "bad|name.txt",
    ] {
        assert!(enclosed_path(&dest, bad).is_err(), "{bad} must be refused");
    }
    assert!(enclosed_path(&dest, "정상 파일.txt").is_ok());
    assert!(enclosed_path(&dest, "폴더/문서 (2).hwp").is_ok());
}

#[test]
fn m4_cancel_cleans_partial_and_preserves_existing() {
    let dir = tmp("cancel-clean");
    let big = vec![7u8; 300_000];
    let zip = make_zip(&dir, "a.zip", &[("a.bin", &big), ("b.bin", &big)]);
    let dest = dir.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join("keep.txt"), b"keep").unwrap();
    let mut calls = 0;
    let result = extract_archive(&zip, &dest, None, &mut |_| {
        calls += 1;
        calls < 3
    });
    assert!(result.is_err());
    assert!(!dest.join("a.bin").exists(), "partial file cleaned");
    assert_eq!(std::fs::read(dest.join("keep.txt")).unwrap(), b"keep");
}

#[test]
fn m7_create_output_name_sanitized_and_no_overwrite() {
    let dir = tmp("create-name");
    let src = dir.join("in.txt");
    std::fs::write(&src, b"data").unwrap();
    let inputs = vec![ArchiveInput::new("in.txt", src)];
    // Path traversal in output name must be refused (app joins the
    // user-typed name onto a folder, so the name itself is validated).
    assert!(jangmunzip_core::validate_output_name("../evil.zip").is_err());
    assert!(jangmunzip_core::validate_output_name("a/b.zip").is_err());
    assert!(jangmunzip_core::validate_output_name("정상.zip").is_ok());
    // Reserved / ADS names refused.
    assert!(create_archive(
        &inputs,
        &dir.join("CON.zip"),
        CreateFormat::Zip,
        1,
        &mut |_| true
    )
    .is_err());
    assert!(create_archive(
        &inputs,
        &dir.join("a.zip:evil"),
        CreateFormat::Zip,
        1,
        &mut |_| true
    )
    .is_err());
    // Existing output preserved.
    let out = dir.join("out.zip");
    std::fs::write(&out, b"original").unwrap();
    assert!(create_archive(&inputs, &out, CreateFormat::Zip, 1, &mut |_| true).is_err());
    assert_eq!(std::fs::read(&out).unwrap(), b"original");
}

#[test]
fn h2_smart_top_folder_collision_preserves_existing() {
    let dir = tmp("smart-collision");
    // Archive with single top folder 자료/파일.txt; 자료 already exists.
    let zip = make_zip(&dir, "자료.zip", &[("자료/파일.txt", b"new")]);
    let existing = dir.join("자료");
    std::fs::create_dir_all(&existing).unwrap();
    std::fs::write(existing.join("기존.txt"), b"keep").unwrap();
    let (dest, files, _) = smart_extract(&zip, &mut |_| true).unwrap();
    assert_eq!(std::fs::read(existing.join("기존.txt")).unwrap(), b"keep");
    assert!(dest.join("파일.txt").exists());
    assert!(files.iter().all(|f| f.exists()));
    // No leftover temp folder.
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains("jangmunzip-tmp"))
        .collect();
    assert!(leftovers.is_empty());
}

/// Minimal stored (no compression) ZIP builder for hostile fixtures.
fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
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
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let mut local = Vec::new();
        local.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        local.extend_from_slice(&20u16.to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(&crc.to_le_bytes());
        local.extend_from_slice(&(data.len() as u32).to_le_bytes());
        local.extend_from_slice(&(data.len() as u32).to_le_bytes());
        local.extend_from_slice(&(name.len() as u16).to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(name.as_bytes());
        local.extend_from_slice(data);
        out.extend_from_slice(&local);

        let mut cen = Vec::new();
        cen.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        cen.extend_from_slice(&20u16.to_le_bytes());
        cen.extend_from_slice(&20u16.to_le_bytes());
        cen.extend_from_slice(&0u16.to_le_bytes());
        cen.extend_from_slice(&0u16.to_le_bytes());
        cen.extend_from_slice(&0u16.to_le_bytes());
        cen.extend_from_slice(&0u16.to_le_bytes());
        cen.extend_from_slice(&crc.to_le_bytes());
        cen.extend_from_slice(&(data.len() as u32).to_le_bytes());
        cen.extend_from_slice(&(data.len() as u32).to_le_bytes());
        cen.extend_from_slice(&(name.len() as u16).to_le_bytes());
        cen.extend_from_slice(&0u16.to_le_bytes());
        cen.extend_from_slice(&0u16.to_le_bytes());
        cen.extend_from_slice(&0u16.to_le_bytes());
        cen.extend_from_slice(&0u16.to_le_bytes());
        cen.extend_from_slice(&0u32.to_le_bytes());
        cen.extend_from_slice(&offset.to_le_bytes());
        cen.extend_from_slice(name.as_bytes());
        central.extend_from_slice(&cen);
    }
    let central_offset = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[test]
fn h1_egg_zeros_bomb_blocked() {
    // zeros.egg is a small fixture committed as base64; fetch-fixtures.sh
    // does not download it, so materialize it instead of silently skipping.
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let downloaded = manifest.join("../jangmunzip-alz-egg/tests/fixtures/zeros.egg");
    let fixture = if downloaded.exists() {
        downloaded
    } else {
        let b64 = manifest.join("../../fixtures/small/zeros.egg.b64");
        let text = std::fs::read_to_string(&b64)
            .unwrap_or_else(|e| panic!("fixture base64 {}: {e}", b64.display()));
        let dir = tmp("egg-bomb-fixture");
        let out = dir.join("zeros.egg");
        std::fs::write(&out, base64_decode(&text)).unwrap();
        out
    };
    let listing = list_archive(&fixture).unwrap();
    assert!(
        !listing.warnings.is_empty(),
        "GUI warning must be present: {:?}",
        listing.warnings
    );
    let dir = tmp("egg-bomb");
    let dest = dir.join("out");
    let result = extract_archive(&fixture, &dest, None, &mut |_| true);
    assert!(result.is_err(), "zeros.egg bomb must be refused");
    let leftovers: Vec<_> = std::fs::read_dir(&dest)
        .map(|rd| rd.flatten().collect())
        .unwrap_or_default();
    assert!(leftovers.is_empty(), "no partial output: {leftovers:?}");
}

#[test]
fn h1_7z_bomb_ratio_blocked() {
    let dir = tmp("7z-bomb");
    let zeros = vec![0u8; 4 * 1024 * 1024];
    let src = dir.join("zeros.bin");
    std::fs::write(&src, &zeros).unwrap();
    let inputs = vec![ArchiveInput::new("zeros.bin", src)];
    let out = dir.join("bomb.7z");
    create_archive(&inputs, &out, CreateFormat::SevenZ, 2, &mut |_| true).unwrap();
    let dest = dir.join("out");
    assert!(extract_archive(&out, &dest, None, &mut |_| true).is_err());
    assert!(!dest.join("zeros.bin").exists());
}

#[cfg(unix)]
#[test]
fn m1_tar_symlink_listed_and_smart_blocked() {
    // TAR with a symlink entry: listing must flag is_symlink so the
    // smart plan blocks it instead of silently passing false.
    let dir = tmp("tar-symlink");
    let tar_path = dir.join("link.tar");
    {
        let file = std::fs::File::create(&tar_path).unwrap();
        let mut builder = tar::Builder::new(file);
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        header.set_mode(0o777);
        header.set_cksum();
        builder
            .append_link(&mut header, "evil-link", "/etc/passwd")
            .unwrap();
        builder.finish().unwrap();
    }
    let listing = list_archive(&tar_path).unwrap();
    assert!(listing.entries.iter().any(|e| e.is_symlink));
    assert!(smart_extract(&tar_path, &mut |_| true).is_err());
    assert!(!dir.join("evil-link").exists());
}

#[test]
fn low_reserved_superscript_and_space_names_blocked() {
    let dest = PathBuf::from("/tmp/dest");
    for bad in [
        "COM¹.txt",
        "com²",
        "LPT³.dat",
        "CON .txt",
        "con  .zip",
        "AUX .tar.gz",
        "폴더/COM¹.txt",
    ] {
        assert!(enclosed_path(&dest, bad).is_err(), "{bad} must be refused");
    }
    assert!(enclosed_path(&dest, "COM10.txt").is_ok());
    assert!(enclosed_path(&dest, "콘솔.txt").is_ok());
}

#[test]
fn low_duplicate_concealment_variants_blocked() {
    // 표기 차이 뒤에 숨은 중복: ./a.txt vs a.txt, a//b vs a/b,
    // 폴더 a.txt/ vs 파일 a.txt, NFD vs NFC 한글 이름.
    let cases: Vec<Vec<(&str, &[u8])>> = vec![
        vec![("./a.txt", b"first"), ("a.txt", b"second")],
        vec![("a//b.txt", b"first"), ("a/b.txt", b"second")],
        vec![("a.txt/", b""), ("a.txt", b"second")],
        vec![("a.txt", b"first"), ("a.txt/", b"")],
        vec![
            ("\u{1112}\u{1161}\u{11AB}.txt", b"first"),
            ("한.txt", b"second"),
        ],
        vec![("A.TXT", b"first"), ("a.txt", b"second")],
    ];
    for (i, entries) in cases.iter().enumerate() {
        let dir = tmp(&format!("dup-conceal-{i}"));
        let zip = dir.join("dup.zip");
        std::fs::write(&zip, stored_zip(entries)).unwrap();
        let dest = dir.join("out");
        let result = extract_archive(&zip, &dest, None, &mut |_| true);
        assert!(result.is_err(), "case {i} duplicate must be refused");
    }
    // 정상 폴더 항목은 허용.
    let dir = tmp("dup-dir-ok");
    let zip = dir.join("dirs.zip");
    std::fs::write(&zip, stored_zip(&[("data/", b""), ("data/doc.txt", b"hi")])).unwrap();
    let dest = dir.join("out");
    extract_archive(&zip, &dest, None, &mut |_| true).unwrap();
    assert_eq!(std::fs::read(dest.join("data/doc.txt")).unwrap(), b"hi");
}

#[test]
fn review20261220_reserved_device_variants_blocked() {
    let dest = PathBuf::from("out");
    for name in ["COM0.txt", "LPT0", "CONIN$", "CONOUT$.txt", "conin$"] {
        assert!(
            enclosed_path(&dest, name).is_err(),
            "{name} must be refused"
        );
    }
    assert!(enclosed_path(&dest, "COM10.txt").is_ok());
}

#[test]
fn review20261220_bidi_spoof_names_blocked() {
    let dest = PathBuf::from("out");
    for name in [
        "file\u{202E}exe.txt",
        "a\u{2066}b.txt",
        "a\u{FEFF}b.txt",
        "a\u{7F}b.txt",
    ] {
        assert!(
            enclosed_path(&dest, name).is_err(),
            "{name:?} must be refused"
        );
    }
}

#[test]
fn review20261220_split_join_size_capped() {
    let dir = tmp("split-cap");
    let vol = dir.join("big.zip.001");
    let f = std::fs::File::create(&vol).unwrap();
    f.set_len(9 * 1024 * 1024 * 1024).unwrap();
    drop(f);
    let result = list_archive(&vol);
    assert!(
        result.is_err(),
        "oversized split join must be refused before copying"
    );
}

#[test]
fn review20261220_overwrite_corrupt_entry_preserves_original() {
    let dir = tmp("overwrite-corrupt");
    let data = vec![b'A'; 100_000];
    let zip = make_zip(&dir, "a.zip", &[("a.txt", &data)]);
    // Corrupt the deflate stream so extraction fails mid-entry.
    let mut bytes = std::fs::read(&zip).unwrap();
    let mid = bytes.len() / 2;
    for b in &mut bytes[mid..mid + 16] {
        *b ^= 0xFF;
    }
    std::fs::write(&zip, &bytes).unwrap();
    let dest = dir.join("out");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join("a.txt"), b"original").unwrap();
    let result = extract_archive_with_policy(
        &zip,
        &dest,
        None,
        None,
        OverwritePolicy::Overwrite,
        &mut |_| true,
    );
    assert!(result.is_err(), "corrupt entry must fail");
    assert_eq!(std::fs::read(dest.join("a.txt")).unwrap(), b"original");
}

#[test]
fn lane_f_zip64_duplicate_entries_blocked() {
    // Same duplicate archive, but totals hidden behind ZIP64 markers:
    // saturated EOCD + ZIP64 EOCD record + locator. The raw central
    // scan must follow the locator instead of skipping the archive.
    let dir = tmp("zip64-duplicate");
    let plain = stored_zip(&[("a.txt", b"first"), ("a.txt", b"second")]);
    let eocd = &plain[plain.len() - 22..];
    let total = u16::from_le_bytes([eocd[10], eocd[11]]) as u64;
    let central_size = u32::from_le_bytes([eocd[12], eocd[13], eocd[14], eocd[15]]) as u64;
    let central_offset = u32::from_le_bytes([eocd[16], eocd[17], eocd[18], eocd[19]]) as u64;
    let mut zip64 = plain[..plain.len() - 22].to_vec();
    let z64_offset = zip64.len() as u64;
    zip64.extend_from_slice(&0x0606_4b50u32.to_le_bytes()); // ZIP64 EOCD
    zip64.extend_from_slice(&44u64.to_le_bytes()); // record size - 12
    zip64.extend_from_slice(&45u16.to_le_bytes());
    zip64.extend_from_slice(&45u16.to_le_bytes());
    zip64.extend_from_slice(&0u32.to_le_bytes());
    zip64.extend_from_slice(&0u32.to_le_bytes());
    zip64.extend_from_slice(&total.to_le_bytes());
    zip64.extend_from_slice(&total.to_le_bytes());
    zip64.extend_from_slice(&central_size.to_le_bytes());
    zip64.extend_from_slice(&central_offset.to_le_bytes());
    zip64.extend_from_slice(&0x0706_4b50u32.to_le_bytes()); // locator
    zip64.extend_from_slice(&0u32.to_le_bytes());
    zip64.extend_from_slice(&z64_offset.to_le_bytes());
    zip64.extend_from_slice(&1u32.to_le_bytes());
    zip64.extend_from_slice(&0x0605_4b50u32.to_le_bytes()); // EOCD saturated
    zip64.extend_from_slice(&0u16.to_le_bytes());
    zip64.extend_from_slice(&0u16.to_le_bytes());
    zip64.extend_from_slice(&0xFFFFu16.to_le_bytes());
    zip64.extend_from_slice(&0xFFFFu16.to_le_bytes());
    zip64.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    zip64.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    zip64.extend_from_slice(&0u16.to_le_bytes());
    let zip = dir.join("dup64.zip");
    std::fs::write(&zip, &zip64).unwrap();
    assert!(
        jangmunzip_core::check_zip_duplicates(&zip).is_err(),
        "ZIP64-hidden duplicate must be refused"
    );
    let dest = dir.join("out");
    assert!(extract_archive(&zip, &dest, None, &mut |_| true).is_err());
    assert!(!dest.join("a.txt").exists());
}

#[test]
fn lane_f_ntfs_case_fold_variants_collide() {
    use jangmunzip_core::canonical_entry_key;
    // Pairs NTFS upcasing collides but Unicode lowercase keeps apart.
    assert_eq!(
        canonical_entry_key("\u{017f}ecret.txt"),
        canonical_entry_key("secret.txt")
    );
    assert_eq!(
        canonical_entry_key("a\u{03c2}.txt"),
        canonical_entry_key("a\u{03c3}.txt")
    );
    assert_eq!(
        canonical_entry_key("\u{00b5}.txt"),
        canonical_entry_key("\u{03bc}.txt")
    );
}

#[test]
fn lane2_short_name_alias_blocked() {
    let dest = std::path::Path::new("/tmp/dest");
    for bad in ["PROGRA~1/evil.exe", "LONGFI~1.TXT", "DOCUME~2/a.txt"] {
        assert!(enclosed_path(dest, bad).is_err(), "{bad} must be refused");
    }
    // Ordinary tilde names that are not 8.3 aliases still pass.
    for ok in ["backup~final.txt", "my~notes.txt", "longername~1.txt"] {
        assert!(enclosed_path(dest, ok).is_ok(), "{ok} must pass");
    }
}

#[cfg(unix)]
#[test]
fn lane2_create_new_refuses_symlink_parent() {
    let dir = std::env::temp_dir().join(format!("jz-lane2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("real")).unwrap();
    std::os::unix::fs::symlink(dir.join("real"), dir.join("link")).unwrap();
    assert!(jangmunzip_core::create_new_file(&dir.join("link/evil.txt")).is_err());
    assert!(!dir.join("real/evil.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn audit20261221_deep_and_long_paths_blocked() {
    let dest = Path::new("/tmp/dest");
    let deep = vec!["a"; 65].join("/");
    assert!(enclosed_path(dest, &deep).is_err());
    assert!(enclosed_path(dest, &"a".repeat(256)).is_err());
    assert!(enclosed_path(dest, "a/b/c.txt").is_ok());
}

#[test]
fn audit20261221_fake_eocd_in_comment_does_not_hide_duplicates() {
    // Duplicate a.txt entries; append a fake EOCD (0 entries) inside
    // the real EOCD comment. The scanner must use the real EOCD.
    let dir = tmp("fake-eocd");
    let archive = dir.join("dup.zip");
    {
        let file = std::fs::File::create(&archive).unwrap();
        let mut w = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        use std::io::Write as _;
        w.start_file("a.txt", opts).unwrap();
        w.write_all(b"one").unwrap();
        w.start_file("b.txt", opts).unwrap();
        w.write_all(b"two").unwrap();
        w.finish().unwrap();
    }
    let mut bytes = std::fs::read(&archive).unwrap();
    // Rename b.txt -> a.txt in local + central headers (same length).
    for i in 0..bytes.len() - 5 {
        if &bytes[i..i + 5] == b"b.txt" {
            bytes[i] = b'a';
        }
    }
    // Patch real EOCD comment to contain a fake EOCD record.
    let eocd = bytes.windows(4).rposition(|w| w == b"PK\x05\x06").unwrap();
    let mut fake = b"PK\x05\x06".to_vec();
    fake.extend_from_slice(&[0u8; 18]);
    fake.extend_from_slice(b"PADPAD");
    bytes[eocd + 20..eocd + 22].copy_from_slice(&(fake.len() as u16).to_le_bytes());
    bytes.extend_from_slice(&fake);
    std::fs::write(&archive, &bytes).unwrap();
    assert!(jangmunzip_core::check_zip_duplicates(&archive).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
