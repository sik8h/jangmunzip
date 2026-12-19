//! 장문집 나머지 포맷 해제 모듈 (해제 전용).
//!
//! RAR(rars), TAR, GZ, XZ, BZ2, ZST, ISO(읽기) 해제를 제공한다.
//! 생성(압축) API는 노출하지 않는다. RAR 의존성도 `write` 기능을 끈 채 쓴다.
//!
//! 모든 해제는 공통 방어선을 지난다.
//! - 경로 탈출 차단: 절대 경로, `..`, 드라이브 접두사, 심볼릭 링크 경유를 거부한다.
//! - 압축 폭탄 검사: 선언된 해제 크기 합계·항목별 크기·압축 비율 상한을
//!   해제 전에 검사하고, 실제 쓰기 중에도 누적 바이트로 다시 강제한다.

use std::cell::Cell;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

/// 해제 상한. 기본값은 일반 사용을 막지 않으면서 폭탄을 끊는 선이다.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// 전체 해제 크기 상한(바이트).
    pub max_total_bytes: u64,
    /// 항목 하나 해제 크기 상한(바이트).
    pub max_entry_bytes: u64,
    /// 압축 크기 대비 해제 크기 비율 상한. 1MiB 이하 해제는 비율 검사를 건너뛴다.
    pub max_ratio: u64,
    /// 항목 수 상한.
    pub max_entries: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_total_bytes: 8 * 1024 * 1024 * 1024,
            max_entry_bytes: 8 * 1024 * 1024 * 1024,
            max_ratio: 1000,
            max_entries: 100_000,
        }
    }
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// 목적지 밖으로 나가는 항목 경로.
    UnsafePath(String),
    /// 압축 폭탄으로 판단해 중단.
    Bomb(String),
    /// 포맷 파싱·해제 실패.
    Format(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "io: {e}"),
            Error::UnsafePath(p) => write!(f, "unsafe entry path: {p}"),
            Error::Bomb(m) => write!(f, "archive bomb guard: {m}"),
            Error::Format(m) => write!(f, "format: {m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        // LimitedWriter가 심은 폭탄 신호를 되살린다.
        if e.kind() == io::ErrorKind::InvalidData {
            if let Some(msg) = e.to_string().strip_prefix("bomb:") {
                return Error::Bomb(msg.trim().to_string());
            }
        }
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone)]
pub struct ExtractedEntry {
    /// 목적지 기준 상대 경로.
    pub path: PathBuf,
    pub size: u64,
    pub is_dir: bool,
}

#[derive(Debug, Default)]
pub struct ExtractReport {
    pub entries: Vec<ExtractedEntry>,
    pub total_bytes: u64,
    /// 링크·장치 등 만들지 않고 건너뛴 항목 수.
    pub skipped: usize,
}

/// 항목 이름을 목적지 안의 안전한 경로로 바꾼다. 밖으로 나가면 거부한다.
pub fn safe_join(dest: &Path, name: &str) -> Result<PathBuf> {
    if name.contains('\0') {
        return Err(Error::UnsafePath(name.to_string()));
    }
    let normalized = name.replace('\\', "/");
    let mut out = dest.to_path_buf();
    let mut pushed = 0usize;
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(Error::UnsafePath(name.to_string()));
        }
        // Windows 드라이브 접두사(C:)와 ADS 콜론, 예약어, 끝점/공백,
        // 셸 예약 문자 차단 (core enclosed_path와 동일 규칙).
        if part.ends_with('.')
            || part.ends_with(' ')
            || part.chars().any(|c| {
                matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*')
                    || (c as u32) < 0x20
                    || c == '\u{7F}'
                    || matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}'
                        | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
            })
        {
            return Err(Error::UnsafePath(name.to_string()));
        }
        // "CON .txt"와 COM¹/LPT² 같은 위첨자 표기도 Windows 예약어다.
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
        if matches!(
            upper.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
                | "COM0" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7"
                | "COM8" | "COM9" | "LPT0" | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5"
                | "LPT6" | "LPT7" | "LPT8" | "LPT9"
        ) {
            return Err(Error::UnsafePath(name.to_string()));
        }
        out.push(part);
        pushed += 1;
    }
    if pushed == 0 {
        return Err(Error::UnsafePath(name.to_string()));
    }
    // Path 컴포넌트 기준 재확인(플랫폼별 절대 경로 등).
    for comp in Path::new(&normalized).components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            _ => return Err(Error::UnsafePath(name.to_string())),
        }
    }
    Ok(out)
}

/// 중복 항목 검사용 정규 키: 표기 차이(./, //, 끝 슬래시, 대소문자)
/// 뒤에 숨은 동일 이름 중복을 같은 키로 만든다.
fn canonical_key(name: &str) -> String {
    let normalized = name.replace('\\', "/");
    let lowered = normalized
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect::<Vec<_>>()
        .join("/")
        .to_lowercase();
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

/// 선언된 해제 크기로 폭탄 여부를 미리 검사한다.
pub fn check_declared(
    compressed_size: Option<u64>,
    declared_total: u64,
    limits: &Limits,
) -> Result<()> {
    if declared_total > limits.max_total_bytes {
        return Err(Error::Bomb(format!(
            "declared total {declared_total} > limit {}",
            limits.max_total_bytes
        )));
    }
    if let Some(comp) = compressed_size {
        if declared_total > 1024 * 1024
            && declared_total > comp.saturating_mul(limits.max_ratio)
        {
            return Err(Error::Bomb(format!(
                "ratio {}x exceeds limit {}x (compressed {comp}, declared {declared_total})",
                declared_total / comp.max(1),
                limits.max_ratio
            )));
        }
    }
    Ok(())
}

/// 누적 쓰기 바이트로 상한을 강제하는 writer.
struct LimitedWriter {
    inner: File,
    total: Rc<Cell<u64>>,
    entry_written: u64,
    limits: Limits,
    compressed_size: Option<u64>,
}

impl LimitedWriter {
    fn check(&self, add: u64) -> io::Result<()> {
        let entry = self.entry_written + add;
        if entry > self.limits.max_entry_bytes {
            return Err(bomb_io(format!(
                "entry size {entry} > limit {}",
                self.limits.max_entry_bytes
            )));
        }
        let total = self.total.get() + add;
        if total > self.limits.max_total_bytes {
            return Err(bomb_io(format!(
                "total size {total} > limit {}",
                self.limits.max_total_bytes
            )));
        }
        if let Some(comp) = self.compressed_size {
            if total > 1024 * 1024 && total > comp.saturating_mul(self.limits.max_ratio) {
                return Err(bomb_io(format!(
                    "ratio exceeds limit {}x (compressed {comp}, written {total})",
                    self.limits.max_ratio
                )));
            }
        }
        Ok(())
    }
}

fn bomb_io(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("bomb:{msg}"))
}

impl Write for LimitedWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.check(buf.len() as u64)?;
        let n = self.inner.write(buf)?;
        self.entry_written += n as u64;
        self.total.set(self.total.get() + n as u64);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// 목적지 폴더 준비. 심볼릭 링크이거나 파일이면 거부한다.
fn ensure_dest(dest: &Path) -> Result<()> {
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
                    ensure_dest(parent)?;
                }
            }
            match std::fs::create_dir(dest) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => ensure_dest(dest),
                Err(e) => Err(Error::Io(e)),
            }
        }
    }
}

/// 부모 폴더를 한 단계씩 만들되, 심볼릭 링크 경유를 거부한다.
/// 새로 만든 폴더는 created_dirs에 기록해 부분 정리 대상이 된다.
fn ensure_parent(dest: &Path, target: &Path, created_dirs: &mut Vec<PathBuf>) -> Result<()> {
    if let Some(parent) = target.parent() {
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
    }
    Ok(())
}

/// 이번 실행이 만든 것만 정리한다. 폴더는 비었을 때만 지워져
/// 기존 내용을 삭제할 수 없다.
fn cleanup_created(files: &[PathBuf], dirs: &[PathBuf]) {
    for f in files {
        let _ = std::fs::remove_file(f);
    }
    for d in dirs.iter().rev() {
        let _ = std::fs::remove_dir(d);
    }
}

/// 기존 파일·링크를 덮어쓰지 않는 새 파일 생성.
fn create_new_file(target: &Path) -> Result<File> {
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
    {
        Ok(f) => Ok(f),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(Error::UnsafePath(format!(
            "같은 이름의 파일이 이미 있어 덮어쓰지 않았습니다: {}",
            target.display()
        ))),
        Err(e) => Err(Error::Io(e)),
    }
}

fn copy_limited<R: Read>(
    reader: &mut R,
    target: &Path,
    total: &Rc<Cell<u64>>,
    limits: &Limits,
    compressed_size: Option<u64>,
) -> Result<u64> {
    let file = create_new_file(target)?;
    let mut writer = LimitedWriter {
        inner: file,
        total: Rc::clone(total),
        entry_written: 0,
        limits: *limits,
        compressed_size,
    };
    match io::copy(reader, &mut writer) {
        Ok(n) => Ok(n),
        Err(e) => {
            drop(writer);
            let _ = std::fs::remove_file(target);
            Err(Error::from(e))
        }
    }
}

// ---------- TAR 계열 ----------

/// Caps the *decompressed* TAR stream bytes read. Listing a tar.gz
/// otherwise decompresses the whole stream (skipping file data) with
/// no byte limit, and extraction skips link/device entry data the
/// same way, so a small bomb could burn unbounded CPU before any
/// write guard trips. Allowance: total payload limit plus per-entry
/// header slack.
struct StreamCapReader<R: Read> {
    inner: R,
    remaining: u64,
}

impl<R: Read> StreamCapReader<R> {
    fn new(inner: R, limits: &Limits) -> Self {
        let allowance = limits
            .max_total_bytes
            .saturating_add((limits.max_entries as u64).saturating_mul(4096))
            .saturating_add(64 * 1024);
        Self { inner, remaining: allowance }
    }
}

impl<R: Read> Read for StreamCapReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.remaining == 0 {
            // One probe byte: clean EOF at the cap is fine, more data
            // means the stream exceeds the allowance.
            let mut probe = [0u8; 1];
            return match self.inner.read(&mut probe)? {
                0 => Ok(0),
                _ => Err(bomb_io("tar stream exceeds size allowance".into())),
            };
        }
        let want = (buf.len() as u64).min(self.remaining) as usize;
        let n = self.inner.read(&mut buf[..want])?;
        self.remaining -= n as u64;
        Ok(n)
    }
}

fn tar_err(context: &str, e: io::Error) -> Error {
    if e.to_string().contains("bomb:") {
        Error::from(e)
    } else {
        Error::Format(format!("{context}: {e}"))
    }
}

/// TAR 스트림 해제. 링크·장치 항목은 만들지 않고 건너뛴다.
pub fn extract_tar<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<ExtractReport> {
    ensure_dest(dest)?;
    let mut created_files: Vec<PathBuf> = Vec::new();
    let mut created_dirs: Vec<PathBuf> = Vec::new();
    let result = extract_tar_inner(reader, dest, compressed_size, limits, &mut created_files, &mut created_dirs);
    if result.is_err() {
        cleanup_created(&created_files, &created_dirs);
    }
    result
}

fn extract_tar_inner<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
    created_files: &mut Vec<PathBuf>,
    created_dirs: &mut Vec<PathBuf>,
) -> Result<ExtractReport> {
    let mut archive = tar::Archive::new(StreamCapReader::new(reader, limits));
    let total = Rc::new(Cell::new(0u64));
    let mut report = ExtractReport::default();
    let mut seen_files: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut seen_dirs: std::collections::HashSet<String> = std::collections::HashSet::new();
    let entries = archive
        .entries()
        .map_err(|e| tar_err("tar entries", e))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| tar_err("tar entry", e))?;
        if report.entries.len() + report.skipped >= limits.max_entries {
            return Err(Error::Bomb(format!(
                "entry count exceeds limit {}",
                limits.max_entries
            )));
        }
        let name = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            if seen_files.contains(&canonical_key(&name)) {
                return Err(Error::UnsafePath(format!("duplicate entry: {name}")));
            }
            seen_dirs.insert(canonical_key(&name));
            let target = safe_join(dest, &name)?;
            ensure_parent(dest, &target, created_dirs)?;
            match std::fs::symlink_metadata(&target) {
                Ok(md) => {
                    if md.file_type().is_symlink() || !md.is_dir() {
                        return Err(Error::UnsafePath(target.display().to_string()));
                    }
                }
                Err(_) => {
                    std::fs::create_dir(&target)?;
                    created_dirs.push(target.clone());
                }
            }
            report.entries.push(ExtractedEntry {
                path: target.strip_prefix(dest).unwrap_or(&target).to_path_buf(),
                size: 0,
                is_dir: true,
            });
            continue;
        }
        if !kind.is_file() {
            // 심볼릭/하드 링크, 장치, FIFO 등은 만들지 않는다.
            report.skipped += 1;
            continue;
        }
        let declared = entry.header().size().unwrap_or(0);
        if declared > limits.max_entry_bytes {
            return Err(Error::Bomb(format!(
                "entry {name} declared {declared} > limit {}",
                limits.max_entry_bytes
            )));
        }
        check_declared(
            compressed_size,
            total.get().saturating_add(declared),
            limits,
        )?;
        // 동일 이름 중복(표기 차이 포함)과 파일/폴더 이름 충돌 차단.
        let key = canonical_key(&name);
        if seen_dirs.contains(&key) || !seen_files.insert(key) {
            return Err(Error::UnsafePath(format!("duplicate entry: {name}")));
        }
        let target = safe_join(dest, &name)?;
        ensure_parent(dest, &target, created_dirs)?;
        created_files.push(target.clone());
        let size = copy_limited(&mut entry, &target, &total, limits, compressed_size)?;
        report.entries.push(ExtractedEntry {
            path: target.strip_prefix(dest).unwrap_or(&target).to_path_buf(),
            size,
            is_dir: false,
        });
    }
    report.total_bytes = total.get();
    Ok(report)
}

pub fn extract_tar_gz<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<ExtractReport> {
    extract_tar(
        flate2::read::MultiGzDecoder::new(reader),
        dest,
        compressed_size,
        limits,
    )
}

pub fn extract_tar_bz2<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<ExtractReport> {
    extract_tar(
        bzip2::read::BzDecoder::new(reader),
        dest,
        compressed_size,
        limits,
    )
}

pub fn extract_tar_xz<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<ExtractReport> {
    extract_tar(
        lzma_rust2::XzReader::new(reader, true),
        dest,
        compressed_size,
        limits,
    )
}

pub fn extract_tar_zst<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<ExtractReport> {
    let decoder = ruzstd::decoding::StreamingDecoder::new(reader)
        .map_err(|e| Error::Format(format!("zstd: {e:?}")))?;
    extract_tar(decoder, dest, compressed_size, limits)
}

// ---------- 단일 파일 압축(GZ/XZ/BZ2/ZST) ----------

fn extract_single<R: Read>(
    mut reader: R,
    out_path: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<u64> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            ensure_dest(parent)?;
        }
    }
    let total = Rc::new(Cell::new(0u64));
    copy_limited(&mut reader, out_path, &total, limits, compressed_size)
}

pub fn extract_gz<R: Read>(
    reader: R,
    out_path: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<u64> {
    extract_single(
        flate2::read::MultiGzDecoder::new(reader),
        out_path,
        compressed_size,
        limits,
    )
}

pub fn extract_bz2<R: Read>(
    reader: R,
    out_path: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<u64> {
    extract_single(
        bzip2::read::BzDecoder::new(reader),
        out_path,
        compressed_size,
        limits,
    )
}

pub fn extract_xz<R: Read>(
    reader: R,
    out_path: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<u64> {
    extract_single(
        lzma_rust2::XzReader::new(reader, true),
        out_path,
        compressed_size,
        limits,
    )
}

pub fn extract_zst<R: Read>(
    reader: R,
    out_path: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<u64> {
    let decoder = ruzstd::decoding::StreamingDecoder::new(reader)
        .map_err(|e| Error::Format(format!("zstd: {e:?}")))?;
    extract_single(decoder, out_path, compressed_size, limits)
}

// ---------- RAR (해제 전용) ----------

/// RAR 파일 해제. 생성 API는 이 크레이트에 없다.
/// 링크 항목은 rars가 건너뛰고, 경로는 safe_join으로 다시 검사한다.
/// 실패하면 이번에 만든 파일을 지운다.
pub fn extract_rar(
    archive_path: &Path,
    dest: &Path,
    password: Option<&[u8]>,
    limits: &Limits,
) -> Result<ExtractReport> {
    ensure_dest(dest)?;
    let compressed_size = std::fs::metadata(archive_path).map(|m| m.len()).ok();
    let archive = rars::ArchiveReader::read_path(archive_path)
        .map_err(|e| Error::Format(format!("rar parse: {e}")))?;

    // 해제 전 선언 크기·경로 검사.
    let mut declared_total = 0u64;
    let mut count = 0usize;
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for member in archive.members() {
        count += 1;
        if count > limits.max_entries {
            return Err(Error::Bomb(format!(
                "entry count exceeds limit {}",
                limits.max_entries
            )));
        }
        let name = String::from_utf8_lossy(&member.meta.name).into_owned();
        let target = safe_join(dest, &name)?;
        if !member.meta.is_directory {
            // 중복 항목 정책: 차단. 기존 파일도 덮어쓰지 않는다.
            if !seen.insert(canonical_key(&name)) {
                return Err(Error::UnsafePath(format!("duplicate entry: {name}")));
            }
            if target.symlink_metadata().is_ok() {
                return Err(Error::UnsafePath(format!(
                    "같은 이름의 파일이 이미 있어 덮어쓰지 않았습니다: {}",
                    target.display()
                )));
            }
        }
        if member.meta.unpacked_size > limits.max_entry_bytes {
            return Err(Error::Bomb(format!(
                "entry {name} declared {} > limit {}",
                member.meta.unpacked_size, limits.max_entry_bytes
            )));
        }
        declared_total = declared_total.saturating_add(member.meta.unpacked_size);
    }
    check_declared(compressed_size, declared_total, limits)?;

    let total = Rc::new(Cell::new(0u64));
    let mut report = ExtractReport::default();
    let mut created: Vec<PathBuf> = Vec::new();
    let mut created_dirs_cb: Vec<PathBuf> = Vec::new();
    let dest_buf = dest.to_path_buf();
    let limits_copy = *limits;
    let total_cb = Rc::clone(&total);
    let result = archive.extract_to(password, |meta| {
        let name = String::from_utf8_lossy(&meta.name).into_owned();
        let target = safe_join(&dest_buf, &name).map_err(|e| {
            rars::Error::from(io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))
        })?;
        ensure_parent(&dest_buf, &target, &mut created_dirs_cb).map_err(|e| {
            rars::Error::from(io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))
        })?;
        if meta.is_directory {
            match std::fs::symlink_metadata(&target) {
                Ok(md) => {
                    if md.file_type().is_symlink() || !md.is_dir() {
                        return Err(rars::Error::from(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "unsafe directory target",
                        )));
                    }
                }
                Err(_) => {
                    std::fs::create_dir(&target)?;
                    created_dirs_cb.push(target.clone());
                }
            }
            report.entries.push(ExtractedEntry {
                path: target
                    .strip_prefix(&dest_buf)
                    .unwrap_or(&target)
                    .to_path_buf(),
                size: 0,
                is_dir: true,
            });
            return Ok(Box::new(io::sink()) as Box<dyn Write>);
        }
        let file = create_new_file(&target).map_err(|e| {
            rars::Error::from(io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))
        })?;
        created.push(target.clone());
        report.entries.push(ExtractedEntry {
            path: target
                .strip_prefix(&dest_buf)
                .unwrap_or(&target)
                .to_path_buf(),
            size: 0, // 아래에서 실측으로 채운다.
            is_dir: false,
        });
        Ok(Box::new(LimitedWriter {
            inner: file,
            total: Rc::clone(&total_cb),
            entry_written: 0,
            limits: limits_copy,
            compressed_size,
        }) as Box<dyn Write>)
    });
    match result {
        Ok(()) => {
            for entry in &mut report.entries {
                if !entry.is_dir {
                    entry.size = std::fs::metadata(dest.join(&entry.path))
                        .map(|m| m.len())
                        .unwrap_or(0);
                }
            }
            report.total_bytes = total.get();
            Ok(report)
        }
        Err(e) => {
            cleanup_created(&created, &created_dirs_cb);
            let msg = e.to_string();
            if msg.contains("bomb:") {
                Err(Error::Bomb(msg))
            } else {
                Err(Error::Format(format!("rar extract: {msg}")))
            }
        }
    }
}

// ---------- ISO 9660 (읽기) ----------

/// ISO 이미지 전체 해제(Joliet 우선, 없으면 기본 계층).
/// 파일 데이터는 범위 읽기로 흘려 쓰며 상한을 강제한다.
pub fn extract_iso(image_path: &Path, dest: &Path, limits: &Limits) -> Result<ExtractReport> {
    ensure_dest(dest)?;
    let compressed_size = std::fs::metadata(image_path).map(|m| m.len()).ok();
    let file = File::open(image_path)?;
    let mut iso = iso9660_joliet::Iso9660::open(iso9660_joliet::SeekReader::new(file))
        .map_err(|e| Error::Format(format!("iso open: {e}")))?;

    // 먼저 목록을 모아 선언 크기를 검사한다.
    let mut listing: Vec<(String, iso9660_joliet::Entry)> = Vec::new();
    iso.walk(|path, entry| {
        if listing.len() >= limits.max_entries {
            return Err(iso9660_joliet::Error::LimitExceeded(
                iso9660_joliet::Limit::Records,
            ));
        }
        listing.push((path.to_string(), entry.clone()));
        Ok(())
    })
    .map_err(|e| {
        if matches!(e, iso9660_joliet::Error::LimitExceeded(_)) {
            Error::Bomb(format!("iso walk: {e}"))
        } else {
            Error::Format(format!("iso walk: {e}"))
        }
    })?;
    if listing.len() > limits.max_entries {
        return Err(Error::Bomb(format!(
            "entry count exceeds limit {}",
            limits.max_entries
        )));
    }
    let mut declared_total = 0u64;
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (path, entry) in &listing {
        let target = safe_join(dest, path)?;
        if entry.kind() == iso9660_joliet::EntryKind::File {
            if !seen.insert(canonical_key(path)) {
                return Err(Error::UnsafePath(format!("duplicate entry: {path}")));
            }
            if target.symlink_metadata().is_ok() {
                return Err(Error::UnsafePath(format!(
                    "같은 이름의 파일이 이미 있어 덮어쓰지 않았습니다: {}",
                    target.display()
                )));
            }
        }
        if entry.kind() == iso9660_joliet::EntryKind::File {
            if entry.size() > limits.max_entry_bytes {
                return Err(Error::Bomb(format!(
                    "entry {path} declared {} > limit {}",
                    entry.size(),
                    limits.max_entry_bytes
                )));
            }
            declared_total = declared_total.saturating_add(entry.size());
        }
    }
    check_declared(compressed_size, declared_total, limits)?;

    let total = Rc::new(Cell::new(0u64));
    let mut report = ExtractReport::default();
    let mut created_files: Vec<PathBuf> = Vec::new();
    let mut created_dirs: Vec<PathBuf> = Vec::new();
    let result = extract_iso_entries(&mut iso, &listing, dest, limits, compressed_size, &total, &mut report, &mut created_files, &mut created_dirs);
    if result.is_err() {
        cleanup_created(&created_files, &created_dirs);
    }
    result?;
    report.total_bytes = total.get();
    Ok(report)
}

#[allow(clippy::too_many_arguments)]
fn extract_iso_entries(
    iso: &mut iso9660_joliet::Iso9660<iso9660_joliet::SeekReader<File>>,
    listing: &[(String, iso9660_joliet::Entry)],
    dest: &Path,
    limits: &Limits,
    compressed_size: Option<u64>,
    total: &Rc<Cell<u64>>,
    report: &mut ExtractReport,
    created_files: &mut Vec<PathBuf>,
    created_dirs: &mut Vec<PathBuf>,
) -> Result<()> {
    for (path, entry) in listing {
        let target = safe_join(dest, path)?;
        ensure_parent(dest, &target, created_dirs)?;
        if entry.kind() == iso9660_joliet::EntryKind::Directory {
            match std::fs::symlink_metadata(&target) {
                Ok(md) => {
                    if md.file_type().is_symlink() || !md.is_dir() {
                        return Err(Error::UnsafePath(target.display().to_string()));
                    }
                }
                Err(_) => {
                    std::fs::create_dir(&target)?;
                    created_dirs.push(target.clone());
                }
            }
            report.entries.push(ExtractedEntry {
                path: target.strip_prefix(dest).unwrap_or(&target).to_path_buf(),
                size: 0,
                is_dir: true,
            });
            continue;
        }
        let file = create_new_file(&target)?;
        created_files.push(target.clone());
        let mut writer = LimitedWriter {
            inner: file,
            total: Rc::clone(total),
            entry_written: 0,
            limits: *limits,
            compressed_size,
        };
        let mut offset = 0u64;
        let mut buf = vec![0u8; 64 * 1024];
        let write_result = (|| -> Result<u64> {
            loop {
                let n = iso
                    .read_range_into(entry, offset, &mut buf)
                    .map_err(|e| Error::Format(format!("iso read {path}: {e}")))?;
                if n == 0 {
                    break;
                }
                writer.write_all(&buf[..n])?;
                offset += n as u64;
            }
            Ok(offset)
        })();
        match write_result {
            Ok(size) => report.entries.push(ExtractedEntry {
                path: target.strip_prefix(dest).unwrap_or(&target).to_path_buf(),
                size,
                is_dir: false,
            }),
            Err(e) => {
                drop(writer);
                return Err(e);
            }
        }
    }
    Ok(())
}

// ---------- 목록 나열 (해제 없이) ----------

/// 목록 화면용 항목 1개. `packed_size`는 포맷이 모르면 None.
#[derive(Debug, Clone)]
pub struct ListedEntry {
    pub name: String,
    pub size: u64,
    pub packed_size: Option<u64>,
    pub is_dir: bool,
    /// 심볼릭/하드 링크·리다이렉션 항목 (스마트 계획 차단용, M1).
    pub is_symlink: bool,
}

pub fn list_tar<R: Read>(reader: R, limits: &Limits) -> Result<Vec<ListedEntry>> {
    let mut archive = tar::Archive::new(StreamCapReader::new(reader, limits));
    let mut out = Vec::new();
    let entries = archive
        .entries()
        .map_err(|e| tar_err("tar entries", e))?;
    for entry in entries {
        let entry = entry.map_err(|e| tar_err("tar entry", e))?;
        if out.len() >= limits.max_entries {
            return Err(Error::Bomb("entry count exceeds limit".into()));
        }
        let kind = entry.header().entry_type();
        out.push(ListedEntry {
            name: String::from_utf8_lossy(&entry.path_bytes()).into_owned(),
            size: entry.header().size().unwrap_or(0),
            packed_size: None,
            is_dir: kind.is_dir(),
            is_symlink: kind.is_symlink() || kind.is_hard_link(),
        });
    }
    Ok(out)
}

pub fn list_tar_gz<R: Read>(reader: R, limits: &Limits) -> Result<Vec<ListedEntry>> {
    list_tar(flate2::read::MultiGzDecoder::new(reader), limits)
}
pub fn list_tar_bz2<R: Read>(reader: R, limits: &Limits) -> Result<Vec<ListedEntry>> {
    list_tar(bzip2::read::BzDecoder::new(reader), limits)
}
pub fn list_tar_xz<R: Read>(reader: R, limits: &Limits) -> Result<Vec<ListedEntry>> {
    list_tar(lzma_rust2::XzReader::new(reader, true), limits)
}
pub fn list_tar_zst<R: Read>(reader: R, limits: &Limits) -> Result<Vec<ListedEntry>> {
    let decoder = ruzstd::decoding::StreamingDecoder::new(reader)
        .map_err(|e| Error::Format(format!("zstd: {e:?}")))?;
    list_tar(decoder, limits)
}

pub fn list_rar(archive_path: &Path, limits: &Limits) -> Result<Vec<ListedEntry>> {
    let archive = rars::ArchiveReader::read_path(archive_path)
        .map_err(|e| Error::Format(format!("rar parse: {e}")))?;
    let mut out = Vec::new();
    for member in archive.members() {
        if out.len() >= limits.max_entries {
            return Err(Error::Bomb("entry count exceeds limit".into()));
        }
        out.push(ListedEntry {
            name: String::from_utf8_lossy(&member.meta.name).into_owned(),
            size: member.meta.unpacked_size,
            packed_size: Some(member.meta.packed_size),
            is_dir: member.meta.is_directory,
            is_symlink: member.meta.is_redirection,
        });
    }
    Ok(out)
}

pub fn list_iso(image_path: &Path, limits: &Limits) -> Result<Vec<ListedEntry>> {
    let file = File::open(image_path)?;
    let mut iso = iso9660_joliet::Iso9660::open(iso9660_joliet::SeekReader::new(file))
        .map_err(|e| Error::Format(format!("iso open: {e}")))?;
    let mut out = Vec::new();
    iso.walk(|path, entry| {
        if out.len() >= limits.max_entries {
            return Err(iso9660_joliet::Error::LimitExceeded(
                iso9660_joliet::Limit::Records,
            ));
        }
        out.push(ListedEntry {
            name: path.to_string(),
            size: entry.size(),
            packed_size: None,
            is_dir: entry.kind() == iso9660_joliet::EntryKind::Directory,
            is_symlink: false,
        });
        Ok(())
    })
    .map_err(|e| {
        if matches!(e, iso9660_joliet::Error::LimitExceeded(_)) {
            Error::Bomb(format!("iso walk: {e}"))
        } else {
            Error::Format(format!("iso walk: {e}"))
        }
    })?;
    if out.len() > limits.max_entries {
        return Err(Error::Bomb("entry count exceeds limit".into()));
    }
    Ok(out)
}
