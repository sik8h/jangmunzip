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
    /// 호출자 선택 콜백이 해제를 중단시켰다(취소·덮어쓰기 거부 등).
    Callback(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "io: {e}"),
            Error::UnsafePath(p) => write!(f, "unsafe entry path: {p}"),
            Error::Bomb(m) => write!(f, "archive bomb guard: {m}"),
            Error::Format(m) => write!(f, "format: {m}"),
            Error::Callback(m) => write!(f, "callback: {m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        // LimitedWriter가 심은 폭탄 신호를 되살린다.
        if e.kind() == io::ErrorKind::InvalidData
            && let Some(msg) = e.to_string().strip_prefix("bomb:")
        {
            return Error::Bomb(msg.trim().to_string());
        }
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone)]
pub struct ExtractedEntry {
    /// 목적지 기준 상대 경로.
    pub path: PathBuf,
    /// 실제로 쓴 경로. 선택 콜백이 임시 형제 파일(덮어쓰기 교체용)을
    /// 지정하면 `path`와 다를 수 있다.
    pub written_path: PathBuf,
    pub size: u64,
    pub is_dir: bool,
}

/// 선택 콜백에 넘기는 항목 정보.
#[derive(Debug, Clone, Copy)]
pub struct EntryMeta<'a> {
    pub name: &'a str,
    pub size: u64,
    pub is_dir: bool,
}

/// 선택 콜백의 항목별 결정.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryDisposition {
    /// 기본 목적지 경로(`safe_join`)에 쓴다. 기존 파일은 덮어쓰지 않는다.
    Write,
    /// 지정한 경로에 쓴다(목적지 안이어야 하며 기존 파일은 덮어쓰지
    /// 않는다). 덮어쓰기 정책의 임시 형제 파일 교체에 쓴다.
    WriteTo(PathBuf),
    /// 쓰지 않는다. 순차 포맷(TAR/RAR 솔리드)은 데이터 스트림을
    /// 건너뛰거나 버리면서 읽을 수 있으나 디스크에는 쓰지 않는다.
    Skip,
}

/// 항목별 선택 콜백. `Skip` 항목은 중복·경로 검사를 받지 않고
/// 디스크에 쓰이지 않는다(항목 수 상한은 전체에 적용). 다만 순차
/// 포맷에서 건너뛰며 디코딩하는 바이트는 폭탄 가드에 계수한다.
pub type EntrySelector<'a> = &'a mut dyn FnMut(&EntryMeta<'_>) -> Result<EntryDisposition>;

fn disposition(
    selector: &mut Option<EntrySelector<'_>>,
    name: &str,
    size: u64,
    is_dir: bool,
) -> Result<EntryDisposition> {
    match selector {
        Some(sel) => sel(&EntryMeta { name, size, is_dir }),
        None => Ok(EntryDisposition::Write),
    }
}

/// WriteTo 대상이 목적지 안인지 어휘적으로 검사한다. 부모 체인의
/// 심볼릭 링크는 ensure_parent가, 최종 파일은 create_new가 막는다.
fn validate_write_target(dest: &Path, target: &Path) -> Result<()> {
    if target == dest || !target.starts_with(dest) {
        return Err(Error::UnsafePath(target.display().to_string()));
    }
    // dest/../evil.txt는 접두사가 일치해도 목적지 밖이다. 상대 부분에
    // ParentDir 컴포넌트가 있으면 거부한다(레인 24).
    let rel = target
        .strip_prefix(dest)
        .map_err(|_| Error::UnsafePath(target.display().to_string()))?;
    if rel
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(Error::UnsafePath(target.display().to_string()));
    }
    Ok(())
}

#[derive(Debug, Default)]
pub struct ExtractReport {
    pub entries: Vec<ExtractedEntry>,
    pub total_bytes: u64,
    /// 링크·장치 등 만들지 않고 건너뛴 항목 수.
    pub skipped: usize,
}

/// True for blank/invisible padding that spoofs the extension:
/// leading/trailing, next to a dot, or a run of two or more
/// blank-looking characters. Covers ASCII space, unicode spaces,
/// and blank-rendering fillers (U+2800 braille blank, U+3164 /
/// U+115F / U+1160 / U+FFA0 Hangul fillers), plus invisible
/// characters (variation selectors, U+034F, U+17B4/U+17B5, U+FFFC)
/// when they sit next to a dot or at either end. A single internal
/// space, or a variation selector inside an emoji name, still
/// passes. Keep in sync with core validate_component.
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

/// 항목 이름을 목적지 안의 안전한 경로로 바꾼다. 밖으로 나가면 거부한다.
pub fn safe_join(dest: &Path, name: &str) -> Result<PathBuf> {
    if name.contains('\0') {
        return Err(Error::UnsafePath(name.to_string()));
    }
    let normalized = name.replace('\\', "/");
    if normalized.len() > 4096 {
        return Err(Error::UnsafePath(name.to_string()));
    }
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
                    || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
                        | '\u{2060}'..='\u{2069}' | '\u{FEFF}' | '\u{00AD}'
                        | '\u{061C}' | '\u{180E}')
            })
            || unicode_space_padding(part)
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
        ) {
            return Err(Error::UnsafePath(name.to_string()));
        }
        // 8.3 short-name alias (PROGRA~1): can resolve into an
        // existing long-named folder on Windows (core parity).
        if let Some((head, tail)) = stem.rsplit_once('~') {
            if !head.is_empty()
                && head.chars().count() <= 6
                && !tail.is_empty()
                && tail.chars().all(|c| c.is_ascii_digit())
            {
                return Err(Error::UnsafePath(name.to_string()));
            }
        }
        if pushed >= 64 || part.chars().count() > 255 {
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
fn compose_hangul(s: &str) -> String {
    // NFD jamo -> NFC syllables, so NFD/NFC twins collide in
    // duplicate detection (core canonical_entry_key parity).
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        let l = c as u32;
        if (0x1100..0x1100 + 19).contains(&l) {
            if let Some(&v) = chars.peek() {
                let vv = v as u32;
                if (0x1161..0x1161 + 21).contains(&vv) {
                    chars.next();
                    let mut syllable = 0xAC00 + ((l - 0x1100) * 21 + (vv - 0x1161)) * 28;
                    if let Some(&t) = chars.peek() {
                        let tt = t as u32;
                        if (0x11A8..0x11A8 + 27).contains(&tt) {
                            chars.next();
                            syllable += tt - 0x11A7;
                        }
                    }
                    out.push(char::from_u32(syllable).unwrap_or(c));
                    continue;
                }
            }
        }
        out.push(c);
    }
    out
}

fn canonical_key(name: &str) -> String {
    let normalized = compose_hangul(&name.replace('\\', "/"));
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
    if let Some(comp) = compressed_size
        && declared_total > 1024 * 1024
        && declared_total > comp.saturating_mul(limits.max_ratio)
    {
        return Err(Error::Bomb(format!(
            "ratio {}x exceeds limit {}x (compressed {comp}, declared {declared_total})",
            declared_total / comp.max(1),
            limits.max_ratio
        )));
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

fn check_write(
    entry_written: u64,
    total_written: u64,
    add: u64,
    limits: &Limits,
    compressed_size: Option<u64>,
) -> io::Result<()> {
    let entry = entry_written + add;
    if entry > limits.max_entry_bytes {
        return Err(bomb_io(format!(
            "entry size {entry} > limit {}",
            limits.max_entry_bytes
        )));
    }
    let total = total_written + add;
    if total > limits.max_total_bytes {
        return Err(bomb_io(format!(
            "total size {total} > limit {}",
            limits.max_total_bytes
        )));
    }
    if let Some(comp) = compressed_size
        && total > 1024 * 1024
        && total > comp.saturating_mul(limits.max_ratio)
    {
        return Err(bomb_io(format!(
            "ratio exceeds limit {}x (compressed {comp}, written {total})",
            limits.max_ratio
        )));
    }
    Ok(())
}

impl LimitedWriter {
    fn check(&self, add: u64) -> io::Result<()> {
        check_write(
            self.entry_written,
            self.total.get(),
            add,
            &self.limits,
            self.compressed_size,
        )
    }
}

/// 선택하지 않은 항목을 버리면서 읽는 sink. 솔리드 RAR·순차 TAR는
/// 앞 항목을 풀어야 뒤 항목에 닿으므로 디코딩 자체는 피할 수 없다.
/// 버린 바이트도 쓴 바이트와 같은 상한(항목·전체·비율)으로 세어
/// 디코딩 CPU 폭탄을 끊는다. 디스크에는 아무것도 쓰지 않는다.
struct CountingSink {
    total: Rc<Cell<u64>>,
    entry_written: u64,
    limits: Limits,
    compressed_size: Option<u64>,
}

impl Write for CountingSink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        check_write(
            self.entry_written,
            self.total.get(),
            buf.len() as u64,
            &self.limits,
            self.compressed_size,
        )?;
        self.entry_written += buf.len() as u64;
        self.total.set(self.total.get() + buf.len() as u64);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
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
            if let Some(parent) = dest.parent()
                && !parent.as_os_str().is_empty()
            {
                ensure_dest(parent)?;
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
            // 방어선: .. 컴포넌트는 목적지 밖으로 나간다(레인 24).
            if matches!(comp, std::path::Component::ParentDir) {
                return Err(Error::UnsafePath(target.display().to_string()));
            }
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
    created_files: Option<&mut Vec<PathBuf>>,
) -> Result<u64> {
    let file = create_new_file(target)?;
    // create_new 성공 후에만 정리 목록에 기록한다. 실패(기존 파일) 시
    // 기록하면 오류 정리가 원본을 지운다(레인 24).
    if let Some(created) = created_files {
        created.push(target.to_path_buf());
    }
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

/// 건너뛰는 항목 데이터를 버리면서 읽되, 선언 크기를 먼저 검사하고
/// 실제 읽은 바이트를 쓴 바이트와 같은 누적 가드(`total`)에 계수한다.
/// 선언이 거짓이어도 실제 바이트 계수가 상한에서 끊는다.
fn drain_counted<R: Read>(
    reader: &mut R,
    declared: u64,
    total: &Rc<Cell<u64>>,
    limits: &Limits,
    compressed_size: Option<u64>,
) -> Result<u64> {
    if declared > limits.max_entry_bytes {
        return Err(Error::Bomb(format!(
            "skipped entry declared {declared} > limit {}",
            limits.max_entry_bytes
        )));
    }
    check_declared(
        compressed_size,
        total.get().saturating_add(declared),
        limits,
    )?;
    let mut sink = CountingSink {
        total: Rc::clone(total),
        entry_written: 0,
        limits: *limits,
        compressed_size,
    };
    io::copy(reader, &mut sink).map_err(Error::from)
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
        Self::with_payload_cap(inner, limits.max_total_bytes, limits)
    }

    /// Listing cap: extraction refuses payloads past the ratio limit, so
    /// a listing never needs to decompress further than that either (same
    /// 1 MiB floor as [`check_declared`]).
    fn for_listing(inner: R, compressed_size: Option<u64>, limits: &Limits) -> Self {
        let payload = match compressed_size {
            Some(comp) => comp
                .saturating_mul(limits.max_ratio)
                .max(1024 * 1024)
                .min(limits.max_total_bytes),
            None => limits.max_total_bytes,
        };
        Self::with_payload_cap(inner, payload, limits)
    }

    fn with_payload_cap(inner: R, payload: u64, limits: &Limits) -> Self {
        let allowance = payload
            .saturating_add((limits.max_entries as u64).saturating_mul(4096))
            .saturating_add(64 * 1024);
        Self {
            inner,
            remaining: allowance,
        }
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
    extract_tar_with_selector(reader, dest, compressed_size, limits, None)
}

/// TAR 선택 해제. `Skip` 항목과 링크·장치 항목은 디스크에 쓰지
/// 않고 스트림만 건너뛴다. TAR는 순차 포맷이라 앞 항목 데이터를
/// 읽어 넘기는 것 자체는 피할 수 없으므로, 건너뛴 바이트도 쓴
/// 바이트와 같은 항목·전체·비율 가드에 계수하고, 스트림 상한
/// (`max_total_bytes` + 항목별 헤더 여유)도 함께 적용한다.
pub fn extract_tar_with_selector<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
    mut selector: Option<EntrySelector<'_>>,
) -> Result<ExtractReport> {
    ensure_dest(dest)?;
    let mut created_files: Vec<PathBuf> = Vec::new();
    let mut created_dirs: Vec<PathBuf> = Vec::new();
    let result = extract_tar_inner(
        reader,
        dest,
        compressed_size,
        limits,
        &mut selector,
        &mut created_files,
        &mut created_dirs,
    );
    if result.is_err() {
        cleanup_created(&created_files, &created_dirs);
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn extract_tar_inner<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
    selector: &mut Option<EntrySelector<'_>>,
    created_files: &mut Vec<PathBuf>,
    created_dirs: &mut Vec<PathBuf>,
) -> Result<ExtractReport> {
    let mut archive = tar::Archive::new(StreamCapReader::new(reader, limits));
    // 가드 계수(쓴 바이트 + 건너뛴 바이트)와 보고서용 쓴 바이트를 분리한다.
    let total = Rc::new(Cell::new(0u64));
    let mut written_total = 0u64;
    let mut report = ExtractReport::default();
    let mut seen_files: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut seen_dirs: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut entry_count = 0usize;
    let entries = archive.entries().map_err(|e| tar_err("tar entries", e))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| tar_err("tar entry", e))?;
        entry_count += 1;
        if entry_count > limits.max_entries {
            return Err(Error::Bomb(format!(
                "entry count exceeds limit {}",
                limits.max_entries
            )));
        }
        let name = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            let disp = disposition(selector, &name, 0, true)?;
            if disp == EntryDisposition::Skip {
                let declared = entry.header().size().unwrap_or(0);
                drain_counted(&mut entry, declared, &total, limits, compressed_size)?;
                report.skipped += 1;
                continue;
            }
            if seen_files.contains(&canonical_key(&name)) {
                return Err(Error::UnsafePath(format!("duplicate entry: {name}")));
            }
            seen_dirs.insert(canonical_key(&name));
            let default_target = safe_join(dest, &name)?;
            let target = match disp {
                EntryDisposition::WriteTo(t) => {
                    validate_write_target(dest, &t)?;
                    t
                }
                _ => default_target.clone(),
            };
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
            // 폴더 항목에 실린 데이터(비정상)는 쓰지 않되 가드에 계수한다.
            let declared = entry.header().size().unwrap_or(0);
            drain_counted(&mut entry, declared, &total, limits, compressed_size)?;
            report.entries.push(ExtractedEntry {
                path: default_target
                    .strip_prefix(dest)
                    .unwrap_or(&default_target)
                    .to_path_buf(),
                written_path: target,
                size: 0,
                is_dir: true,
            });
            continue;
        }
        if !kind.is_file() {
            // 심볼릭/하드 링크, 장치, FIFO 등은 만들지 않는다. 실린
            // 데이터는 건너뛰며 가드에 계수한다(비율 가드 우회 차단).
            let declared = entry.header().size().unwrap_or(0);
            drain_counted(&mut entry, declared, &total, limits, compressed_size)?;
            report.skipped += 1;
            continue;
        }
        let declared = entry.header().size().unwrap_or(0);
        let disp = disposition(selector, &name, declared, false)?;
        if disp == EntryDisposition::Skip {
            // 디스크에는 쓰지 않되, 디코딩 바이트는 쓴 바이트와 같은
            // 항목·전체·비율 가드에 계수한다.
            drain_counted(&mut entry, declared, &total, limits, compressed_size)?;
            report.skipped += 1;
            continue;
        }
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
        let default_target = safe_join(dest, &name)?;
        let target = match disp {
            EntryDisposition::WriteTo(t) => {
                validate_write_target(dest, &t)?;
                t
            }
            _ => default_target.clone(),
        };
        ensure_parent(dest, &target, created_dirs)?;
        let size = copy_limited(
            &mut entry,
            &target,
            &total,
            limits,
            compressed_size,
            Some(created_files),
        )?;
        written_total = written_total.saturating_add(size);
        report.entries.push(ExtractedEntry {
            path: default_target
                .strip_prefix(dest)
                .unwrap_or(&default_target)
                .to_path_buf(),
            written_path: target,
            size,
            is_dir: false,
        });
    }
    report.total_bytes = written_total;
    Ok(report)
}

pub fn extract_tar_gz<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<ExtractReport> {
    extract_tar_gz_with_selector(reader, dest, compressed_size, limits, None)
}

pub fn extract_tar_gz_with_selector<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
    selector: Option<EntrySelector<'_>>,
) -> Result<ExtractReport> {
    extract_tar_with_selector(
        flate2::read::MultiGzDecoder::new(reader),
        dest,
        compressed_size,
        limits,
        selector,
    )
}

pub fn extract_tar_bz2<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<ExtractReport> {
    extract_tar_bz2_with_selector(reader, dest, compressed_size, limits, None)
}

pub fn extract_tar_bz2_with_selector<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
    selector: Option<EntrySelector<'_>>,
) -> Result<ExtractReport> {
    extract_tar_with_selector(
        bzip2::read::BzDecoder::new(reader),
        dest,
        compressed_size,
        limits,
        selector,
    )
}

pub fn extract_tar_xz<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<ExtractReport> {
    extract_tar_xz_with_selector(reader, dest, compressed_size, limits, None)
}

pub fn extract_tar_xz_with_selector<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
    selector: Option<EntrySelector<'_>>,
) -> Result<ExtractReport> {
    extract_tar_with_selector(
        lzma_rust2::XzReader::new_mem_limit(reader, true, 512 * 1024),
        dest,
        compressed_size,
        limits,
        selector,
    )
}

pub fn extract_tar_zst<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<ExtractReport> {
    extract_tar_zst_with_selector(reader, dest, compressed_size, limits, None)
}

pub fn extract_tar_zst_with_selector<R: Read>(
    reader: R,
    dest: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
    selector: Option<EntrySelector<'_>>,
) -> Result<ExtractReport> {
    let decoder = ruzstd::decoding::StreamingDecoder::new(reader)
        .map_err(|e| Error::Format(format!("zstd: {e:?}")))?;
    extract_tar_with_selector(decoder, dest, compressed_size, limits, selector)
}

// ---------- 단일 파일 압축(GZ/XZ/BZ2/ZST) ----------

fn extract_single<R: Read>(
    mut reader: R,
    out_path: &Path,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<u64> {
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        ensure_dest(parent)?;
    }
    let total = Rc::new(Cell::new(0u64));
    copy_limited(&mut reader, out_path, &total, limits, compressed_size, None)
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
        lzma_rust2::XzReader::new_mem_limit(reader, true, 512 * 1024),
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
    extract_rar_with_selector(archive_path, dest, password, limits, None)
}

/// RAR 선택 해제. `Skip` 항목은 디스크에 쓰지 않는다. 다만 rars의
/// 추출 API는 모든 항목을 순서대로 디코딩하므로(특히 솔리드 RAR은
/// 앞 항목을 풀어야 뒤 항목에 닿는다), 선택하지 않은 항목도
/// 버리는 sink로 디코딩된다. 그 바이트는 쓴 바이트와 같은
/// 항목·전체·비율 상한으로 세어 디코딩 폭탄을 끊는다.
pub fn extract_rar_with_selector(
    archive_path: &Path,
    dest: &Path,
    password: Option<&[u8]>,
    limits: &Limits,
    mut selector: Option<EntrySelector<'_>>,
) -> Result<ExtractReport> {
    ensure_dest(dest)?;
    let compressed_size = std::fs::metadata(archive_path).map(|m| m.len()).ok();
    let archive = rars::ArchiveReader::read_path(archive_path)
        .map_err(|e| Error::Format(format!("rar parse: {e}")))?;

    // 해제 전 선택 결정·선언 크기·경로 검사. 선택하지 않은 항목은
    // 경로·중복·선언 검사를 받지 않는다(쓰지 않으므로).
    struct Planned {
        name: String,
        disposition: EntryDisposition,
        is_redirection: bool,
    }
    let mut planned: std::collections::VecDeque<Planned> = std::collections::VecDeque::new();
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
        let disp = disposition(
            &mut selector,
            &name,
            member.meta.unpacked_size,
            member.meta.is_directory,
        )?;
        if disp != EntryDisposition::Skip {
            let target = safe_join(dest, &name)?;
            if let EntryDisposition::WriteTo(t) = &disp {
                validate_write_target(dest, t)?;
            }
            if !member.meta.is_directory {
                // 중복 항목 정책: 차단. 기존 파일도 덮어쓰지 않는다.
                if !seen.insert(canonical_key(&name)) {
                    return Err(Error::UnsafePath(format!("duplicate entry: {name}")));
                }
                if disp == EntryDisposition::Write && target.symlink_metadata().is_ok() {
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
        planned.push_back(Planned {
            name,
            disposition: disp,
            is_redirection: member.meta.is_redirection,
        });
    }
    check_declared(compressed_size, declared_total, limits)?;

    // total은 쓴 바이트 + 버린(선택하지 않은) 디코딩 바이트 합계다.
    let total = Rc::new(Cell::new(0u64));
    let mut report = ExtractReport::default();
    let mut created: Vec<PathBuf> = Vec::new();
    let mut created_dirs_cb: Vec<PathBuf> = Vec::new();
    let dest_buf = dest.to_path_buf();
    let limits_copy = *limits;
    let total_cb = Rc::clone(&total);
    let result = archive.extract_to(password, |meta| {
        let name = String::from_utf8_lossy(&meta.name).into_owned();
        // rars가 콜백 없이 건너뛰는 리다이렉션(링크) 항목의 계획을
        // 버려 순서가 어긋나지 않게 한다.
        loop {
            match planned.front() {
                Some(front)
                    if front.is_redirection
                        && (front.name != name
                            || planned.iter().skip(1).any(|p| p.name == name)) =>
                {
                    planned.pop_front();
                }
                _ => break,
            }
        }
        let disp = match planned.pop_front() {
            Some(p) if p.name == name => p.disposition,
            _ => EntryDisposition::Skip,
        };
        if disp == EntryDisposition::Skip {
            report.skipped += 1;
            return Ok(Box::new(CountingSink {
                total: Rc::clone(&total_cb),
                entry_written: 0,
                limits: limits_copy,
                compressed_size,
            }) as Box<dyn Write>);
        }
        let default_target = safe_join(&dest_buf, &name).map_err(|e| {
            rars::Error::from(io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))
        })?;
        let target = match disp {
            EntryDisposition::WriteTo(t) => t,
            _ => default_target.clone(),
        };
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
                path: default_target
                    .strip_prefix(&dest_buf)
                    .unwrap_or(&default_target)
                    .to_path_buf(),
                written_path: target,
                size: 0,
                is_dir: true,
            });
            return Ok(Box::new(CountingSink {
                total: Rc::clone(&total_cb),
                entry_written: 0,
                limits: limits_copy,
                compressed_size,
            }) as Box<dyn Write>);
        }
        let file = create_new_file(&target).map_err(|e| {
            rars::Error::from(io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))
        })?;
        created.push(target.clone());
        report.entries.push(ExtractedEntry {
            path: default_target
                .strip_prefix(&dest_buf)
                .unwrap_or(&default_target)
                .to_path_buf(),
            written_path: target,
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
            let mut written_total = 0u64;
            for entry in &mut report.entries {
                if !entry.is_dir {
                    entry.size = std::fs::metadata(&entry.written_path)
                        .map(|m| m.len())
                        .unwrap_or(0);
                    written_total = written_total.saturating_add(entry.size);
                }
            }
            report.total_bytes = written_total;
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
    extract_iso_with_selector(image_path, dest, limits, None)
}

/// ISO 선택 해제. ISO는 범위 읽기가 가능해 선택한 파일만 읽고
/// 쓴다. 선택하지 않은 항목은 읽지도, 검사하지도 않는다.
pub fn extract_iso_with_selector(
    image_path: &Path,
    dest: &Path,
    limits: &Limits,
    mut selector: Option<EntrySelector<'_>>,
) -> Result<ExtractReport> {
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
    let mut planned: Vec<EntryDisposition> = Vec::with_capacity(listing.len());
    for (path, entry) in &listing {
        let is_dir = entry.kind() == iso9660_joliet::EntryKind::Directory;
        let disp = disposition(&mut selector, path, entry.size(), is_dir)?;
        if disp != EntryDisposition::Skip {
            let target = safe_join(dest, path)?;
            if let EntryDisposition::WriteTo(t) = &disp {
                validate_write_target(dest, t)?;
            }
            if entry.kind() == iso9660_joliet::EntryKind::File {
                if !seen.insert(canonical_key(path)) {
                    return Err(Error::UnsafePath(format!("duplicate entry: {path}")));
                }
                if disp == EntryDisposition::Write && target.symlink_metadata().is_ok() {
                    return Err(Error::UnsafePath(format!(
                        "같은 이름의 파일이 이미 있어 덮어쓰지 않았습니다: {}",
                        target.display()
                    )));
                }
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
        planned.push(disp);
    }
    check_declared(compressed_size, declared_total, limits)?;

    let total = Rc::new(Cell::new(0u64));
    let mut report = ExtractReport::default();
    let mut created_files: Vec<PathBuf> = Vec::new();
    let mut created_dirs: Vec<PathBuf> = Vec::new();
    let result = extract_iso_entries(
        &mut iso,
        &listing,
        &planned,
        dest,
        limits,
        compressed_size,
        &total,
        &mut report,
        &mut created_files,
        &mut created_dirs,
    );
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
    planned: &[EntryDisposition],
    dest: &Path,
    limits: &Limits,
    compressed_size: Option<u64>,
    total: &Rc<Cell<u64>>,
    report: &mut ExtractReport,
    created_files: &mut Vec<PathBuf>,
    created_dirs: &mut Vec<PathBuf>,
) -> Result<()> {
    for ((path, entry), disp) in listing.iter().zip(planned.iter()) {
        if *disp == EntryDisposition::Skip {
            report.skipped += 1;
            continue;
        }
        let default_target = safe_join(dest, path)?;
        let target = match disp {
            EntryDisposition::WriteTo(t) => t.clone(),
            _ => default_target.clone(),
        };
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
                path: default_target
                    .strip_prefix(dest)
                    .unwrap_or(&default_target)
                    .to_path_buf(),
                written_path: target.clone(),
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
                path: default_target
                    .strip_prefix(dest)
                    .unwrap_or(&default_target)
                    .to_path_buf(),
                written_path: target.clone(),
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

/// TAR 목록. 목록만 봐도 스트림 전체를 풀어야 하므로 `compressed_size`를
/// 알면 해제와 같은 상한(전체·비율)을 목록 단계에서 먼저 적용한다. 어차피
/// 해제가 거부될 폭탄을 데이터까지 풀며 오래 멈추지 않고 바로 끊는다.
pub fn list_tar<R: Read>(
    reader: R,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<Vec<ListedEntry>> {
    let mut archive = tar::Archive::new(StreamCapReader::for_listing(
        reader,
        compressed_size,
        limits,
    ));
    let mut out = Vec::new();
    let mut declared_total = 0u64;
    let entries = archive.entries().map_err(|e| tar_err("tar entries", e))?;
    for entry in entries {
        let entry = entry.map_err(|e| tar_err("tar entry", e))?;
        if out.len() >= limits.max_entries {
            return Err(Error::Bomb("entry count exceeds limit".into()));
        }
        let kind = entry.header().entry_type();
        let size = entry.header().size().unwrap_or(0);
        // 다음 항목으로 넘어가며 이 항목 데이터를 풀기 전에 검사한다.
        declared_total = declared_total.saturating_add(size);
        check_declared(compressed_size, declared_total, limits)?;
        out.push(ListedEntry {
            name: String::from_utf8_lossy(&entry.path_bytes()).into_owned(),
            size,
            packed_size: None,
            is_dir: kind.is_dir(),
            is_symlink: kind.is_symlink() || kind.is_hard_link(),
        });
    }
    Ok(out)
}

pub fn list_tar_gz<R: Read>(
    reader: R,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<Vec<ListedEntry>> {
    list_tar(
        flate2::read::MultiGzDecoder::new(reader),
        compressed_size,
        limits,
    )
}
pub fn list_tar_bz2<R: Read>(
    reader: R,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<Vec<ListedEntry>> {
    list_tar(bzip2::read::BzDecoder::new(reader), compressed_size, limits)
}
pub fn list_tar_xz<R: Read>(
    reader: R,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<Vec<ListedEntry>> {
    list_tar(
        lzma_rust2::XzReader::new_mem_limit(reader, true, 512 * 1024),
        compressed_size,
        limits,
    )
}
pub fn list_tar_zst<R: Read>(
    reader: R,
    compressed_size: Option<u64>,
    limits: &Limits,
) -> Result<Vec<ListedEntry>> {
    let decoder = ruzstd::decoding::StreamingDecoder::new(reader)
        .map_err(|e| Error::Format(format!("zstd: {e:?}")))?;
    list_tar(decoder, compressed_size, limits)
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
