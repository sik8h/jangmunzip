//! JangmunZip core library: archive codecs + Korean filename recovery.
//! UI-free so the same core can back the GUI, a CLI, and tests.

pub mod archive_ops;
pub mod filename;
pub mod motw;

/// ALZ/EGG extraction (B2 lane).
pub use jangmunzip_alz_egg as alz_egg;
/// AZO decoder (xunazo port, zlib license).
pub use jangmunzip_azo as azo;
/// RAR/TAR/GZ/XZ/BZ2/ZST/ISO extraction (C2 lane).
pub use jangmunzip_formats as formats;
/// LEA block cipher (KS X 3246, clean-room).
pub use jangmunzip_lea as lea;
/// Windows shell integration planning (D2 lane).
pub use jangmunzip_shell as shell;
pub mod sevenz_ops;
pub mod zip_ops;

use std::fmt;
use std::path::PathBuf;

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Zip(String),
    SevenZ(String),
    /// Entry path would escape the extraction directory.
    UnsafePath(String),
    /// Archive bomb guard tripped (total / entry / ratio / count limit).
    Bomb(String),
    /// Target already exists; extraction never overwrites existing data.
    AlreadyExists(String),
    /// Archive is encrypted and no password was supplied (UI should prompt).
    PasswordRequired,
    /// Supplied password failed verification.
    WrongPassword,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "io error: {e}"),
            Error::Zip(m) => write!(f, "zip error: {m}"),
            Error::SevenZ(m) => write!(f, "7z error: {m}"),
            Error::UnsafePath(p) => write!(f, "unsafe entry path: {p}"),
            Error::Bomb(m) => write!(f, "archive bomb guard: {m}"),
            Error::AlreadyExists(p) => {
                write!(f, "같은 이름의 파일이 이미 있어 덮어쓰지 않았습니다: {p}")
            }
            Error::PasswordRequired => write!(f, "암호가 걸린 파일입니다. 비밀번호가 필요합니다"),
            Error::WrongPassword => write!(f, "비밀번호가 맞지 않습니다"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// One file to put into an archive: name inside the archive + source path.
#[derive(Debug, Clone)]
pub struct ArchiveInput {
    pub name: String,
    pub source: PathBuf,
}

impl ArchiveInput {
    pub fn new(name: impl Into<String>, source: impl Into<PathBuf>) -> Self {
        Self {
            name: name.into(),
            source: source.into(),
        }
    }
}

/// True for blank/invisible padding that spoofs the extension:
/// leading/trailing, next to a dot, or a run of two or more
/// blank-looking characters. Covers ASCII space, unicode spaces,
/// and blank-rendering fillers (U+2800 braille blank, U+3164 /
/// U+115F / U+1160 / U+FFA0 Hangul fillers), plus invisible
/// characters (variation selectors, U+034F, U+17B4/U+17B5, U+FFFC)
/// when they sit next to a dot or at either end. A single internal
/// space, or a variation selector inside an emoji name, still
/// passes. Keep in sync with formats::safe_join.
fn unicode_space_padding(part: &str) -> bool {
    fn is_blank(c: char) -> bool {
        matches!(
            c,
            ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'
                ..='\u{200A}'
                    | '\u{202F}'
                    | '\u{205F}'
                    | '\u{3000}'
                    | '\u{2800}'
                    | '\u{3164}'
                    | '\u{115F}'
                    | '\u{1160}'
                    | '\u{FFA0}'
        )
    }
    fn is_invisible(c: char) -> bool {
        matches!(c, '\u{FE00}'..='\u{FE0F}' | '\u{034F}' | '\u{17B4}' | '\u{17B5}'
            | '\u{FFFC}' | '\u{180B}'..='\u{180D}' | '\u{E0100}'..='\u{E01EF}')
    }
    let chars: Vec<char> = part.chars().collect();
    chars.iter().enumerate().any(|(i, &c)| {
        let at_edge = i == 0 || i + 1 == chars.len();
        let next_to_dot =
            (i > 0 && chars[i - 1] == '.') || (i + 1 < chars.len() && chars[i + 1] == '.');
        if is_blank(c) {
            at_edge
                || next_to_dot
                || (i > 0 && is_blank(chars[i - 1]))
                || (i + 1 < chars.len() && is_blank(chars[i + 1]))
        } else if is_invisible(c) {
            // A variation selector after an emoji/symbol base (e.g.
            // heart + U+FE0F before ".png") is ordinary presentation,
            // not spoofing; after a letter/digit or after the dot it
            // hides where the extension really starts.
            let is_selector = matches!(c, '\u{FE00}'..='\u{FE0F}'
                | '\u{180B}'..='\u{180D}' | '\u{E0100}'..='\u{E01EF}');
            let emoji_presentation = is_selector
                && i > 0
                && i + 1 < chars.len()
                && chars[i + 1] == '.'
                && !chars[i - 1].is_alphanumeric();
            (at_edge || next_to_dot) && !emoji_presentation
        } else {
            false
        }
    })
}

/// Validate one path component against Windows rules that enable
/// traversal or aliasing tricks: ADS colon (`a.txt:evil`), reserved
/// device names (`CON`, `aux.tar.gz`, `COM1`), trailing dot/space
/// (silently stripped by Windows, causing collisions), control and
/// shell-reserved characters.
pub fn validate_component(part: &str) -> Result<()> {
    let bad = part.is_empty()
        || part == "."
        || part == ".."
        || part.ends_with('.')
        || part.ends_with(' ')
        || part.chars().any(|c| {
            matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*')
                    || (c as u32) < 0x20
                    || c == '\u{7F}'
                    // Bidi controls / BOM spoof the displayed extension
                    // (e.g. "file<RLO>exe.txt" renders as "filetxt.exe").
                    || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
                        | '\u{2060}'..='\u{2069}' | '\u{FEFF}' | '\u{00AD}'
                        | '\u{061C}' | '\u{180E}')
        })
        // Blank/invisible padding spoofs the extension (pushes it
        // off-screen or mimics a stripped trailing space), a
        // competitor CVE class. A single internal space in an
        // ordinary name still passes.
        || unicode_space_padding(part);
    if bad {
        return Err(Error::UnsafePath(part.to_string()));
    }
    // Windows also treats "CON .txt" (space before the dot) and the
    // superscript forms COM¹/COM²/COM³, LPT¹/LPT²/LPT³ as reserved
    // device names, so normalize before comparing.
    let stem = part.split('.').next().unwrap_or(part);
    let upper: String = stem
        .trim_end_matches([' ', '.'])
        .chars()
        .map(|c| match c {
            '¹' => '1',
            '²' => '2',
            '³' => '3',
            other => other,
        })
        .collect::<String>()
        .to_uppercase();
    let reserved = matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "CONIN$"
            | "CONOUT$"
            | "COM0"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT0"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if reserved {
        return Err(Error::UnsafePath(part.to_string()));
    }
    // 8.3 short-name alias (PROGRA~1, LONGFI~1.TXT): on Windows this
    // can resolve into an existing folder/file inside dest under a
    // different long name, bypassing duplicate/overwrite checks.
    if let Some((head, tail)) = stem.rsplit_once('~') {
        if !head.is_empty()
            && head.chars().count() <= 6
            && !tail.is_empty()
            && tail.chars().all(|c| c.is_ascii_digit())
        {
            return Err(Error::UnsafePath(part.to_string()));
        }
    }
    Ok(())
}

/// Validate a user-supplied output file name (single component only).
pub fn validate_output_name(name: &str) -> Result<()> {
    if name.contains('/') || name.contains('\\') {
        return Err(Error::UnsafePath(name.to_string()));
    }
    validate_component(name)
}

/// Join an archive entry name onto `dest`, rejecting absolute paths, drive
/// letters, and `..` escapes (Zip Slip). Backslashes are treated as
/// separators because Windows-made archives use them. Every component
/// also passes [`validate_component`] (ADS/reserved/trailing tricks).
pub fn enclosed_path(dest: &std::path::Path, entry_name: &str) -> Result<PathBuf> {
    let normalized = entry_name.replace('\\', "/");
    if normalized.len() > 4096 {
        return Err(Error::UnsafePath(entry_name.to_string()));
    }
    let mut out = dest.to_path_buf();
    let mut any = false;
    let mut depth = 0usize;
    for part in normalized.split('/') {
        match part {
            "" | "." => continue,
            _ => {
                depth += 1;
                if depth > 64 || part.chars().count() > 255 {
                    return Err(Error::UnsafePath(entry_name.to_string()));
                }
                validate_component(part).map_err(|_| Error::UnsafePath(entry_name.to_string()))?;
                out.push(part);
                any = true;
            }
        }
    }
    if !any {
        return Err(Error::UnsafePath(entry_name.to_string()));
    }
    Ok(out)
}

/// Canonical key for duplicate-entry detection. Two entries that would
/// land on the same Windows path must collide here even when spelled
/// differently: `./a.txt` vs `a.txt`, `a//b` vs `a/b`, `a.txt/` (dir)
/// vs `a.txt` (file), NFD vs NFC Hangul, and case variants. Without
/// this, a duplicate can hide behind a spelling difference and the
/// second copy silently replaces or shadows the first on extraction.
pub fn canonical_entry_key(name: &str) -> String {
    let normalized = name.replace('\\', "/");
    let parts: Vec<&str> = normalized
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();

    // NTFS upcases with its own table, which collides some pairs that
    // Unicode lowercase keeps apart (long s vs s, final sigma vs
    // sigma, micro sign vs mu). Fold those too so a duplicate cannot
    // hide behind the difference; over-folding only rejects a
    // duplicate, never merges distinct extractions.
    let lowered = crate::filename::compose_hangul(&parts.join("/")).to_lowercase();
    lowered
        .chars()
        .map(|c| match c {
            '\u{017f}' => 's',
            '\u{03c2}' => '\u{03c3}',
            '\u{00b5}' => '\u{03bc}',
            _ => c,
        })
        .collect()
}

/// Create `dest` if needed. Refuses when `dest` already exists as a
/// symlink or a non-directory, so a planted link cannot redirect writes.
pub fn ensure_dest_dir(dest: &std::path::Path) -> Result<()> {
    // Empty path means the current directory (bare relative file name).
    if dest.as_os_str().is_empty() {
        return Ok(());
    }
    match std::fs::symlink_metadata(dest) {
        Ok(md) => {
            if md.file_type().is_symlink() || !md.is_dir() {
                return Err(Error::UnsafePath(dest.display().to_string()));
            }
            Ok(())
        }
        Err(_) => {
            if let Some(parent) = dest.parent() {
                if !parent.as_os_str().is_empty() {
                    ensure_dest_dir(parent)?;
                }
            }
            match std::fs::create_dir(dest) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => ensure_dest_dir(dest),
                Err(e) => Err(Error::Io(e)),
            }
        }
    }
}

/// Create parent directories of `target` below `dest`, one component at
/// a time, refusing to descend through any symlink. Newly created
/// directories are recorded in `created_dirs` for partial cleanup.
pub fn ensure_parent_dirs(
    dest: &std::path::Path,
    target: &std::path::Path,
    created_dirs: &mut Vec<PathBuf>,
) -> Result<()> {
    let Some(parent) = target.parent() else {
        return Ok(());
    };
    let rel = parent
        .strip_prefix(dest)
        .map_err(|_| Error::UnsafePath(target.display().to_string()))?;
    let mut cur = dest.to_path_buf();
    for comp in rel.components() {
        cur.push(comp);
        match std::fs::symlink_metadata(&cur) {
            Ok(md) => {
                if md.file_type().is_symlink() || !md.is_dir() {
                    return Err(Error::UnsafePath(cur.display().to_string()));
                }
            }
            Err(_) => {
                std::fs::create_dir(&cur)?;
                created_dirs.push(cur.clone());
            }
        }
    }
    // TOCTOU narrowing: re-verify the whole chain right before the
    // caller writes, so a link swapped in during creation is caught.
    let mut cur = dest.to_path_buf();
    for comp in rel.components() {
        cur.push(comp);
        let md = std::fs::symlink_metadata(&cur)
            .map_err(|_| Error::UnsafePath(cur.display().to_string()))?;
        if md.file_type().is_symlink() || !md.is_dir() {
            return Err(Error::UnsafePath(cur.display().to_string()));
        }
    }
    Ok(())
}

/// Create a brand-new file for extraction. Fails if anything already
/// exists at `target` (file, directory, or symlink), so existing data
/// is never overwritten and symlink targets are never followed.
pub fn create_new_file(target: &std::path::Path) -> Result<std::fs::File> {
    // TOCTOU narrowing: refuse if the immediate parent became a link
    // after ensure_parent_dirs checked it.
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            if let Ok(md) = std::fs::symlink_metadata(parent) {
                if md.file_type().is_symlink() {
                    return Err(Error::UnsafePath(target.display().to_string()));
                }
            }
        }
    }
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
    {
        Ok(f) => Ok(f),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(Error::AlreadyExists(target.display().to_string()))
        }
        Err(e) => Err(Error::Io(e)),
    }
}

/// Remove files/directories this run created (partial-result cleanup).
/// Directories are removed only when empty, so pre-existing content
/// can never be deleted by cleanup.
pub fn cleanup_created(files: &[PathBuf], dirs: &[PathBuf]) {
    for f in files {
        let _ = std::fs::remove_file(f);
    }
    for d in dirs.iter().rev() {
        let _ = std::fs::remove_dir(d);
    }
}

/// Unique sibling temp path for atomic no-overwrite output creation.
pub fn unique_temp_sibling(output: &std::path::Path) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let parent = output.parent().unwrap_or(std::path::Path::new("."));
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    parent.join(format!(
        ".jangmunzip-out-{}-{}-{}.tmp",
        std::process::id(),
        nanos,
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
}

/// Move a finished temp file to `output` without overwriting: hard link
/// fails when the destination already exists (unlike rename on Unix).
pub fn publish_no_overwrite(temp: &std::path::Path, output: &std::path::Path) -> Result<()> {
    match std::fs::hard_link(temp, output) {
        Ok(()) => {
            let _ = std::fs::remove_file(temp);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let _ = std::fs::remove_file(temp);
            Err(Error::AlreadyExists(output.display().to_string()))
        }
        Err(_) => publish_via_copy(temp, output),
    }
}

/// No-overwrite publish by copying: `create_new` fails if the target
/// appeared meanwhile (a check-then-rename fallback would replace it
/// on both Unix and Windows). Also works across filesystems, where
/// hard links and rename both fail.
fn publish_via_copy(temp: &std::path::Path, output: &std::path::Path) -> Result<()> {
    let mut src = std::fs::File::open(temp)?;
    let mut dst = create_new_file(output)?;
    let copied = std::io::copy(&mut src, &mut dst);
    drop(dst);
    match copied {
        Ok(_) => {
            let _ = std::fs::remove_file(temp);
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(output);
            Err(Error::Io(e))
        }
    }
}

/// Replace `output` with the finished temp file `temp` (overwrite
/// policy only). The temp file is fully written before this runs, so
/// a failed extraction never destroys the previous file. Same-volume
/// rename replaces atomically; cross-volume falls back to copying
/// into a temp sibling of `output` first, then renaming that.
pub fn replace_file(temp: &std::path::Path, output: &std::path::Path) -> Result<()> {
    if std::fs::rename(temp, output).is_ok() {
        return Ok(());
    }
    let sibling = unique_temp_sibling(output);
    let staged = (|| -> Result<()> {
        let mut src = std::fs::File::open(temp)?;
        let mut dst = create_new_file(&sibling)?;
        std::io::copy(&mut src, &mut dst)?;
        Ok(())
    })();
    match staged {
        Ok(()) => {
            if let Err(e) = std::fs::rename(&sibling, output) {
                let _ = std::fs::remove_file(&sibling);
                return Err(Error::Io(e));
            }
            let _ = std::fs::remove_file(temp);
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&sibling);
            Err(e)
        }
    }
}

/// Create a uniquely named directory under `parent` (retrying on
/// collision). Returns only directories this call actually created,
/// so callers may safely remove them during cleanup.
pub fn create_unique_dir(parent: &std::path::Path, prefix: &str) -> Result<PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    for _ in 0..100 {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let candidate = parent.join(format!(
            "{prefix}{}-{}-{}",
            std::process::id(),
            nanos,
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        match std::fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Error::Io(e)),
        }
    }
    Err(Error::Zip("임시 폴더를 만들 수 없습니다".into()))
}

/// Detect duplicate entries in a ZIP by scanning the raw central
/// directory. The `zip` crate indexes entries by name, so an exact
/// duplicate (`a.txt` twice) is concealed from its listing API; the
/// second copy would silently shadow the first. Returns
/// `UnsafePath` on a file/file or file/dir canonical-name collision.
/// ZIP64 archives are scanned via the ZIP64 EOCD locator/record.
/// Unparseable archives return Ok (other guards still apply); a
/// declared entry count over the listing cap is a bomb error.
pub fn check_zip_duplicates(path: &std::path::Path) -> Result<()> {
    use std::collections::HashSet;
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    if len < 22 {
        return Ok(());
    }
    let tail_len = len.min(22 + 65_536);
    file.seek(SeekFrom::Start(len - tail_len))?;
    let mut tail = vec![0u8; tail_len as usize];
    file.read_exact(&mut tail)?;
    // The real EOCD ends exactly at EOF (22 bytes + comment). A fake
    // EOCD planted inside the comment must not hide duplicates.
    let eocd = match tail.windows(4).enumerate().rev().find_map(|(i, w)| {
        if w != b"PK\x05\x06" || i + 22 > tail.len() {
            return None;
        }
        let comment = u16::from_le_bytes([tail[i + 20], tail[i + 21]]) as usize;
        (i + 22 + comment == tail.len()).then_some(i)
    }) {
        Some(i) => i,
        None => return Ok(()),
    };
    let rec = &tail[eocd..];
    if rec.len() < 22 {
        return Ok(());
    }
    let mut total = u16::from_le_bytes([rec[10], rec[11]]) as u64;
    let mut central_size = u32::from_le_bytes([rec[12], rec[13], rec[14], rec[15]]) as u64;
    let mut central_offset = u32::from_le_bytes([rec[16], rec[17], rec[18], rec[19]]) as u64;
    if total == 0xFFFF || central_size == 0xFFFF_FFFF || central_offset == 0xFFFF_FFFF {
        // ZIP64: the locator (PK\x06\x07, 20 bytes) sits right before
        // the EOCD and points at the ZIP64 EOCD record (PK\x06\x06),
        // whose u64 fields carry the real totals. Without this a
        // duplicate entry could hide behind ZIP64 markers.
        if eocd < 20 || &tail[eocd - 20..eocd - 16] != b"PK\x06\x07" {
            return Ok(());
        }
        let loc = &tail[eocd - 20..eocd];
        let z64_offset = u64::from_le_bytes(loc[8..16].try_into().unwrap());
        if z64_offset + 56 > len {
            return Ok(());
        }
        file.seek(SeekFrom::Start(z64_offset))?;
        let mut z64 = [0u8; 56];
        file.read_exact(&mut z64)?;
        if &z64[0..4] != b"PK\x06\x06" {
            return Ok(());
        }
        total = u64::from_le_bytes(z64[32..40].try_into().unwrap());
        central_size = u64::from_le_bytes(z64[40..48].try_into().unwrap());
        central_offset = u64::from_le_bytes(z64[48..56].try_into().unwrap());
    }
    if total > 100_000 {
        return Err(Error::Bomb(format!(
            "entry count {total} exceeds limit 100000"
        )));
    }
    if central_size > 256 * 1024 * 1024
        || central_offset
            .checked_add(central_size)
            .is_none_or(|end| end > len)
    {
        return Ok(());
    }
    file.seek(SeekFrom::Start(central_offset))?;
    let mut central = vec![0u8; central_size as usize];
    file.read_exact(&mut central)?;
    let mut seen_files: HashSet<String> = HashSet::new();
    let mut seen_dirs: HashSet<String> = HashSet::new();
    let mut pos = 0usize;
    for _ in 0..total {
        if pos + 46 > central.len() || &central[pos..pos + 4] != b"PK\x01\x02" {
            return Ok(());
        }
        let name_len = u16::from_le_bytes([central[pos + 28], central[pos + 29]]) as usize;
        let extra_len = u16::from_le_bytes([central[pos + 30], central[pos + 31]]) as usize;
        let comment_len = u16::from_le_bytes([central[pos + 32], central[pos + 33]]) as usize;
        let name_start = pos + 46;
        let name_end = name_start + name_len;
        if name_end > central.len() {
            return Ok(());
        }
        let raw = &central[name_start..name_end];
        let name = crate::filename::recover_filename(raw, false);
        let key = canonical_entry_key(&name);
        let is_dir = name.ends_with('/') || name.ends_with('\\');
        if is_dir {
            if seen_files.contains(&key) {
                return Err(Error::UnsafePath(format!("duplicate entry: {name}")));
            }
            seen_dirs.insert(key);
        } else if seen_dirs.contains(&key) || !seen_files.insert(key) {
            return Err(Error::UnsafePath(format!("duplicate entry: {name}")));
        }
        pos = name_end + extra_len + comment_len;
    }
    Ok(())
}

#[cfg(test)]
mod publish_tests {
    use super::*;

    #[test]
    fn publish_via_copy_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("jangmunzip-publish-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let temp = dir.join("temp.bin");
        let out = dir.join("out.bin");
        std::fs::write(&temp, b"new").unwrap();
        std::fs::write(&out, b"original").unwrap();
        assert!(publish_via_copy(&temp, &out).is_err());
        assert_eq!(std::fs::read(&out).unwrap(), b"original");
        std::fs::remove_file(&out).unwrap();
        publish_via_copy(&temp, &out).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"new");
        assert!(!temp.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
