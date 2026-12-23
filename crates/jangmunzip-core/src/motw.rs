//! Mark of the Web (MoTW) propagation.
//!
//! When an archive was downloaded from the internet, Windows stamps it
//! with a `Zone.Identifier` alternate data stream. If extraction drops
//! that stamp, SmartScreen / Office Protected View no longer see the
//! extracted executables as internet-origin files (the CVE-2025-0411 /
//! CVE-2025-29864 / CVE-2025-33027 class of bugs). This module reads
//! the archive's zone and re-applies it to extracted executable files.
//!
//! This is deliberately separate from the ADS *blocking* policy in
//! path validation: archive entries may never name an ADS
//! (`a.txt:evil` is rejected), while here we write exactly one
//! well-known stream (`:Zone.Identifier`) to files we just extracted,
//! with content we construct ourselves from a parsed zone id. Entry
//! names never reach this code.
//!
//! Only the zone id is propagated, not `RefererUrl`/`HostUrl`, so the
//! download source is not copied onto every extracted file.
//! Propagation is best-effort: any failure is ignored and never fails
//! the extraction itself.

use std::path::Path;

/// Extensions Windows treats as executable / active content. Only
/// these get the stamp; stamping every extracted file would slow
/// large extractions and surprise users with warnings on documents
/// that Explorer would not warn about anyway. Office documents are
/// included because Protected View keys off the same stream.
const EXECUTABLE_EXTENSIONS: &[&str] = &[
    "exe",
    "dll",
    "bat",
    "cmd",
    "ps1",
    "ps2",
    "psm1",
    "psd1",
    "psc1",
    "psc2",
    "js",
    "jse",
    "vbs",
    "vbe",
    "wsf",
    "wsh",
    "msi",
    "msp",
    "scr",
    "com",
    "jar",
    "lnk",
    "hta",
    "cpl",
    "reg",
    "doc",
    "docm",
    "xls",
    "xlsm",
    "ppt",
    "pptm",
    "dotm",
    "xltm",
    "potm",
    // Macro-capable Office formats beyond the common four
    // (review 2026-12-20 evening L1).
    "xlsb",
    "xlam",
    "ppsm",
    "ppam",
    "sldm",
    "vsdm",
    "vstm",
    "ade",
    "adp",
    "accde",
    "accdr",
    // Installers / packages / mountable images (mounting an unstamped
    // ISO drops the stamp for everything inside it).
    "msix",
    "msixbundle",
    "appx",
    "appxbundle",
    "iso",
    "img",
    "vhd",
    "vhdx",
    "cab",
    "vsix",
    "application",
    "xbap",
    "xaml",
    "gadget",
    "jnlp",
    "crx",
    // Other Windows active-content / shell-executed types.
    "scf",
    "sct",
    "shs",
    "appref-ms",
    "diagpack",
    "diagcfg",
    "url",
    "chm",
    "hlp",
    "inf",
    "ins",
    "isp",
    "msc",
    "pif",
    "mht",
    "mhtml",
    "library-ms",
    "settingcontent-ms",
    "search-ms",
    "diagcab",
    "iqy",
    "slk",
    "xll",
    "addin",
    "mde",
    "nsh",
    "shb",
    "sfx",
    "theme",
    "vb",
    "vxd",
    "wsc",
    "xnk",
    "py",
    "pyw",
    "rb",
    "pl",
    // Nested archives: stamp them so the chain survives the next
    // extraction instead of laundering the origin away.
    "zip",
    "7z",
    "rar",
    "egg",
    "alz",
    "tar",
    "gz",
    "bz2",
    "xz",
    "zst",
    "tgz",
    "lzh",
    "ace",
    "arj",
    // Macro-free Office / document / web active content: Protected
    // View and browser warnings key off the same stamp.
    "docx",
    "xlsx",
    "pptx",
    "dotx",
    "xltx",
    "potx",
    "rtf",
    "pdf",
    "htm",
    "html",
    "svg",
    "xml",
    "xsl",
    "odt",
    "ods",
    "odp",
    // Attachment Manager high-risk / installer / config types.
    "mst",
    "msu",
    "ppkg",
    "appinstaller",
    "eappx",
    "emsix",
    "sys",
    "ocx",
    "ax",
    "app",
    "bas",
    "cdxml",
    "ps1xml",
    "ps2xml",
    "pssc",
    "msh",
    "msh1",
    "msh2",
    "cer",
    "crt",
    "der",
    "rdp",
    "themepack",
    "deskthemepack",
    "searchconnector-ms",
    "wim",
    "esd",
    "dmg",
    "air",
    "xap",
    "deploy",
    "prf",
    "mdb",
    "mda",
    "mdt",
    "mdw",
    "mdz",
    "mad",
    "maf",
    "mag",
    "mam",
    "maq",
    "mar",
    "mas",
    "mat",
    "mau",
    "mav",
    "maw",
    // Legacy / add-in Office formats, OneNote sections (a common macro
    // replacement carrier) and Hancom Office documents.
    "dot",
    "wbk",
    "xla",
    "xlm",
    "xlt",
    "xlw",
    "pot",
    "ppa",
    "pps",
    "ppsx",
    "pub",
    "one",
    "onepkg",
    "hwp",
    "hwpx",
    "hwt",
    "hml",
    "cell",
    "show",
    // Windows Sandbox configuration: runs a logon command when opened.
    "wsb",
    // Short names of compressed tar archives.
    "tbz",
    "tbz2",
    "txz",
    "tzst",
    "lha",
];

/// Split archive volume (`name.7z.001`). Volumes are nested archives too:
/// opening one reassembles the set, and the zone is read from that volume.
fn is_split_volume_extension(ext: &str) -> bool {
    ext.len() == 3 && ext.bytes().all(|b| b.is_ascii_digit()) && ext != "000"
}

/// True if `path` names a file type that should inherit the archive's
/// Mark of the Web. Extension match is case-insensitive; a trailing
/// dot or space (which Windows strips) does not hide the extension.
pub fn is_executable_path(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    // Trailing dots/spaces Windows strips, plus unicode-space,
    // blank-filler, and invisible padding, must not hide the
    // extension from the stamp check.
    let name = name.trim_end_matches(|c: char| {
        c == '.'
            || c.is_whitespace()
            || matches!(c, '\u{2800}' | '\u{3164}' | '\u{115F}' | '\u{1160}' | '\u{FFA0}'
                | '\u{FE00}'..='\u{FE0F}' | '\u{034F}' | '\u{17B4}' | '\u{17B5}'
                | '\u{FFFC}' | '\u{200B}'..='\u{200F}' | '\u{FEFF}')
    });
    let Some((_, ext)) = name.rsplit_once('.') else {
        return false;
    };
    is_split_volume_extension(ext)
        || EXECUTABLE_EXTENSIONS
            .iter()
            .any(|e| ext.eq_ignore_ascii_case(e))
}

/// Parse a `Zone.Identifier` stream body and return its zone id
/// (0=local, 1=intranet, 2=trusted, 3=internet, 4=restricted).
/// Returns `None` for anything malformed; oversized input is rejected
/// so a hostile stream cannot make us copy arbitrary content.
pub fn parse_zone_id(stream: &[u8]) -> Option<u32> {
    if stream.len() > 65_536 {
        return None;
    }
    // Streams are normally plain ASCII, occasionally UTF-16LE with BOM
    // when written by other tools.
    let text: String = if stream.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = stream[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16(&units).ok()?
    } else {
        String::from_utf8_lossy(stream.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(stream))
            .into_owned()
    };
    let mut in_zone_transfer = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_zone_transfer = line.eq_ignore_ascii_case("[ZoneTransfer]");
            continue;
        }
        if !in_zone_transfer {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            if key.trim().eq_ignore_ascii_case("ZoneId") {
                // A malformed first ZoneId must not hide a later
                // valid one; keep scanning.
                if let Ok(zone) = value.trim().parse::<u32>() {
                    if zone <= 4 {
                        return Some(zone);
                    }
                }
            }
        }
    }
    None
}

/// Stream body we write. Constructed from the parsed zone id only —
/// never a copy of the source stream. Only the Windows writer (and
/// tests) use it, so gate it to avoid dead code elsewhere.
#[cfg(any(windows, test))]
fn zone_stream_body(zone_id: u32) -> String {
    format!("[ZoneTransfer]\r\nZoneId={zone_id}\r\n")
}

/// Read the archive's zone id from its `Zone.Identifier` stream.
/// `None` on non-Windows, when the stream is absent, or when it does
/// not parse. Only internet (3) and restricted (4) zones propagate;
/// local/intranet/trusted archives need no stamp.
pub fn archive_zone_id(archive: &Path) -> Option<u32> {
    let stream = read_zone_stream(archive)?;
    let zone = parse_zone_id(&stream)?;
    (zone >= 3).then_some(zone)
}

#[cfg(windows)]
fn read_zone_stream(archive: &Path) -> Option<Vec<u8>> {
    // The ADS path syntax works through the standard file APIs.
    // A missing stream surfaces as NotFound, which is the common case.
    use std::io::Read;
    let file = std::fs::File::open(format!("{}:Zone.Identifier", archive.display())).ok()?;
    let mut buf = Vec::new();
    file.take(65_537).read_to_end(&mut buf).ok()?;
    Some(buf)
}

#[cfg(not(windows))]
fn read_zone_stream(_archive: &Path) -> Option<Vec<u8>> {
    None
}

#[cfg(windows)]
fn write_zone_stream(file: &Path, zone_id: u32) -> std::io::Result<()> {
    std::fs::write(
        format!("{}:Zone.Identifier", file.display()),
        zone_stream_body(zone_id),
    )
}

#[cfg(not(windows))]
fn write_zone_stream(_file: &Path, _zone_id: u32) -> std::io::Result<()> {
    Ok(())
}

/// Apply `zone_id` to every extracted executable file. Returns how
/// many files were stamped. Best-effort: per-file failures (read-only
/// volume, FAT32 without ADS support, ...) are skipped silently.
pub fn propagate_zone(zone_id: u32, extracted: &[std::path::PathBuf]) -> usize {
    let mut stamped = 0;
    for file in extracted {
        if is_executable_path(file) && write_zone_stream(file, zone_id).is_ok() {
            stamped += 1;
        }
    }
    stamped
}

/// Convenience wrapper: read the archive's zone and propagate it.
/// No-op (returns 0) when the archive carries no internet stamp.
pub fn propagate_from_archive(archive: &Path, extracted: &[std::path::PathBuf]) -> usize {
    match archive_zone_id(archive) {
        Some(zone) => propagate_zone(zone, extracted),
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn parses_standard_stream() {
        assert_eq!(
            parse_zone_id(b"[ZoneTransfer]\r\nZoneId=3\r\nRefererUrl=https://example.com/\r\n"),
            Some(3)
        );
        assert_eq!(parse_zone_id(b"[ZoneTransfer]\nZoneId=4\n"), Some(4));
        assert_eq!(parse_zone_id(b"[zonetransfer]\nzoneid = 3 \n"), Some(3));
    }

    #[test]
    fn parses_utf16_stream() {
        let mut stream = vec![0xFF, 0xFE];
        for unit in "[ZoneTransfer]\r\nZoneId=3\r\n".encode_utf16() {
            stream.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(parse_zone_id(&stream), Some(3));
    }

    #[test]
    fn rejects_malformed_streams() {
        assert_eq!(parse_zone_id(b""), None);
        assert_eq!(parse_zone_id(b"ZoneId=3\r\n"), None); // no section
        assert_eq!(parse_zone_id(b"[ZoneTransfer]\r\nZoneId=9\r\n"), None);
        assert_eq!(parse_zone_id(b"[ZoneTransfer]\r\nZoneId=abc\r\n"), None);
        assert_eq!(parse_zone_id(&vec![b'x'; 65_537]), None);
    }

    #[test]
    fn executable_extensions() {
        for name in [
            "setup.exe",
            "SETUP.EXE",
            "run.bat",
            "a.ps1",
            "x.msi",
            "y.lnk",
            "z.jar",
            "macro.docm",
            "trailing.exe.",
            "trailing.exe ",
            "disk.iso",
            "nested.zip",
            "setup.msix",
            "link.url",
            "inner.egg",
        ] {
            assert!(is_executable_path(Path::new(name)), "{name}");
        }
        for name in ["readme.txt", "photo.png", "noext", "data.json"] {
            assert!(!is_executable_path(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn body_contains_only_zone() {
        assert_eq!(zone_stream_body(3), "[ZoneTransfer]\r\nZoneId=3\r\n");
    }

    #[test]
    fn propagate_counts_only_executables() {
        // On non-Windows the write is a no-op success, so this pins
        // the filtering; on Windows it stamps real files if present.
        let files = vec![
            PathBuf::from("a.exe"),
            PathBuf::from("b.txt"),
            PathBuf::from("c.dll"),
        ];
        assert_eq!(propagate_zone(3, &files), 2);
    }

    #[cfg(windows)]
    #[test]
    fn windows_stream_roundtrip() {
        let dir = std::env::temp_dir().join(format!("jangmunzip-motw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("dl.zip");
        let exe = dir.join("setup.exe");
        std::fs::write(&archive, b"zip").unwrap();
        std::fs::write(&exe, b"MZ").unwrap();
        std::fs::write(
            format!("{}:Zone.Identifier", archive.display()),
            "[ZoneTransfer]\r\nZoneId=3\r\nRefererUrl=https://example.com/\r\n",
        )
        .unwrap();
        assert_eq!(archive_zone_id(&archive), Some(3));
        assert_eq!(propagate_from_archive(&archive, &[exe.clone()]), 1);
        let stamped = std::fs::read(format!("{}:Zone.Identifier", exe.display())).unwrap();
        assert_eq!(parse_zone_id(&stamped), Some(3));
        // RefererUrl must not be copied.
        assert!(!String::from_utf8_lossy(&stamped).contains("example.com"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
