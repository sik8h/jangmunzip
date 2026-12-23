//! Competitor CVE-class regression tests (2026-12-20 survey,
//! docs/competitor-update-20261220.md improvement 1).
//!
//! Types other archivers patched in 2026: MoTW not applied to some
//! extensions (ALZip v12.38, Bandizip v8.01), MoTW stripped by
//! filename normalization (Bandizip v7.43, 7-Zip CVE-2026-58052),
//! unicode-space padding / invisible-character filename spoofing,
//! and symlink/hardlink traversal (Bandizip v8.0, v7.42-v7.47).

use jangmunzip_core::archive_ops::{extract_archive, list_archive, smart_extract};
use jangmunzip_core::motw::{is_executable_path, parse_zone_id, propagate_zone};
use jangmunzip_core::{enclosed_path, formats};
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "jangmunzip-competitor-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// --- MoTW: extension coverage (ALZip v12.38 / Bandizip v8.01 type) ---

#[test]
fn motw_covers_active_content_extensions() {
    for name in [
        "setup.exe",
        "lib.dll",
        "run.bat",
        "run.cmd",
        "script.ps1",
        "script.js",
        "script.vbs",
        "script.wsf",
        "setup.msi",
        "screen.scr",
        "legacy.com",
        "app.jar",
        "shortcut.lnk",
        "page.hta",
        "panel.cpl",
        "tweak.reg",
        "driver.inf",
        "macro.docm",
        "macro.xlsm",
        "macro.pptm",
        "setup.msix",
        "setup.appx",
        "disk.iso",
        "disk.img",
        "disk.vhd",
        "pkg.cab",
        "ext.vsix",
        "link.url",
        "help.chm",
        "search.search-ms",
        "tool.py",
        // Review 2026-12-20 evening L1: previously missing active types.
        "script.ps2",
        "console.psc1",
        "console.psc2",
        "scriptlet.sct",
        "scrap.shs",
        "clickonce.appref-ms",
        "macro.xlsb",
        "macro.vsdm",
        "addin.ppam",
        "slide.sldm",
        "access.ade",
        "access.adp",
        "troubleshoot.diagpack",
        "troubleshoot.diagcfg",
        // Nested archives must keep the chain for the next extraction.
        "inner.zip",
        "inner.7z",
        "inner.rar",
        "inner.egg",
        "inner.alz",
        "inner.tar",
        "inner.tgz",
        "inner.tbz2",
        "inner.txz",
        "inner.7z.001",
        "inner.zip.012",
        // Legacy Office, OneNote, Hancom Office, Windows Sandbox.
        "template.dot",
        "template.xlt",
        "addin.xla",
        "note.one",
        "문서.hwp",
        "문서.HWPX",
        "sandbox.wsb",
    ] {
        assert!(
            is_executable_path(Path::new(name)),
            "{name} must be stamped"
        );
    }
    for name in [
        "readme.txt",
        "photo.png",
        "data.json",
        "notes.md",
        "noext",
        "v1.000",
        "a.12",
    ] {
        assert!(
            !is_executable_path(Path::new(name)),
            "{name} must not be stamped"
        );
    }
}

#[test]
fn motw_extension_not_hidden_by_case_or_padding() {
    // Filename normalization must not launder the stamp away
    // (Bandizip v7.43 / 7-Zip CVE-2026-58052 type): case, trailing
    // dots/spaces Windows strips, and unicode-space padding.
    for name in [
        "SETUP.EXE",
        "Setup.Exe",
        "setup.exe.",
        "setup.exe ",
        "setup.exe...",
        "setup.exe. . ",
        "setup.exe\u{00A0}",
        "setup.exe\u{2000}\u{2000}",
        "setup.exe\u{3000}",
        "문서.txt.exe",
        "문서.hwp.exe",
        "dir/sub/setup.exe",
    ] {
        assert!(
            is_executable_path(Path::new(name)),
            "{name:?} must be stamped"
        );
    }
    // A document extension last means it is a document, even with an
    // executable-looking middle component.
    assert!(!is_executable_path(Path::new("setup.exe.txt")));
    assert!(!is_executable_path(Path::new("archive.zip.txt")));
}

#[test]
fn motw_zone_parse_rejects_spoofed_streams() {
    // Only a well-formed [ZoneTransfer] ZoneId counts; a stream that
    // tries to smuggle a lower zone or extra sections must not
    // downgrade the stamp.
    assert_eq!(parse_zone_id(b"[ZoneTransfer]\r\nZoneId=3\r\n"), Some(3));
    assert_eq!(parse_zone_id(b"[ZoneTransfer]\r\nZoneId=4\r\n"), Some(4));
    assert_eq!(parse_zone_id(b"[Other]\r\nZoneId=3\r\n"), None);
    assert_eq!(parse_zone_id(b"[ZoneTransfer]\r\nZoneId=5\r\n"), None);
    assert_eq!(parse_zone_id(b"[ZoneTransfer]\r\nZoneId=-1\r\n"), None);
    assert_eq!(parse_zone_id(b"[ZoneTransfer]\r\nZoneId=3junk\r\n"), None);
    // First ZoneId wins; a later duplicate cannot rewrite it.
    assert_eq!(
        parse_zone_id(b"[ZoneTransfer]\r\nZoneId=3\r\nZoneId=0\r\n"),
        Some(3)
    );
    let files = vec![
        PathBuf::from("a.exe"),
        PathBuf::from("b.lnk"),
        PathBuf::from("c.iso"),
        PathBuf::from("d.txt"),
        PathBuf::from("e.png"),
    ];
    assert_eq!(propagate_zone(3, &files), 3);
}

// --- Filename spoofing: unicode padding / invisible characters ---

#[test]
fn unicode_padding_and_invisible_names_blocked() {
    let dest = Path::new("out");
    for bad in [
        // Zero-width / format characters hide the real extension.
        "file\u{200B}.exe",
        "file\u{200C}exe.txt",
        "file\u{200D}.txt",
        "file\u{2060}.exe",
        "file\u{00AD}.exe",
        "file\u{061C}.exe",
        // Unicode-space padding pushes the real extension off-screen
        // or mimics a trailing-space strip.
        "문서.txt\u{2000}\u{2000}\u{2000}.exe",
        "file.exe\u{00A0}",
        "file.exe\u{3000}",
        "file\u{00A0}.exe",
        "file.\u{2003}exe",
        "폴더\u{2000}\u{2000}/evil.exe",
        // Bidi controls (already covered, pinned here as CVE class).
        "file\u{202E}txt.exe",
        "file\u{2066}exe.txt",
    ] {
        assert!(enclosed_path(dest, bad).is_err(), "{bad:?} must be refused");
        assert!(
            formats::safe_join(dest, bad).is_err(),
            "{bad:?} must be refused by formats"
        );
    }
    // Ordinary Korean names with single ASCII spaces still pass.
    for ok in ["정상 파일.txt", "폴더/문서 (2).hwp", "보고서 최종본.pdf"] {
        assert!(enclosed_path(dest, ok).is_ok(), "{ok} must pass");
        assert!(formats::safe_join(dest, ok).is_ok(), "{ok} must pass");
    }
}

#[test]
fn ascii_and_filler_padding_blocked() {
    // Review 2026-12-20 evening M1: the unicode-space rule left the
    // same spoof open via ASCII spaces and blank-looking filler /
    // invisible characters. Both path checks must refuse these.
    let dest = Path::new("out");
    let bad_owned: Vec<String> = vec![
        format!("문서.txt{}.exe", " ".repeat(30)),
        "문서.txt     .exe".to_string(),
        "문서.txt .exe".to_string(),
        "a  b.exe".to_string(),
        format!("문서.txt{}.exe", "\u{2800}".repeat(30)),
        format!("문서.txt{}.exe", "\u{3164}".repeat(30)),
        format!("문서.txt{}.exe", "\u{115F}".repeat(30)),
        format!("문서.txt{}.exe", "\u{FFA0}".repeat(30)),
        "file\u{2800}.exe".to_string(),
        "file\u{3164}.exe".to_string(),
        "setup.exe\u{3164}".to_string(),
        "setup.exe\u{2800}".to_string(),
        "file\u{FE0F}.exe".to_string(),
        "file\u{034F}.exe".to_string(),
        "file\u{17B4}.exe".to_string(),
        "file\u{FFFC}.exe".to_string(),
        "setup.exe\u{FE0F}".to_string(),
        "file.\u{FE0F}exe".to_string(),
    ];
    for bad in &bad_owned {
        assert!(enclosed_path(dest, bad).is_err(), "{bad:?} must be refused");
        assert!(
            formats::safe_join(dest, bad).is_err(),
            "{bad:?} must be refused by formats"
        );
    }
    // Single internal spaces / variation selectors away from the dot
    // stay usable (emoji presentation, ordinary spaced names).
    for ok in [
        "정상 파일.txt",
        "하트\u{2764}\u{FE0F}.png",
        "보고서 최종본.pdf",
    ] {
        assert!(enclosed_path(dest, ok).is_ok(), "{ok:?} must pass");
        assert!(formats::safe_join(dest, ok).is_ok(), "{ok:?} must pass");
    }
    // MoTW stamp check also sees through trailing filler/invisible
    // padding if such a file somehow already exists on disk.
    for name in [
        "setup.exe\u{3164}",
        "setup.exe\u{2800}",
        "setup.exe\u{FE0F}",
    ] {
        assert!(
            is_executable_path(Path::new(name)),
            "{name:?} must be stamped"
        );
    }
}

// --- Symlink / hardlink traversal (Bandizip v8.0, v7.42-v7.47 type) ---

#[cfg(unix)]
#[test]
fn tar_symlink_then_file_through_link_stays_inside() {
    let dir = tmp("tar-symlink-through");
    let outside = dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let tar_path = dir.join("evil.tar");
    {
        let file = std::fs::File::create(&tar_path).unwrap();
        let mut builder = tar::Builder::new(file);
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        header.set_mode(0o777);
        header.set_cksum();
        builder.append_link(&mut header, "link", &outside).unwrap();
        let data = b"evil";
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(&mut header, "link/evil.txt", &data[..])
            .unwrap();
        builder.finish().unwrap();
    }
    let listing = list_archive(&tar_path).unwrap();
    assert!(listing.entries.iter().any(|e| e.is_symlink));
    // Smart extract refuses archives containing links outright.
    assert!(smart_extract(&tar_path, &mut |_| true).is_err());
    // Plain extract never creates the link and never writes outside.
    let dest = dir.join("out");
    let _ = extract_archive(&tar_path, &dest, None, &mut |_| true);
    assert!(!outside.join("evil.txt").exists(), "must not escape dest");
    if let Ok(md) = std::fs::symlink_metadata(dest.join("link")) {
        assert!(!md.file_type().is_symlink(), "link must not be created");
    }
}

#[cfg(unix)]
#[test]
fn tar_hardlink_to_outside_file_not_created() {
    let dir = tmp("tar-hardlink");
    let victim = dir.join("victim.txt");
    std::fs::write(&victim, b"victim").unwrap();
    let tar_path = dir.join("evil.tar");
    {
        let file = std::fs::File::create(&tar_path).unwrap();
        let mut builder = tar::Builder::new(file);
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Link);
        header.set_size(0);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_link(&mut header, "stolen.txt", &victim)
            .unwrap();
        builder.finish().unwrap();
    }
    let listing = list_archive(&tar_path).unwrap();
    assert!(
        listing.entries.iter().any(|e| e.is_symlink),
        "hardlink must be flagged like a symlink"
    );
    assert!(smart_extract(&tar_path, &mut |_| true).is_err());
    let dest = dir.join("out");
    let _ = extract_archive(&tar_path, &dest, None, &mut |_| true);
    assert!(
        !dest.join("stolen.txt").exists(),
        "hardlink must not be created"
    );
    assert_eq!(std::fs::read(&victim).unwrap(), b"victim");
}

/// Stored ZIP with per-entry unix mode, for symlink-entry fixtures.
fn stored_zip_with_modes(entries: &[(&str, &[u8], u32)]) -> Vec<u8> {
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
    for (name, data, mode) in entries {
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
        cen.extend_from_slice(&((3u16 << 8) | 20).to_le_bytes()); // unix creator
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
        cen.extend_from_slice(&(mode << 16).to_le_bytes());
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

#[cfg(unix)]
#[test]
fn zip_symlink_entry_then_file_through_link_blocked() {
    let dir = tmp("zip-symlink-through");
    let outside = dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let zip = dir.join("evil.zip");
    std::fs::write(
        &zip,
        stored_zip_with_modes(&[
            ("link", outside.to_string_lossy().as_bytes(), 0o120777),
            ("link/evil.txt", b"evil", 0o100644),
        ]),
    )
    .unwrap();
    let dest = dir.join("out");
    assert!(
        extract_archive(&zip, &dest, None, &mut |_| true).is_err(),
        "symlink entry must abort extraction"
    );
    assert!(!outside.join("evil.txt").exists(), "must not escape dest");
    assert!(
        std::fs::symlink_metadata(dest.join("link")).is_err(),
        "link must not be created"
    );
}
