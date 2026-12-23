//! Unified archive operations for the app: detect, list, extract
//! (smart/selected), create. Progress is reported through a callback;
//! returning `false` from it cancels the operation.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::filename::recover_filename;
use crate::motw;
use crate::{
    alz_egg, canonical_entry_key, cleanup_created, create_new_file, create_unique_dir,
    enclosed_path, ensure_dest_dir, ensure_parent_dirs, formats, publish_no_overwrite,
    replace_file, shell, unique_temp_sibling, validate_component, validate_output_name,
    ArchiveInput, Error, Result,
};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Zip,
    SevenZ,
    Alz,
    Egg,
    Rar,
    Tar,
    TarGz,
    TarBz2,
    TarXz,
    TarZst,
    Gz,
    Bz2,
    Xz,
    Zst,
    Iso,
}

impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Format::Zip => "ZIP",
            Format::SevenZ => "7Z",
            Format::Alz => "ALZ",
            Format::Egg => "EGG",
            Format::Rar => "RAR",
            Format::Tar => "TAR",
            Format::TarGz => "TAR.GZ",
            Format::TarBz2 => "TAR.BZ2",
            Format::TarXz => "TAR.XZ",
            Format::TarZst => "TAR.ZST",
            Format::Gz => "GZ",
            Format::Bz2 => "BZ2",
            Format::Xz => "XZ",
            Format::Zst => "ZST",
            Format::Iso => "ISO",
        }
    }
    fn is_single_file(self) -> bool {
        matches!(self, Format::Gz | Format::Bz2 | Format::Xz | Format::Zst)
    }
}

/// What to do when an extraction target already exists.
/// `Refuse` (default) is the safe behaviour; the app asks the user
/// and re-runs with `Overwrite` or `Skip`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OverwritePolicy {
    #[default]
    Refuse,
    Overwrite,
    Skip,
}

/// How to write one extraction target under the overwrite policy.
/// `Replace` never removes the existing file up front: callers write
/// a temp sibling first and swap it in only after the entry decoded
/// cleanly, so a corrupt entry cannot destroy the previous file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetAction {
    WriteNew,
    Skip,
    Replace,
}

fn prepare_target(out_path: &Path, policy: OverwritePolicy) -> Result<TargetAction> {
    match std::fs::symlink_metadata(out_path) {
        Err(_) => Ok(TargetAction::WriteNew),
        Ok(md) => match policy {
            OverwritePolicy::Refuse => Err(Error::AlreadyExists(out_path.display().to_string())),
            OverwritePolicy::Skip => Ok(TargetAction::Skip),
            OverwritePolicy::Overwrite => {
                if md.file_type().is_symlink() || md.is_dir() {
                    return Err(Error::UnsafePath(out_path.display().to_string()));
                }
                Ok(TargetAction::Replace)
            }
        },
    }
}

/// Cap on archive bytes we copy/read whole (split join, ALZ/EGG
/// in-memory parse): extraction output is capped at max_total, so a
/// far larger archive can only be a disk/memory filler.
fn archive_bytes_cap() -> u64 {
    limits().max_total_bytes.saturating_add(256 * 1024 * 1024)
}

/// macOS에서 입력한 한글 비밀번호는 NFD(분해형)로 들어올 수 있다.
/// 원본이 틀리면 NFC로 합친 형태도 시도한다.
fn nfc_password(password: &str) -> Option<String> {
    let composed = crate::filename::compose_hangul(password);
    (composed != password).then_some(composed)
}

/// 원본/NFC 중 실제로 검증되는 비밀번호를 고른다(해제 전 확인용).
fn resolve_password(path: &Path, password: Option<&str>) -> Option<String> {
    let password = password?;
    if let Some(nfc) = nfc_password(password) {
        // verify_password는 자체 NFC 재시도를 하므로, 어느 형태가
        // 맞는지 가리려면 재시도 없는 내부 검증을 쓴다.
        let check = |pw: &str| match join_split_volumes(path) {
            Ok(Some(joined)) => verify_password_inner(&joined.path, pw),
            Ok(None) => verify_password_inner(path, pw),
            Err(e) => Err(e),
        };
        if check(password).is_err() && check(&nfc).is_ok() {
            return Some(nfc);
        }
    }
    Some(password.to_string())
}

/// Entry names whose extraction target under `dest` already exists.
/// The app uses this to show the overwrite dialog before extracting.
pub fn find_conflicts(
    path: &Path,
    dest: &Path,
    selected: Option<&[String]>,
) -> Result<Vec<String>> {
    find_conflicts_with_password(path, dest, selected, None)
}

/// Like [`find_conflicts`], with a password for header-encrypted
/// archives whose entry names cannot be listed without one.
pub fn find_conflicts_with_password(
    path: &Path,
    dest: &Path,
    selected: Option<&[String]>,
    password: Option<&str>,
) -> Result<Vec<String>> {
    let listing = list_archive_with_password(path, password)?;
    let mut conflicts = Vec::new();
    for e in &listing.entries {
        if e.is_dir || !wanted(selected, &e.name) {
            continue;
        }
        if let Ok(out) = enclosed_path(dest, &e.name) {
            if out.symlink_metadata().is_ok() {
                conflicts.push(e.name.clone());
            }
        }
    }
    Ok(conflicts)
}

#[derive(Debug, Clone)]
pub struct ListedEntry {
    pub name: String,
    pub size: u64,
    pub packed_size: Option<u64>,
    pub is_dir: bool,
    pub modified: String,
    /// 심볼릭 링크 항목 (스마트 계획 차단용, M1).
    pub is_symlink: bool,
}

#[derive(Debug, Clone)]
pub struct ArchiveListing {
    pub format: Format,
    pub entries: Vec<ListedEntry>,
    pub total_size: u64,
    pub encrypted: bool,
    pub split: bool,
    /// GUI 표시용 경고 (폭탄 의심 비율 등). 상한 초과는 해제가 차단한다.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Progress {
    pub done_bytes: u64,
    pub total_bytes: u64,
    pub done_entries: usize,
    pub total_entries: usize,
    pub current_file: String,
}

impl Progress {
    pub fn fraction(&self) -> f32 {
        if self.total_bytes > 0 {
            (self.done_bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32
        } else if self.total_entries > 0 {
            self.done_entries as f32 / self.total_entries as f32
        } else {
            0.0
        }
    }
}

/// Progress callback: return false to cancel.
pub type ProgressFn<'a> = &'a mut dyn FnMut(&Progress) -> bool;

fn cancelled() -> Error {
    Error::Zip("cancelled by user".into())
}

fn other_err(msg: String) -> Error {
    Error::Zip(msg)
}

/// Map ZIP errors, preserving the password signal for the UI prompt.
/// WinZip AES (and ZipCrypto) wrong passwords surface from
/// `by_index_decrypt` as `InvalidPassword`; without this mapping the
/// UI would show a raw codec error instead of re-prompting.
fn zip_err(e: zip::result::ZipError) -> Error {
    match e {
        zip::result::ZipError::InvalidPassword => Error::WrongPassword,
        other => Error::Zip(other.to_string()),
    }
}

/// Map ALZ/EGG errors, preserving the password signals for the UI prompt.
fn alz_egg_err(e: alz_egg::Error) -> Error {
    match e {
        alz_egg::Error::PasswordRequired => Error::PasswordRequired,
        alz_egg::Error::WrongPassword => Error::WrongPassword,
        other => other_err(other.to_string()),
    }
}

/// Map 7Z errors, preserving the password signals for the UI prompt.
/// Header-encrypted (file-name hiding) archives fail to even list
/// without a password: `PasswordRequired` when none was given,
/// `MaybeBadPassword` when the supplied one cannot decrypt the header.
fn sevenz_err(e: sevenz_rust2::Error) -> Error {
    match e {
        sevenz_rust2::Error::PasswordRequired => Error::PasswordRequired,
        sevenz_rust2::Error::MaybeBadPassword(_) => Error::WrongPassword,
        other => Error::SevenZ(other.to_string()),
    }
}

/// Detect format by extension first, then magic bytes for the common ones.
pub fn detect_format(path: &Path) -> Option<Format> {
    let raw_name = path.file_name()?.to_string_lossy().into_owned();
    // 분할 볼륨(.zip.001 / .7z.001 등)은 안쪽 확장자로 판정한다.
    let name = match split_volume_suffix(&raw_name) {
        Some((base, _)) => base.to_lowercase(),
        None => raw_name.to_lowercase(),
    };
    for (suffix, fmt) in [
        (".tar.gz", Format::TarGz),
        (".tgz", Format::TarGz),
        (".tar.bz2", Format::TarBz2),
        (".tbz2", Format::TarBz2),
        (".tar.xz", Format::TarXz),
        (".txz", Format::TarXz),
        (".tar.zst", Format::TarZst),
        (".zip", Format::Zip),
        (".jar", Format::Zip),
        (".7z", Format::SevenZ),
        (".alz", Format::Alz),
        (".egg", Format::Egg),
        (".rar", Format::Rar),
        (".tar", Format::Tar),
        (".gz", Format::Gz),
        (".bz2", Format::Bz2),
        (".xz", Format::Xz),
        (".zst", Format::Zst),
        (".iso", Format::Iso),
    ] {
        if name.ends_with(suffix) {
            return Some(fmt);
        }
    }
    // Split EGG volumes: name.vol1.egg handled above; name.egg.001 style:
    if name.contains(".egg.") {
        return Some(Format::Egg);
    }
    let mut head = [0u8; 8];
    let n = File::open(path).ok()?.read(&mut head).ok()?;
    let head = &head[..n];
    if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
        Some(Format::Zip)
    } else if head.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]) {
        Some(Format::SevenZ)
    } else if head.starts_with(b"Rar!") {
        Some(Format::Rar)
    } else if head.starts_with(&[0x1F, 0x8B]) {
        Some(Format::Gz)
    } else {
        None
    }
}

pub fn is_archive(path: &Path) -> bool {
    detect_format(path).is_some()
}

/// 분할 볼륨 이름 판정: `이름.zip.001` -> (`이름.zip`, 1).
/// 볼륨 번호는 정확히 3자리 숫자(001~999)인 관례를 따른다.
fn split_volume_suffix(name: &str) -> Option<(&str, u32)> {
    let (base, num) = name.rsplit_once('.')?;
    if num.len() == 3 && num.bytes().all(|b| b.is_ascii_digit()) {
        let vol: u32 = num.parse().ok()?;
        if vol >= 1 && !base.is_empty() {
            return Some((base, vol));
        }
    }
    None
}

/// 분할 볼륨들을 임시 파일 하나로 합친 결과. Drop 시 임시 파일 삭제.
struct JoinedArchive {
    path: PathBuf,
}

impl Drop for JoinedArchive {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// `path`가 분할 볼륨이면 같은 폴더의 볼륨들을 순서대로 합쳐 임시
/// 파일을 만들고, 아니면 None. 누락 볼륨이 있으면 시작 전에 오류.
fn join_split_volumes(path: &Path) -> Result<Option<JoinedArchive>> {
    let name = match path.file_name() {
        Some(n) => n.to_string_lossy().into_owned(),
        None => return Ok(None),
    };
    let Some((base, _vol)) = split_volume_suffix(&name) else {
        return Ok(None);
    };
    // 안쪽 이름이 알려진 압축 확장자일 때만 분할로 취급한다.
    if detect_format(Path::new(base)).is_none() {
        return Ok(None);
    }
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let mut volumes: Vec<(u32, PathBuf)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if let Some((b, v)) = split_volume_suffix(&n) {
                if b.eq_ignore_ascii_case(base) {
                    volumes.push((v, e.path()));
                }
            }
        }
    }
    volumes.sort_by_key(|(v, _)| *v);
    if volumes.is_empty() || volumes[0].0 != 1 {
        return Err(other_err(format!(
            "분할 압축의 첫 볼륨({base}.001)을 찾을 수 없습니다"
        )));
    }
    for (i, (v, _)) in volumes.iter().enumerate() {
        if *v != (i as u32 + 1) {
            return Err(other_err(format!(
                "분할 볼륨이 누락됐습니다: {base}.{:03}",
                i + 1
            )));
        }
    }
    let joined_size: u64 = volumes
        .iter()
        .map(|(_, p)| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .fold(0u64, u64::saturating_add);
    if joined_size > archive_bytes_cap() {
        return Err(Error::Bomb(format!(
            "split volumes total {joined_size} > limit {}",
            archive_bytes_cap()
        )));
    }
    let tmp = unique_temp_sibling(&std::env::temp_dir().join("jangmunzip-joined"));
    let result = (|| -> Result<()> {
        let mut out = create_new_file(&tmp)?;
        let mut remaining = archive_bytes_cap() + 1;
        for (_, vol_path) in &volumes {
            let mut src = File::open(vol_path)?.take(remaining);
            let n = io::copy(&mut src, &mut out)?;
            remaining = remaining.saturating_sub(n);
            if remaining == 0 {
                return Err(Error::Bomb("split volumes exceed size limit".into()));
            }
        }
        out.flush()?;
        Ok(())
    })();
    match result {
        Ok(()) => Ok(Some(JoinedArchive { path: tmp })),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn limits() -> formats::Limits {
    formats::Limits::default()
}

/// Packed size for ratio guards. Split EGG volumes live beside the
/// first volume, so counting only `path` understates the compressed
/// size and the ratio guard false-positives on legitimate archives.
fn packed_size(path: &Path, format: Format) -> Option<u64> {
    if format == Format::Egg {
        let total = egg_volumes(path)
            .iter()
            .filter_map(|v| std::fs::metadata(v).ok().map(|m| m.len()))
            .fold(0u64, u64::saturating_add);
        if total > 0 {
            return Some(total);
        }
    }
    std::fs::metadata(path).map(|m| m.len()).ok()
}

fn single_entry_name(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match name.rfind('.') {
        Some(i) if i > 0 => name[..i].to_string(),
        _ => format!("{name}.out"),
    }
}

/// Collect split EGG volume paths next to `path` (name.volN.egg pattern).
fn egg_volumes(path: &Path) -> Vec<PathBuf> {
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // Strip ".vol<digits>.egg" to find the base. ASCII-only lowering keeps
    // byte offsets valid for `name`: full lowering changes the length of
    // characters such as 'İ' and would slice out of bounds.
    let lower = name.to_ascii_lowercase();
    let base = match lower.rfind(".vol") {
        Some(i) if lower.ends_with(".egg") => name[..i].to_string(),
        _ => return vec![path.to_path_buf()],
    };
    let mut vols: Vec<(u32, PathBuf)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let l = n.to_lowercase();
            if let Some(rest) = l.strip_prefix(&format!("{}.vol", base.to_lowercase())) {
                if let Some(num) = rest.strip_suffix(".egg") {
                    if let Ok(v) = num.parse::<u32>() {
                        vols.push((v, e.path()));
                    }
                }
            }
        }
    }
    if vols.is_empty() {
        return vec![path.to_path_buf()];
    }
    vols.sort_by_key(|(v, _)| *v);
    vols.into_iter().map(|(_, p)| p).collect()
}

/// Read at most the archive cap + 1 byte; metadata checks alone can
/// be raced by a growing file or a symlink to an endless device.
fn read_capped(path: &Path) -> Result<Vec<u8>> {
    use std::io::Read as _;
    let mut buf = Vec::new();
    File::open(path)?
        .take(archive_bytes_cap() + 1)
        .read_to_end(&mut buf)?;
    if buf.len() as u64 > archive_bytes_cap() {
        return Err(Error::Bomb("archive exceeds size limit".into()));
    }
    Ok(buf)
}

fn parse_alz_egg(path: &Path, format: Format) -> Result<alz_egg::Archive> {
    match format {
        Format::Alz => {
            if std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) > archive_bytes_cap() {
                return Err(Error::Bomb("archive exceeds size limit".into()));
            }
            let data = read_capped(path)?;
            alz_egg::Archive::parse_alz(&data).map_err(|e| other_err(e.to_string()))
        }
        Format::Egg => {
            let vols = egg_volumes(path);
            let total: u64 = vols
                .iter()
                .map(|v| std::fs::metadata(v).map(|m| m.len()).unwrap_or(0))
                .fold(0u64, u64::saturating_add);
            if total > archive_bytes_cap() {
                return Err(Error::Bomb("archive exceeds size limit".into()));
            }
            let datas: Vec<Vec<u8>> = vols
                .iter()
                .map(|v| read_capped(v))
                .collect::<Result<Vec<_>>>()?;
            let refs: Vec<&[u8]> = datas.iter().map(|d| d.as_slice()).collect();
            alz_egg::Archive::parse_egg(&refs).map_err(|e| other_err(e.to_string()))
        }
        _ => Err(other_err("not alz/egg".into())),
    }
}

pub fn list_archive(path: &Path) -> Result<ArchiveListing> {
    list_archive_with_password(path, None)
}

/// Like [`list_archive`], with a password. Header-encrypted 7Z
/// (file-name hiding) cannot be listed without one and fails with
/// [`Error::PasswordRequired`]; a wrong one fails with
/// [`Error::WrongPassword`]. Other formats ignore the password here
/// (their entry names are readable; content checks happen later).
pub fn list_archive_with_password(path: &Path, password: Option<&str>) -> Result<ArchiveListing> {
    match list_archive_with_password_once(path, password) {
        Err(Error::WrongPassword) => match password.and_then(nfc_password) {
            Some(nfc) => list_archive_with_password_once(path, Some(&nfc)),
            None => Err(Error::WrongPassword),
        },
        other => other,
    }
}

fn list_archive_with_password_once(path: &Path, password: Option<&str>) -> Result<ArchiveListing> {
    if let Some(joined) = join_split_volumes(path)? {
        let format =
            detect_format(path).ok_or_else(|| other_err("지원하지 않는 파일 형식입니다".into()))?;
        let mut listing = list_archive_inner(&joined.path, format, password)?;
        listing.split = true;
        return Ok(listing);
    }
    let format =
        detect_format(path).ok_or_else(|| other_err("지원하지 않는 파일 형식입니다".into()))?;
    list_archive_inner(path, format, password)
}

fn list_archive_inner(
    path: &Path,
    format: Format,
    password: Option<&str>,
) -> Result<ArchiveListing> {
    let mut encrypted = false;
    let mut split = false;
    let entries: Vec<ListedEntry> = match format {
        Format::Zip => {
            crate::check_zip_duplicates(path)?;
            let file = File::open(path)?;
            let mut zip = zip::ZipArchive::new(file).map_err(|e| Error::Zip(e.to_string()))?;
            if zip.len() > limits().max_entries {
                return Err(Error::Bomb(format!(
                    "entry count {} exceeds limit {}",
                    zip.len(),
                    limits().max_entries
                )));
            }
            let mut out = Vec::new();
            for i in 0..zip.len() {
                // Raw: metadata only, so encrypted entries list without
                // a password (by_index refuses encrypted files).
                let entry = zip.by_index_raw(i).map_err(|e| Error::Zip(e.to_string()))?;
                let name = recover_filename(entry.name_raw(), false);
                encrypted |= entry.encrypted();
                out.push(ListedEntry {
                    is_dir: name.ends_with('/') || name.ends_with('\\'),
                    size: entry.size(),
                    packed_size: Some(entry.compressed_size()),
                    is_symlink: entry
                        .unix_mode()
                        .map(|m| m & 0o170000 == 0o120000)
                        .unwrap_or(false),
                    modified: entry
                        .last_modified()
                        .map(|d| format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day()))
                        .unwrap_or_default(),
                    name,
                });
            }
            out
        }
        Format::SevenZ => {
            let pw = match password {
                Some(pw) => sevenz_rust2::Password::new(pw),
                None => sevenz_rust2::Password::empty(),
            };
            let reader = sevenz_rust2::ArchiveReader::open(path, pw).map_err(sevenz_err)?;
            if reader.archive().files.len() > limits().max_entries {
                return Err(Error::Bomb(format!(
                    "entry count {} exceeds limit {}",
                    reader.archive().files.len(),
                    limits().max_entries
                )));
            }
            encrypted =
                (0..reader.archive().files.len()).any(|i| reader.archive().is_file_encrypted(i));
            reader
                .archive()
                .files
                .iter()
                .map(|f| ListedEntry {
                    name: crate::filename::compose_hangul(&f.name),
                    size: f.size,
                    packed_size: Some(f.compressed_size),
                    is_dir: f.is_directory,
                    // FILE_ATTRIBUTE_REPARSE_POINT
                    is_symlink: f.has_windows_attributes && f.windows_attributes & 0x400 != 0,
                    modified: String::new(),
                })
                .collect()
        }
        Format::Alz | Format::Egg => {
            let archive = parse_alz_egg(path, format)?;
            if archive.entries.len() > limits().max_entries {
                return Err(Error::Bomb(format!(
                    "entry count {} exceeds limit {}",
                    archive.entries.len(),
                    limits().max_entries
                )));
            }
            split = archive.is_split;
            encrypted = archive.entries.iter().any(|e| e.encryption.is_some());
            archive
                .entries
                .iter()
                .map(|e| ListedEntry {
                    name: e.name.clone(),
                    size: e.uncompressed_size,
                    packed_size: Some(e.compressed_size),
                    is_dir: e.name.ends_with('/') || e.name.ends_with('\\'),
                    is_symlink: false,
                    modified: String::new(),
                })
                .collect()
        }
        Format::Rar => formats::list_rar(path, &limits())
            .map_err(|e| other_err(e.to_string()))?
            .into_iter()
            .map(convert)
            .collect(),
        Format::Iso => formats::list_iso(path, &limits())
            .map_err(|e| other_err(e.to_string()))?
            .into_iter()
            .map(convert)
            .collect(),
        Format::Tar | Format::TarGz | Format::TarBz2 | Format::TarXz | Format::TarZst => {
            let file = File::open(path)?;
            let packed = file.metadata().map(|m| m.len()).ok();
            let listed = match format {
                Format::Tar => formats::list_tar(file, packed, &limits()),
                Format::TarGz => formats::list_tar_gz(file, packed, &limits()),
                Format::TarBz2 => formats::list_tar_bz2(file, packed, &limits()),
                Format::TarXz => formats::list_tar_xz(file, packed, &limits()),
                _ => formats::list_tar_zst(file, packed, &limits()),
            }
            .map_err(|e| match e {
                formats::Error::Bomb(m) => Error::Bomb(m),
                other => other_err(other.to_string()),
            })?;
            listed.into_iter().map(convert).collect()
        }
        f if f.is_single_file() => {
            let packed = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            vec![ListedEntry {
                name: single_entry_name(path),
                size: 0,
                packed_size: Some(packed),
                is_dir: false,
                is_symlink: false,
                modified: String::new(),
            }]
        }
        _ => unreachable!(),
    };
    let total_size: u64 = entries
        .iter()
        .map(|e| e.size)
        .fold(0u64, u64::saturating_add);
    let mut warnings = Vec::new();
    let packed = packed_size(path, format).unwrap_or(0);
    let lim = limits();
    if packed > 0 && total_size >= 100 * 1024 * 1024 {
        let ratio = total_size / packed;
        if ratio >= 100 {
            warnings.push(format!(
                "압축 폭탄 의심: 해제 크기가 압축 파일의 약 {ratio}배입니다"
            ));
        }
    }
    if total_size > lim.max_total_bytes
        || entries.iter().any(|e| e.size > lim.max_entry_bytes)
        || entries.len() > lim.max_entries
    {
        warnings.push("해제 크기 상한을 넘어 해제가 차단됩니다".to_string());
    }
    Ok(ArchiveListing {
        format,
        entries,
        total_size,
        encrypted,
        split,
        warnings,
    })
}

fn convert(e: formats::ListedEntry) -> ListedEntry {
    ListedEntry {
        name: crate::filename::compose_hangul(&e.name),
        size: e.size,
        packed_size: e.packed_size,
        is_dir: e.is_dir,
        is_symlink: e.is_symlink,
        modified: String::new(),
    }
}

/// True for a folder entry naming the archive root itself (`./`), which
/// `tar -C dir -cf x.tar .` writes first. There is nothing to create.
fn is_root_dir_entry(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['/', '\\'])
        && name.split(['/', '\\']).all(|p| p.is_empty() || p == ".")
}

fn wanted(selected: Option<&[String]>, name: &str) -> bool {
    match selected {
        None => true,
        Some(list) => {
            let norm = name.replace('\\', "/");
            list.iter().any(|s| {
                let s = s.replace('\\', "/");
                norm == s || norm.starts_with(&format!("{}/", s.trim_end_matches('/')))
            })
        }
    }
}

/// H1/M3: declared-size bomb guard + duplicate policy, unified with
/// formats::Limits. Runs before any file is written.
fn guard_listing(
    listing: &ArchiveListing,
    archive_path: &Path,
    selected: Option<&[String]>,
) -> Result<()> {
    let lim = limits();
    let mut total = 0u64;
    let mut count = 0usize;
    let mut seen_files: HashSet<String> = HashSet::new();
    let mut seen_dirs: HashSet<String> = HashSet::new();
    for e in &listing.entries {
        if !wanted(selected, &e.name) {
            continue;
        }
        count += 1;
        if count > lim.max_entries {
            return Err(Error::Bomb(format!(
                "entry count exceeds limit {}",
                lim.max_entries
            )));
        }
        if e.is_symlink {
            return Err(Error::UnsafePath(format!("symlink entry: {}", e.name)));
        }
        // 중복 항목 정책: 차단. 정규 키로 비교해 표기 차이(./, //,
        // 끝 슬래시, NFD/NFC, 대소문자) 뒤에 숨은 중복도 잡고,
        // 파일과 같은 이름의 폴더 항목(은폐)도 차단한다. 폴더끼리의
        // 반복 선언은 데이터가 없어 허용한다.
        let key = canonical_entry_key(&e.name);
        if e.is_dir {
            if seen_files.contains(&key) {
                return Err(Error::UnsafePath(format!("duplicate entry: {}", e.name)));
            }
            seen_dirs.insert(key);
            continue;
        }
        if seen_dirs.contains(&key) || !seen_files.insert(key) {
            return Err(Error::UnsafePath(format!("duplicate entry: {}", e.name)));
        }
        if e.size > lim.max_entry_bytes {
            return Err(Error::Bomb(format!(
                "entry {} declared {} > limit {}",
                e.name, e.size, lim.max_entry_bytes
            )));
        }
        total = total.saturating_add(e.size);
    }
    let packed = packed_size(archive_path, listing.format);
    formats::check_declared(packed, total, &lim).map_err(|e| Error::Bomb(e.to_string()))?;
    Ok(())
}

/// Cumulative write guard (lying headers): entry + total + ratio.
struct WriteGuard {
    entry_written: u64,
    total_written: u64,
    packed: Option<u64>,
}

impl WriteGuard {
    fn check(&mut self, add: u64) -> Result<()> {
        let lim = limits();
        self.entry_written += add;
        self.total_written += add;
        if self.entry_written > lim.max_entry_bytes {
            return Err(Error::Bomb(format!(
                "entry size {} > limit {}",
                self.entry_written, lim.max_entry_bytes
            )));
        }
        if self.total_written > lim.max_total_bytes {
            return Err(Error::Bomb(format!(
                "total size {} > limit {}",
                self.total_written, lim.max_total_bytes
            )));
        }
        if let Some(comp) = self.packed {
            if self.total_written > 1024 * 1024
                && self.total_written > comp.saturating_mul(lim.max_ratio)
            {
                return Err(Error::Bomb(format!(
                    "ratio exceeds limit {}x (compressed {comp}, written {})",
                    lim.max_ratio, self.total_written
                )));
            }
        }
        Ok(())
    }
}

/// Extract `path` into `dest`. `selected` limits to those entry names
/// (directories include their children). Returns extracted file paths.
pub fn extract_archive(
    path: &Path,
    dest: &Path,
    selected: Option<&[String]>,
    progress: ProgressFn,
) -> Result<Vec<PathBuf>> {
    extract_archive_with_password(path, dest, selected, None, progress)
}

/// Like [`extract_archive`], with a password for encrypted archives.
/// Encrypted entries without a password fail with
/// [`Error::PasswordRequired`]; a wrong one with [`Error::WrongPassword`]
/// (ALZ/EGG; other formats surface their codec error).
pub fn extract_archive_with_password(
    path: &Path,
    dest: &Path,
    selected: Option<&[String]>,
    password: Option<&str>,
    progress: ProgressFn,
) -> Result<Vec<PathBuf>> {
    extract_archive_with_policy(
        path,
        dest,
        selected,
        password,
        OverwritePolicy::Refuse,
        progress,
    )
}

/// Like [`extract_archive_with_password`], with an explicit
/// [`OverwritePolicy`] for targets that already exist.
pub fn extract_archive_with_policy(
    path: &Path,
    dest: &Path,
    selected: Option<&[String]>,
    password: Option<&str>,
    policy: OverwritePolicy,
    progress: ProgressFn,
) -> Result<Vec<PathBuf>> {
    // Read the Mark of the Web from the original archive before any
    // split-volume join (the joined temp file carries no stamp).
    let zone = motw::archive_zone_id(path);
    let resolved = resolve_password(path, password);
    let password = resolved.as_deref();
    let joined = join_split_volumes(path)?;
    let source = joined.as_ref().map_or(path, |j| j.path.as_path());
    let mut replaced: Vec<PathBuf> = Vec::new();
    let result = extract_archive_inner(
        source,
        dest,
        selected,
        password,
        policy,
        progress,
        &mut replaced,
    );
    if let Some(zone) = zone {
        // A failed or cancelled run removes the new files it created, but
        // files it already replaced stay on disk with archive content and
        // need the stamp just as much.
        motw::propagate_zone(zone, result.as_ref().unwrap_or(&replaced));
    }
    result
}

/// Result of a full integrity test: every entry decoded cleanly.
#[derive(Debug, Clone)]
pub struct TestReport {
    pub format: Format,
    pub entries: usize,
    pub total_size: u64,
    /// 임시 폴더 삭제 실패 시 경고(해제본이 임시 폴더에 남음).
    pub cleanup_warning: Option<String>,
}

/// 무결성 검사: 모든 항목을 임시 폴더에 실제로 풀어 디코딩·CRC·
/// 인증 코드까지 검증하고, 끝나면 임시 폴더를 지운다. 사용자
/// 폴더에는 아무것도 남기지 않는다. 폭탄 상한 등 해제 안전 검사는
/// 일반 해제와 동일하게 적용된다.
pub fn test_archive(
    path: &Path,
    password: Option<&str>,
    progress: ProgressFn,
) -> Result<TestReport> {
    let listing = list_archive_with_password(path, password)?;
    let format = listing.format;
    let tmp = create_unique_dir(&std::env::temp_dir(), "jangmunzip-test-")?;
    let result = extract_archive_with_password(path, &tmp, None, password, progress);
    // 보고 수치는 목록 추정값이 아니라 실제 디코딩된 파일 기준.
    // GZ 같은 단일 스트림은 목록 크기가 0이라 이 방식이 정확하다.
    let (entries, total_size) = match &result {
        Ok(files) => (
            files.len(),
            files
                .iter()
                .filter_map(|f| std::fs::metadata(f).ok())
                .map(|m| m.len())
                .sum(),
        ),
        Err(_) => (0, 0),
    };
    let cleanup_warning = std::fs::remove_dir_all(&tmp)
        .err()
        .map(|e| format!("임시 폴더를 지우지 못했습니다({}): {e}", tmp.display()));
    result?;
    Ok(TestReport {
        format,
        entries,
        total_size,
        cleanup_warning,
    })
}

/// `replaced` collects existing files whose content was swapped for an
/// archive entry. They survive a later failure, so the caller sees them
/// even when this returns an error.
fn extract_archive_inner(
    path: &Path,
    dest: &Path,
    selected: Option<&[String]>,
    password: Option<&str>,
    policy: OverwritePolicy,
    progress: ProgressFn,
    replaced: &mut Vec<PathBuf>,
) -> Result<Vec<PathBuf>> {
    let listing = list_archive_with_password(path, password)?;
    let total_bytes: u64 = listing
        .entries
        .iter()
        .filter(|e| wanted(selected, &e.name))
        .map(|e| e.size)
        .fold(0u64, u64::saturating_add);
    let total_entries = listing
        .entries
        .iter()
        .filter(|e| wanted(selected, &e.name) && !e.is_dir)
        .count();
    let mut prog = Progress {
        total_bytes,
        total_entries,
        ..Default::default()
    };
    guard_listing(&listing, path, selected)?;
    if listing.encrypted && password.is_none() {
        return Err(Error::PasswordRequired);
    }
    if !progress(&prog) {
        return Err(cancelled());
    }
    ensure_dest_dir(dest)?;
    let mut created_files: Vec<PathBuf> = Vec::new();
    let mut created_dirs: Vec<PathBuf> = Vec::new();
    let mut guard = WriteGuard {
        entry_written: 0,
        total_written: 0,
        packed: packed_size(path, listing.format),
    };

    let extracted = match listing.format {
        Format::Zip => extract_zip_sel(
            path,
            dest,
            selected,
            password,
            policy,
            &mut prog,
            progress,
            &mut guard,
            &mut created_files,
            &mut created_dirs,
            replaced,
        ),
        Format::SevenZ => extract_7z_sel(
            path,
            dest,
            selected,
            password,
            policy,
            &mut prog,
            progress,
            &mut guard,
            &mut created_files,
            &mut created_dirs,
            replaced,
        ),
        Format::Alz | Format::Egg => extract_alz_egg_sel(
            path,
            listing.format,
            dest,
            selected,
            password,
            policy,
            &mut prog,
            progress,
            &mut guard,
            &mut created_files,
            &mut created_dirs,
            replaced,
        ),
        f if f.is_single_file() => {
            let out = enclosed_path(dest, &single_entry_name(path))?;
            let action = prepare_target(&out, policy)?;
            if action == TargetAction::Skip {
                return Ok(Vec::new());
            }
            // Replace: decode into a temp sibling, swap in on success.
            let write_target = if action == TargetAction::Replace {
                unique_temp_sibling(&out)
            } else {
                out.clone()
            };
            let file = File::open(path)?;
            let packed = std::fs::metadata(path).map(|m| m.len()).ok();
            let n = match f {
                Format::Gz => formats::extract_gz(file, &write_target, packed, &limits()),
                Format::Bz2 => formats::extract_bz2(file, &write_target, packed, &limits()),
                Format::Xz => formats::extract_xz(file, &write_target, packed, &limits()),
                _ => formats::extract_zst(file, &write_target, packed, &limits()),
            }
            .map_err(|e| other_err(e.to_string()));
            let n = match n {
                Ok(n) => {
                    if action == TargetAction::Replace {
                        if let Err(e) = replace_file(&write_target, &out) {
                            let _ = std::fs::remove_file(&write_target);
                            cleanup_created(&created_files, &created_dirs);
                            return Err(e);
                        }
                        replaced.push(out.clone());
                    }
                    n
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&write_target);
                    cleanup_created(&created_files, &created_dirs);
                    return Err(e);
                }
            };
            created_files.push(out.clone());
            prog.done_bytes = n;
            prog.done_entries = 1;
            prog.current_file = single_entry_name(path);
            progress(&prog);
            Ok(vec![out])
        }
        f => extract_formats_sel(
            path,
            f,
            dest,
            selected,
            password,
            policy,
            &mut prog,
            progress,
            &mut created_files,
            &mut created_dirs,
            replaced,
        ),
    };
    let extracted = match extracted {
        Ok(v) => v,
        Err(e) => {
            // M4: 부분 결과 정리 (이번 실행이 만든 것만).
            cleanup_created(&created_files, &created_dirs);
            return Err(e);
        }
    };
    prog.done_bytes = prog.total_bytes.max(prog.done_bytes);
    prog.done_entries = prog.total_entries;
    progress(&prog);
    Ok(extracted)
}

#[allow(clippy::too_many_arguments)]
fn copy_with_progress(
    src: &mut dyn Read,
    dest: &Path,
    out_path: &Path,
    policy: OverwritePolicy,
    prog: &mut Progress,
    progress: ProgressFn,
    guard: &mut WriteGuard,
    created_files: &mut Vec<PathBuf>,
    created_dirs: &mut Vec<PathBuf>,
    replaced: &mut Vec<PathBuf>,
) -> Result<bool> {
    ensure_parent_dirs(dest, out_path, created_dirs)?;
    let action = prepare_target(out_path, policy)?;
    if action == TargetAction::Skip {
        // Skip: drain the entry so solid blocks stay aligned, under
        // the same cumulative guard as written bytes (a lying
        // header must not burn unbounded CPU) and cancellable.
        guard.entry_written = 0;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            guard.check(n as u64)?;
            if !progress(prog) {
                return Err(cancelled());
            }
        }
        return Ok(false);
    }
    // Replace: stream into a temp sibling and swap in only after the
    // entry decoded cleanly, preserving the previous file on error.
    let write_target = if action == TargetAction::Replace {
        unique_temp_sibling(out_path)
    } else {
        out_path.to_path_buf()
    };
    let result = (|| -> Result<()> {
        let mut out = create_new_file(&write_target)?;
        if action == TargetAction::WriteNew {
            created_files.push(out_path.to_path_buf());
        }
        guard.entry_written = 0;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            guard.check(n as u64)?;
            out.write_all(&buf[..n])?;
            prog.done_bytes += n as u64;
            if !progress(prog) {
                return Err(cancelled());
            }
        }
        out.flush()?;
        Ok(())
    })();
    match result {
        Ok(()) => {
            if action == TargetAction::Replace {
                // A completed replacement is not partial-result
                // cleanup material: deleting it on a later failure
                // would lose both the original and the new file.
                if let Err(e) = replace_file(&write_target, out_path) {
                    let _ = std::fs::remove_file(&write_target);
                    return Err(e);
                }
                replaced.push(out_path.to_path_buf());
            }
            Ok(true)
        }
        Err(e) => {
            if action == TargetAction::Replace {
                let _ = std::fs::remove_file(&write_target);
            }
            Err(e)
        }
    }
}

fn ensure_entry_dir(dest: &Path, out_path: &Path, created_dirs: &mut Vec<PathBuf>) -> Result<()> {
    ensure_parent_dirs(dest, out_path, created_dirs)?;
    match std::fs::symlink_metadata(out_path) {
        Ok(md) => {
            if md.file_type().is_symlink() || !md.is_dir() {
                Err(Error::UnsafePath(out_path.display().to_string()))
            } else {
                Ok(())
            }
        }
        Err(_) => {
            std::fs::create_dir(out_path)?;
            created_dirs.push(out_path.to_path_buf());
            Ok(())
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn extract_zip_sel(
    path: &Path,
    dest: &Path,
    selected: Option<&[String]>,
    password: Option<&str>,
    policy: OverwritePolicy,
    prog: &mut Progress,
    progress: ProgressFn,
    guard: &mut WriteGuard,
    created_files: &mut Vec<PathBuf>,
    created_dirs: &mut Vec<PathBuf>,
    replaced: &mut Vec<PathBuf>,
) -> Result<Vec<PathBuf>> {
    let file = File::open(path)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| Error::Zip(e.to_string()))?;
    let mut extracted = Vec::new();
    for i in 0..zip.len() {
        let mut entry = match password {
            Some(pw) => zip.by_index_decrypt(i, pw.as_bytes()).map_err(zip_err)?,
            None => {
                // by_index refuses encrypted entries outright; check
                // the raw metadata first for the prompt signal.
                let raw = zip.by_index_raw(i).map_err(|e| Error::Zip(e.to_string()))?;
                if raw.encrypted() && wanted(selected, &recover_filename(raw.name_raw(), false)) {
                    return Err(Error::PasswordRequired);
                }
                drop(raw);
                zip.by_index(i).map_err(|e| Error::Zip(e.to_string()))?
            }
        };
        let name = recover_filename(entry.name_raw(), false);
        if !wanted(selected, &name) {
            continue;
        }
        if entry
            .unix_mode()
            .map(|m| m & 0o170000 == 0o120000)
            .unwrap_or(false)
        {
            return Err(Error::UnsafePath(format!("symlink entry: {name}")));
        }
        let is_dir = name.ends_with('/') || name.ends_with('\\');
        if is_dir && is_root_dir_entry(&name) {
            continue;
        }
        let out_path = enclosed_path(dest, &name)?;
        if is_dir {
            ensure_entry_dir(dest, &out_path, created_dirs)?;
            continue;
        }
        prog.current_file = name.clone();
        let wrote = copy_with_progress(
            &mut entry,
            dest,
            &out_path,
            policy,
            prog,
            progress,
            guard,
            created_files,
            created_dirs,
            replaced,
        )
        .map_err(|e| match e {
            // WinZip AES: the 2-byte verification value can pass by
            // chance (1/65536) with a wrong password; the HMAC-SHA1
            // authentication code checked at EOF is the real gate.
            Error::Io(ref io_err)
                if io_err.kind() == io::ErrorKind::InvalidData
                    && io_err.to_string().contains("authentication code") =>
            {
                Error::WrongPassword
            }
            other => other,
        })?;
        prog.done_entries += 1;
        if wrote {
            extracted.push(out_path);
        }
    }
    Ok(extracted)
}

#[allow(clippy::too_many_arguments)]
fn extract_7z_sel(
    path: &Path,
    dest: &Path,
    selected: Option<&[String]>,
    password: Option<&str>,
    policy: OverwritePolicy,
    prog: &mut Progress,
    progress: ProgressFn,
    guard: &mut WriteGuard,
    created_files: &mut Vec<PathBuf>,
    created_dirs: &mut Vec<PathBuf>,
    replaced: &mut Vec<PathBuf>,
) -> Result<Vec<PathBuf>> {
    let pw = match password {
        Some(pw) => sevenz_rust2::Password::new(pw),
        None => sevenz_rust2::Password::empty(),
    };
    let mut reader = sevenz_rust2::ArchiveReader::open(path, pw).map_err(sevenz_err)?;
    let mut extracted = Vec::new();
    let mut failure: Option<Error> = None;
    let dest_buf = dest.to_path_buf();
    let selected_owned: Option<Vec<String>> = selected.map(|s| s.to_vec());
    let result = reader.for_each_entries(|entry, entry_reader| {
        if failure.is_some() {
            return Ok(false);
        }
        let name = crate::filename::compose_hangul(&entry.name);
        if !wanted(selected_owned.as_deref(), &name) {
            // Drain so solid blocks stay aligned, counting drained
            // bytes against the same total/ratio guard: selective
            // extraction must not decompress an uncounted bomb.
            guard.entry_written = 0;
            let mut limited = entry_reader.take(entry.size);
            let mut buf = [0u8; 64 * 1024];
            loop {
                match limited.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if let Err(e) = guard.check(n as u64) {
                            failure = Some(e);
                            return Ok(false);
                        }
                        if !progress(prog) {
                            failure = Some(cancelled());
                            return Ok(false);
                        }
                    }
                    Err(_) => break,
                }
            }
            return Ok(true);
        }
        if entry.is_directory && is_root_dir_entry(&name) {
            return Ok(true);
        }
        match enclosed_path(&dest_buf, &name) {
            Ok(out_path) => {
                if entry.has_windows_attributes && entry.windows_attributes & 0x400 != 0 {
                    failure = Some(Error::UnsafePath(format!("symlink entry: {name}")));
                    return Ok(false);
                }
                if entry.is_directory {
                    if let Err(e) = ensure_entry_dir(&dest_buf, &out_path, created_dirs) {
                        failure = Some(e);
                        return Ok(false);
                    }
                    return Ok(true);
                }
                prog.current_file = name.clone();
                let mut limited = entry_reader.take(entry.size);
                match copy_with_progress(
                    &mut limited,
                    &dest_buf,
                    &out_path,
                    policy,
                    prog,
                    progress,
                    guard,
                    created_files,
                    created_dirs,
                    replaced,
                ) {
                    Ok(wrote) => {
                        prog.done_entries += 1;
                        if wrote {
                            extracted.push(out_path);
                        }
                        Ok(true)
                    }
                    Err(e) => {
                        failure = Some(e);
                        Ok(false)
                    }
                }
            }
            Err(e) => {
                failure = Some(e);
                Ok(false)
            }
        }
    });
    if let Some(e) = failure {
        return Err(e);
    }
    result.map_err(sevenz_err)?;
    Ok(extracted)
}

#[allow(clippy::too_many_arguments)]
fn extract_alz_egg_sel(
    path: &Path,
    format: Format,
    dest: &Path,
    selected: Option<&[String]>,
    password: Option<&str>,
    policy: OverwritePolicy,
    prog: &mut Progress,
    progress: ProgressFn,
    guard: &mut WriteGuard,
    created_files: &mut Vec<PathBuf>,
    created_dirs: &mut Vec<PathBuf>,
    replaced: &mut Vec<PathBuf>,
) -> Result<Vec<PathBuf>> {
    let archive = parse_alz_egg(path, format)?;
    // Solid EGG decompresses the whole block for any entry, including
    // unselected ones the listing guard never counted. Cap the full
    // declared total first, then decompress exactly once (the old
    // per-entry path re-decompressed the block for every entry).
    let mut solid_datas: Option<Vec<Option<Vec<u8>>>> = None;
    if archive.is_solid {
        let lim = limits();
        let mut total = 0u64;
        for e in &archive.entries {
            if e.uncompressed_size > lim.max_entry_bytes {
                return Err(Error::Bomb(format!(
                    "entry {} declared {} > limit {}",
                    e.name, e.uncompressed_size, lim.max_entry_bytes
                )));
            }
            total = total.saturating_add(e.uncompressed_size);
        }
        let packed = packed_size(path, format);
        formats::check_declared(packed, total, &lim).map_err(|e| Error::Bomb(e.to_string()))?;
        let all = archive
            .extract_all_with_password(password)
            .map_err(alz_egg_err)?;
        solid_datas = Some(all.into_iter().map(|(_, d)| Some(d)).collect());
    }
    let mut extracted = Vec::new();
    for (idx, entry) in archive.entries.iter().enumerate() {
        if !wanted(selected, &entry.name) {
            continue;
        }
        let is_dir = entry.name.ends_with('/') || entry.name.ends_with('\\');
        if is_dir && is_root_dir_entry(&entry.name) {
            continue;
        }
        let out_path = enclosed_path(dest, &entry.name)?;
        if is_dir {
            ensure_entry_dir(dest, &out_path, created_dirs)?;
            continue;
        }
        prog.current_file = entry.name.clone();
        if !progress(prog) {
            return Err(cancelled());
        }
        let data = match &mut solid_datas {
            Some(datas) => datas[idx].take().unwrap_or_default(),
            None => archive
                .extract_with_password(entry, password)
                .map_err(alz_egg_err)?,
        };
        guard.entry_written = 0;
        guard.check(data.len() as u64)?;
        ensure_parent_dirs(dest, &out_path, created_dirs)?;
        let action = prepare_target(&out_path, policy)?;
        if action == TargetAction::Skip {
            prog.done_entries += 1;
            continue;
        }
        let write_target = if action == TargetAction::Replace {
            unique_temp_sibling(&out_path)
        } else {
            out_path.clone()
        };
        let mut out = match create_new_file(&write_target) {
            Ok(f) => f,
            Err(e) => return Err(e),
        };
        if action == TargetAction::WriteNew {
            created_files.push(out_path.clone());
        }
        let write_result = (|| -> Result<()> {
            out.write_all(&data)?;
            out.flush()?;
            Ok(())
        })();
        drop(out);
        if let Err(e) = write_result {
            if action == TargetAction::Replace {
                let _ = std::fs::remove_file(&write_target);
            }
            return Err(e);
        }
        if action == TargetAction::Replace {
            if let Err(e) = replace_file(&write_target, &out_path) {
                let _ = std::fs::remove_file(&write_target);
                return Err(e);
            }
            replaced.push(out_path.clone());
        }
        prog.done_bytes += data.len() as u64;
        prog.done_entries += 1;
        if !progress(prog) {
            return Err(cancelled());
        }
        extracted.push(out_path);
    }
    Ok(extracted)
}

/// RAR/TAR family/ISO: formats crate의 선택 콜백으로 선택 항목만
/// 목적지에 직접 쓴다. 임시 폴더에 전체를 먼저 푸는 경로는 없다.
/// 덮어쓰기 정책은 콜백이 항목별로 결정한다(Skip은 쓰지 않고,
/// Replace는 임시 형제 파일에 쓴 뒤 성공 후 교체).
#[allow(clippy::too_many_arguments)]
fn extract_formats_sel(
    path: &Path,
    format: Format,
    dest: &Path,
    selected: Option<&[String]>,
    password: Option<&str>,
    policy: OverwritePolicy,
    prog: &mut Progress,
    progress: ProgressFn,
    created_files: &mut Vec<PathBuf>,
    created_dirs: &mut Vec<PathBuf>,
    replaced: &mut Vec<PathBuf>,
) -> Result<Vec<PathBuf>> {
    let packed = std::fs::metadata(path).map(|m| m.len()).ok();
    let dest_buf = dest.to_path_buf();
    let selected_owned: Option<Vec<String>> = selected.map(|s| s.to_vec());
    // Replace 항목: (임시 형제 파일, 최종 경로)
    let mut replacements: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut skipped_selected = 0usize;

    let report = {
        let mut selector =
            |meta: &formats::EntryMeta<'_>| -> formats::Result<formats::EntryDisposition> {
                let name = crate::filename::compose_hangul(meta.name);
                if !wanted(selected_owned.as_deref(), &name) {
                    return Ok(formats::EntryDisposition::Skip);
                }
                let encode = |e: Error| -> formats::Error {
                    match e {
                        Error::AlreadyExists(p) => {
                            formats::Error::Callback(format!("already-exists:{p}"))
                        }
                        Error::UnsafePath(m) => formats::Error::Callback(format!("unsafe:{m}")),
                        other => formats::Error::Callback(other.to_string()),
                    }
                };
                if meta.is_dir && is_root_dir_entry(&name) {
                    return Ok(formats::EntryDisposition::Skip);
                }
                let target = enclosed_path(&dest_buf, &name).map_err(encode)?;
                if meta.is_dir {
                    ensure_entry_dir(&dest_buf, &target, created_dirs).map_err(encode)?;
                    return Ok(formats::EntryDisposition::Skip);
                }
                prog.current_file = name.clone();
                if !progress(prog) {
                    return Err(formats::Error::Callback("cancelled".into()));
                }
                match prepare_target(&target, policy).map_err(encode)? {
                    TargetAction::Skip => {
                        skipped_selected += 1;
                        prog.done_entries += 1;
                        if !progress(prog) {
                            return Err(formats::Error::Callback("cancelled".into()));
                        }
                        Ok(formats::EntryDisposition::Skip)
                    }
                    TargetAction::WriteNew => {
                        ensure_parent_dirs(&dest_buf, &target, created_dirs).map_err(encode)?;
                        // Not pre-registered: if create_new loses a
                        // race to an existing file, cleanup must not
                        // delete that file. Registered after success
                        // from the report below.
                        Ok(formats::EntryDisposition::WriteTo(target))
                    }
                    TargetAction::Replace => {
                        ensure_parent_dirs(&dest_buf, &target, created_dirs).map_err(encode)?;
                        let temp = unique_temp_sibling(&target);
                        created_files.push(temp.clone());
                        replacements.push((temp.clone(), target));
                        Ok(formats::EntryDisposition::WriteTo(temp))
                    }
                }
            };
        let sel: formats::EntrySelector<'_> = &mut selector;
        let result = match format {
            Format::Rar => formats::extract_rar_with_selector(
                path,
                dest,
                password.map(|p| p.as_bytes()),
                &limits(),
                Some(sel),
            ),
            Format::Iso => formats::extract_iso_with_selector(path, dest, &limits(), Some(sel)),
            Format::Tar => formats::extract_tar_with_selector(
                File::open(path)?,
                dest,
                packed,
                &limits(),
                Some(sel),
            ),
            Format::TarGz => formats::extract_tar_gz_with_selector(
                File::open(path)?,
                dest,
                packed,
                &limits(),
                Some(sel),
            ),
            Format::TarBz2 => formats::extract_tar_bz2_with_selector(
                File::open(path)?,
                dest,
                packed,
                &limits(),
                Some(sel),
            ),
            Format::TarXz => formats::extract_tar_xz_with_selector(
                File::open(path)?,
                dest,
                packed,
                &limits(),
                Some(sel),
            ),
            Format::TarZst => formats::extract_tar_zst_with_selector(
                File::open(path)?,
                dest,
                packed,
                &limits(),
                Some(sel),
            ),
            _ => unreachable!(),
        };
        result.map_err(|e| match e {
            formats::Error::Bomb(m) => Error::Bomb(m),
            formats::Error::UnsafePath(m) => Error::UnsafePath(m),
            formats::Error::Callback(m) => {
                if m == "cancelled" {
                    cancelled()
                } else if let Some(p) = m.strip_prefix("already-exists:") {
                    Error::AlreadyExists(p.to_string())
                } else if let Some(u) = m.strip_prefix("unsafe:") {
                    Error::UnsafePath(u.to_string())
                } else {
                    other_err(m)
                }
            }
            other => other_err(other.to_string()),
        })?
    };

    // Register WriteNew outputs now that they exist (see selector).
    for entry in &report.entries {
        if !entry.is_dir
            && !replacements
                .iter()
                .any(|(temp, _)| *temp == entry.written_path)
        {
            created_files.push(entry.written_path.clone());
        }
    }
    // Replace 항목을 최종 경로로 교체한다. 교체 완료분은 정리
    // 대상이 아니다(원본·새본 동시 소실 방지).
    let mut extracted = Vec::new();
    for entry in &report.entries {
        if entry.is_dir {
            continue;
        }
        let final_path = match replacements
            .iter()
            .find(|(temp, _)| *temp == entry.written_path)
        {
            Some((temp, target)) => {
                replace_file(temp, target)?;
                replaced.push(target.clone());
                target.clone()
            }
            None => entry.written_path.clone(),
        };
        extracted.push(final_path);
    }
    prog.done_bytes = report.total_bytes;
    prog.done_entries = report.entries.iter().filter(|e| !e.is_dir).count() + skipped_selected;
    progress(prog);
    Ok(extracted)
}

/// "알아서 풀기": plan with the shell rules, then extract next to the
/// archive. Returns (destination folder, extracted files, warnings).
pub fn smart_extract(
    path: &Path,
    progress: ProgressFn,
) -> Result<(PathBuf, Vec<PathBuf>, Vec<String>)> {
    smart_extract_with_password(path, None, progress)
}

/// Like [`smart_extract`], with a password for encrypted archives.
/// Without one, an encrypted archive fails with
/// [`Error::PasswordRequired`] before anything is written.
pub fn smart_extract_with_password(
    path: &Path,
    password: Option<&str>,
    progress: ProgressFn,
) -> Result<(PathBuf, Vec<PathBuf>, Vec<String>)> {
    let resolved = resolve_password(path, password);
    let password = resolved.as_deref();
    if !progress(&Progress::default()) {
        return Err(cancelled());
    }
    let listing = list_archive_with_password(path, password)?;
    // Listing a large archive takes a while; honour a cancel before planning.
    if !progress(&Progress::default()) {
        return Err(cancelled());
    }
    // A bare relative file name ("big.zip") has parent "" — normalize
    // to "." or ensure_dest_dir("") fails with ENOENT.
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let existing: Vec<String> = std::fs::read_dir(&parent)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    let info = shell::extract_smart::ArchiveInfo {
        archive_file_name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        entries: listing
            .entries
            .iter()
            .map(|e| shell::extract_smart::EntryInfo {
                path: e.name.clone(),
                is_dir: e.is_dir,
                size: e.size,
                is_symlink: e.is_symlink,
            })
            .collect(),
        compressed_size: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        encrypted: listing.encrypted,
        split: if listing.split {
            shell::extract_smart::SplitInfo::Split {
                is_first_volume: true,
                missing_volumes: vec![],
            }
        } else {
            shell::extract_smart::SplitInfo::NotSplit
        },
    };
    let plan =
        shell::extract_smart::plan(&info, &existing, &shell::extract_smart::Options::default())
            .map_err(|blocks| other_err(format!("해제를 시작할 수 없습니다: {blocks:?}")))?;
    let mut warnings: Vec<String> = plan
        .warnings
        .iter()
        .map(|w| match w {
            shell::extract_smart::Warning::BombRatio { ratio } => {
                format!("압축 폭탄 의심: 해제 크기가 압축 파일의 약 {ratio}배입니다")
            }
        })
        .collect();
    for w in &listing.warnings {
        if !warnings.contains(w) {
            warnings.push(w.clone());
        }
    }
    if plan.needs_password && password.is_none() {
        return Err(Error::PasswordRequired);
    }
    let dest = match &plan.destination {
        shell::extract_smart::Destination::CurrentFolder => parent.clone(),
        shell::extract_smart::Destination::NewFolder(name) => parent.join(name),
    };
    // Single-file archive whose output already exists: policy is Ask;
    // until the UI confirms, refuse instead of overwriting.
    if listing.entries.len() == 1 && !listing.entries[0].is_dir {
        let target = parent.join(&listing.entries[0].name);
        if target.symlink_metadata().is_ok() && target != *path {
            return Err(other_err(format!(
                "같은 이름의 파일이 이미 있습니다: {}",
                target.display()
            )));
        }
    }
    // Top-folder collision: extract to a temp folder first, then move
    // the top folder to the collision-free name (never merge into the
    // existing folder).
    if let Some((from, to)) = &plan.top_folder_rename {
        // H2: unpredictable unique temp dir next to the archive;
        // only this directory (created by us) is ever removed.
        let tmp = create_unique_dir(&parent, ".jangmunzip-tmp-")?;
        let result = (|| -> Result<Vec<PathBuf>> {
            let files = extract_archive_with_password(path, &tmp, None, password, progress)?;
            let from_path = tmp.join(from);
            let to_path = parent.join(to);
            if to_path.symlink_metadata().is_ok() {
                return Err(Error::AlreadyExists(to_path.display().to_string()));
            }
            std::fs::rename(&from_path, &to_path).or_else(|_| {
                // Cross-device fallback: copy tree then remove.
                fn copy_tree(src: &Path, dst: &Path) -> io::Result<()> {
                    std::fs::create_dir(dst)?;
                    for e in std::fs::read_dir(src)?.flatten() {
                        let target = dst.join(e.file_name());
                        let ft = e.file_type()?;
                        if ft.is_symlink() {
                            continue;
                        } else if ft.is_dir() {
                            copy_tree(&e.path(), &target)?;
                        } else if ft.is_file() {
                            let mut src_f = File::open(e.path())?;
                            let mut dst_f = std::fs::OpenOptions::new()
                                .write(true)
                                .create_new(true)
                                .open(&target)?;
                            io::copy(&mut src_f, &mut dst_f)?;
                        }
                    }
                    Ok(())
                }
                copy_tree(&from_path, &to_path)
            })?;
            Ok(files
                .into_iter()
                .map(|f| {
                    // tmp/<from>/... -> parent/<to>/...
                    match f.strip_prefix(tmp.join(from)) {
                        Ok(rel) => parent.join(to).join(rel),
                        Err(_) => f,
                    }
                })
                .collect())
        })();
        let _ = std::fs::remove_dir_all(&tmp);
        let files = result?;
        // Rename keeps ADS, but the cross-device copy fallback does
        // not; re-apply the stamp at the final paths (idempotent).
        motw::propagate_from_archive(path, &files);
        return Ok((parent.join(to), files, warnings));
    }
    let files = extract_archive_with_password(path, &dest, None, password, progress)?;
    Ok((dest, files, warnings))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateFormat {
    Zip,
    SevenZ,
}

/// Collect inputs under `root` (file or folder). Folder contents are
/// stored under the folder name. Symlinks are skipped.
pub fn collect_inputs(root: &Path) -> Result<Vec<ArchiveInput>> {
    let mut inputs = Vec::new();
    if root.is_file() {
        inputs.push(ArchiveInput::new(
            root.file_name().unwrap_or_default().to_string_lossy(),
            root.to_path_buf(),
        ));
        return Ok(inputs);
    }
    let base_name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "archive".into());
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<ArchiveInput>) -> Result<()> {
        let mut entries: Vec<_> = std::fs::read_dir(dir)?.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = format!("{prefix}/{name}");
            let ft = entry.file_type()?;
            if ft.is_dir() {
                walk(&path, &rel, out)?;
            } else if ft.is_file() {
                out.push(ArchiveInput::new(rel, path));
            }
        }
        Ok(())
    }
    walk(root, &base_name, &mut inputs)?;
    Ok(inputs)
}

/// 압축 추가 옵션.
#[derive(Debug, Clone, Default)]
pub struct CreateOptions {
    /// 분할 크기(바이트). Some이면 `이름.zip.001`, `이름.zip.002`…
    /// (7Z도 `이름.7z.001`…) 볼륨으로 나눈다. 최소 1KiB.
    pub split_size: Option<u64>,
    /// 암호 압축 비밀번호. 지원 형식은 용량 실측으로 정한
    /// 7Z AES-256뿐이며, ZIP과 함께 지정하면 오류를 낸다.
    /// (thin LTO 실측: 7Z AES 14,173,936B < ZIP AES 14,208,112B)
    pub password: Option<String>,
}

/// Create ZIP/7Z from inputs. level: 0 fast, 1 normal, 2 maximum.
pub fn create_archive(
    inputs: &[ArchiveInput],
    output: &Path,
    format: CreateFormat,
    level: i32,
    progress: ProgressFn,
) -> Result<()> {
    create_archive_with_options(
        inputs,
        output,
        format,
        level,
        &CreateOptions::default(),
        progress,
    )
    .map(|_| ())
}

/// Create with split/password options. Returns the created file(s):
/// one path normally, or every volume path for a split archive.
pub fn create_archive_with_options(
    inputs: &[ArchiveInput],
    output: &Path,
    format: CreateFormat,
    level: i32,
    options: &CreateOptions,
    progress: ProgressFn,
) -> Result<Vec<PathBuf>> {
    create_archive_impl(inputs, output, format, level, options, false, progress)
}

/// Like [`create_archive_with_options`], but replaces existing output (the
/// user confirmed the overwrite). The old archive stays untouched until
/// the new one is completely written next to it, so a failed or cancelled
/// compression never loses it. Symlinks and folders are never replaced.
///
/// For split output, the old volume set (`.001`, `.002`, … up to the first
/// gap) is replaced as a whole; an unsplit file of the same base name is
/// left alone.
pub fn create_archive_overwriting(
    inputs: &[ArchiveInput],
    output: &Path,
    format: CreateFormat,
    level: i32,
    options: &CreateOptions,
    progress: ProgressFn,
) -> Result<Vec<PathBuf>> {
    create_archive_impl(inputs, output, format, level, options, true, progress)
}

fn create_archive_impl(
    inputs: &[ArchiveInput],
    output: &Path,
    format: CreateFormat,
    level: i32,
    options: &CreateOptions,
    overwrite: bool,
    progress: ProgressFn,
) -> Result<Vec<PathBuf>> {
    // M7: output name sanitization + no overwrite. The archive is
    // written to a unique temp sibling and published by hard link,
    // which fails instead of replacing an existing file. With
    // `overwrite`, the finished temp file is renamed over the old one.
    let out_name = output
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    validate_output_name(&out_name)?;
    let old_volumes = if !overwrite {
        if output.symlink_metadata().is_ok() {
            return Err(Error::AlreadyExists(output.display().to_string()));
        }
        Vec::new()
    } else if options.split_size.is_some() {
        existing_volumes(output)?
    } else {
        replaceable_file(output)?;
        Vec::new()
    };
    for input in inputs {
        for part in input.name.replace('\\', "/").split('/') {
            if !part.is_empty() && part != "." {
                validate_component(part)?;
            }
        }
        if input.name.starts_with('/') || input.name.starts_with('\\') {
            return Err(Error::UnsafePath(input.name.clone()));
        }
    }
    // 동일 이름 중복 입력 차단 (표기 차이 포함).
    let mut seen_inputs: HashSet<String> = HashSet::new();
    for input in inputs {
        if !seen_inputs.insert(canonical_entry_key(&input.name)) {
            return Err(Error::UnsafePath(format!(
                "duplicate entry: {}",
                input.name
            )));
        }
    }
    if let Some(size) = options.split_size {
        if size < 1024 {
            return Err(other_err("분할 크기는 최소 1KB 이상이어야 합니다".into()));
        }
    }
    if let Some(pw) = &options.password {
        if pw.is_empty() {
            return Err(other_err("비밀번호가 비어 있습니다".into()));
        }
        #[cfg(all(not(feature = "zip-aes"), not(feature = "sevenz-aes")))]
        {
            let _ = pw;
            return Err(other_err("암호 압축이 비활성화된 빌드입니다".into()));
        }
        #[cfg(all(feature = "zip-aes", not(feature = "sevenz-aes")))]
        if format != CreateFormat::Zip {
            return Err(other_err(
                "암호 압축은 ZIP AES-256만 지원합니다. 형식을 ZIP으로 바꿔 주세요".into(),
            ));
        }
        #[cfg(all(feature = "sevenz-aes", not(feature = "zip-aes")))]
        if format != CreateFormat::SevenZ {
            return Err(other_err(
                "암호 압축은 7Z AES-256만 지원합니다. 형식을 7Z로 바꿔 주세요".into(),
            ));
        }
    }
    let temp_output = unique_temp_sibling(output);
    let result = create_archive_inner(
        inputs,
        &temp_output,
        format,
        level,
        options.password.as_deref(),
        progress,
    );
    match result {
        Ok(()) => match options.split_size {
            None => {
                let published = if overwrite {
                    publish_over_existing(&temp_output, output)
                } else {
                    publish_no_overwrite(&temp_output, output)
                };
                published.map(|_| vec![output.to_path_buf()])
            }
            Some(size) => {
                let volumes = if old_volumes.is_empty() {
                    publish_split_volumes(&temp_output, output, size, progress)
                } else {
                    replace_split_volumes(&temp_output, output, size, &old_volumes, progress)
                };
                let _ = std::fs::remove_file(&temp_output);
                volumes
            }
        },
        Err(e) => {
            let _ = std::fs::remove_file(&temp_output);
            Err(e)
        }
    }
}

/// True when a regular file that may be replaced exists at `path`, false
/// when nothing does. A symlink or folder is refused.
fn replaceable_file(path: &Path) -> Result<bool> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Error::Io(e)),
        Ok(md) if md.is_file() => Ok(true),
        Ok(_) => Err(Error::UnsafePath(path.display().to_string())),
    }
}

/// Swap the finished temp archive in over `output`. Both are in the same
/// folder, so this is a plain rename; on failure the old file is intact.
fn publish_over_existing(temp: &Path, output: &Path) -> Result<()> {
    let result = match replaceable_file(output) {
        Ok(true) => std::fs::rename(temp, output).map_err(Error::Io),
        Ok(false) => publish_no_overwrite(temp, output),
        Err(e) => Err(e),
    };
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    result
}

/// `output` + `.NNN` (1-based volume number).
fn split_volume_path(output: &Path, number: u64) -> PathBuf {
    let mut os = output.as_os_str().to_owned();
    os.push(format!(".{number:03}"));
    PathBuf::from(os)
}

/// Existing volumes of `output` from `.001` up to the first gap.
fn existing_volumes(output: &Path) -> Result<Vec<PathBuf>> {
    let mut volumes = Vec::new();
    for number in 1..=999 {
        let volume = split_volume_path(output, number);
        if !replaceable_file(&volume)? {
            break;
        }
        volumes.push(volume);
    }
    Ok(volumes)
}

/// Replace the volume set `old` with a new one. New volumes are written
/// under a temp name first; then the old ones are moved aside, the new
/// ones moved in, and only after that the old ones deleted. Any failure
/// before the end puts the old set back.
fn replace_split_volumes(
    temp_archive: &Path,
    output: &Path,
    split_size: u64,
    old: &[PathBuf],
    progress: ProgressFn,
) -> Result<Vec<PathBuf>> {
    let staged_base = unique_temp_sibling(output);
    let staged = publish_split_volumes(temp_archive, &staged_base, split_size, progress)?;
    let targets: Vec<PathBuf> = (1..=staged.len() as u64)
        .map(|number| split_volume_path(output, number))
        .collect();
    let backup_base = unique_temp_sibling(output);
    // (current place, original place) of everything moved so far.
    let mut backups: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut published: Vec<PathBuf> = Vec::new();
    let result = (|| -> Result<()> {
        for (i, volume) in old.iter().enumerate() {
            let backup = split_volume_path(&backup_base, i as u64 + 1);
            std::fs::rename(volume, &backup)?;
            backups.push((backup, volume.clone()));
        }
        for (from, to) in staged.iter().zip(&targets) {
            // Fails instead of replacing a stray volume past the old set.
            publish_no_overwrite(from, to)?;
            published.push(to.clone());
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            for (backup, _) in &backups {
                let _ = std::fs::remove_file(backup);
            }
            Ok(targets)
        }
        Err(e) => {
            for file in published.iter().chain(&staged) {
                let _ = std::fs::remove_file(file);
            }
            for (backup, original) in &backups {
                let _ = std::fs::rename(backup, original);
            }
            Err(e)
        }
    }
}

/// 완성된 임시 아카이브를 `output.001`, `output.002`… 볼륨으로
/// 나눠 발행한다. 기존 볼륨은 덮어쓰지 않고, 실패하면 이번에 만든
/// 볼륨만 지운다.
fn publish_split_volumes(
    temp_archive: &Path,
    output: &Path,
    split_size: u64,
    progress: ProgressFn,
) -> Result<Vec<PathBuf>> {
    let total = std::fs::metadata(temp_archive)?.len();
    let count = total.div_ceil(split_size).max(1);
    if count > 999 {
        return Err(other_err(format!(
            "분할 볼륨이 999개를 넘습니다 ({count}개). 분할 크기를 키워 주세요"
        )));
    }
    let volume_path = |i: u64| split_volume_path(output, i + 1);
    for i in 0..count {
        let vol = volume_path(i);
        if vol.symlink_metadata().is_ok() {
            return Err(Error::AlreadyExists(vol.display().to_string()));
        }
    }
    let mut src = File::open(temp_archive)?;
    let mut created: Vec<PathBuf> = Vec::new();
    let mut prog = Progress {
        total_bytes: total,
        total_entries: count as usize,
        ..Default::default()
    };
    let result = (|| -> Result<Vec<PathBuf>> {
        let mut remaining = total;
        for i in 0..count {
            let vol = volume_path(i);
            let mut out = create_new_file(&vol)?;
            created.push(vol.clone());
            let mut left = split_size.min(remaining);
            let mut buf = [0u8; 64 * 1024];
            while left > 0 {
                let want = (buf.len() as u64).min(left) as usize;
                let n = src.read(&mut buf[..want])?;
                if n == 0 {
                    break;
                }
                out.write_all(&buf[..n])?;
                left -= n as u64;
                remaining -= n as u64;
                prog.done_bytes += n as u64;
                if !progress(&prog) {
                    return Err(cancelled());
                }
            }
            out.flush()?;
            prog.done_entries += 1;
            prog.current_file = vol
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !progress(&prog) {
                return Err(cancelled());
            }
        }
        Ok(created.clone())
    })();
    if result.is_err() {
        for vol in &created {
            let _ = std::fs::remove_file(vol);
        }
    }
    result
}

/// 7Z 압축 단계 매핑. lzma-rust2의 preset 5 이상(Normal 모드,
/// nice_len 32+)은 순수 Rust 구현에서 큰 파일에 비정상적으로
/// 느리다(2026-12-20 실측: text10 preset6 단일 46초 vs preset3
/// 2초대). 그래서 보통은 Fast 모드 상한인 preset 3, 최대는
/// preset 6에 nice_len 16으로 제한한다. 큰 항목은 LZMA2
/// 멀티스레드(청크=사전 크기)로 나눠 압축한다.
fn sevenz_lzma2_options(
    level: i32,
    entry_size: u64,
) -> sevenz_rust2::encoder_options::Lzma2Options {
    // 작은 항목은 최대 단계(Normal 모드)의 항목별 비용이
    // 압축률 이득보다 커서 보통 단계로 제한한다.
    let level = if entry_size < 256 << 10 {
        level.min(1)
    } else {
        level
    };
    let (preset, preset_dict, nice_len): (u32, u32, u32) = match level {
        0 => (1, 1 << 20, 0),
        2 => (6, 8 << 20, 16),
        _ => (3, 4 << 20, 0),
    };
    // 작은 항목마다 큰 사전을 잡지 않는다(작은 파일 다수에서
    // 항목별 인코더 초기화가 지배적이다).
    let dict = preset_dict.min(
        (entry_size
            .max(1)
            .next_power_of_two()
            .min(preset_dict as u64) as u32)
            .max(16 << 10),
    );
    let threads = if entry_size >= 8 << 20 {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .clamp(1, 8) as u32
    } else {
        1
    };
    let mut options = if threads > 1 {
        sevenz_rust2::encoder_options::Lzma2Options::from_level_mt(preset, threads, dict as u64)
    } else {
        sevenz_rust2::encoder_options::Lzma2Options::from_level(preset)
    };
    options.set_dictionary_size(dict);
    if nice_len > 0 {
        options.set_nice_len(nice_len);
    }
    options
}

/// 압축이 안 되는 데이터(난수·이미 압축된 파일)는 LZMA가
/// 64KiB 청크마다 압축을 시도한 뒤에야 저장으로 되돌려
/// 비정상적으로 느리다(random50 빠름 120초 초과 실측).
/// 시작·중간·끝 표본의 바이트 엔트로피가 모두 높으면
/// COPY(무압축 저장)로 바로 넣는다.
fn looks_incompressible(path: &Path, size: u64) -> bool {
    const SAMPLE: u64 = 64 << 10;
    if size < 1 << 20 {
        return false;
    }
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut buf = vec![0u8; SAMPLE as usize];
    for offset in [0, size / 2, size - SAMPLE] {
        if file.seek(SeekFrom::Start(offset)).is_err() {
            return false;
        }
        let mut read = 0usize;
        while read < buf.len() {
            match file.read(&mut buf[read..]) {
                Ok(0) => break,
                Ok(n) => read += n,
                Err(_) => return false,
            }
        }
        if read == 0 {
            return false;
        }
        let mut counts = [0u32; 256];
        for &b in &buf[..read] {
            counts[b as usize] += 1;
        }
        let n = read as f64;
        let entropy: f64 = counts
            .iter()
            .filter(|&&c| c > 0)
            .map(|&c| {
                let p = c as f64 / n;
                -p * p.log2()
            })
            .sum();
        if entropy <= 7.85 {
            return false;
        }
    }
    true
}

/// 항목 하나의 7Z 인코더 체인. 압축 불가 데이터는 COPY,
/// 그 외에는 단계별 LZMA2. 비밀번호가 있으면 AES를 뒤에 붙인다.
pub(crate) fn sevenz_methods(
    level: i32,
    input: &ArchiveInput,
    password: Option<&str>,
) -> Vec<sevenz_rust2::EncoderConfiguration> {
    let entry_size = std::fs::metadata(&input.source)
        .map(|m| m.len())
        .unwrap_or(0);
    #[cfg_attr(not(feature = "sevenz-aes"), allow(unused_mut))]
    let mut methods: Vec<sevenz_rust2::EncoderConfiguration> =
        if looks_incompressible(&input.source, entry_size) {
            vec![sevenz_rust2::EncoderConfiguration::new(
                sevenz_rust2::EncoderMethod::COPY,
            )]
        } else {
            vec![sevenz_lzma2_options(level, entry_size).into()]
        };
    #[cfg(feature = "sevenz-aes")]
    if let Some(pw) = password {
        methods.push(
            sevenz_rust2::encoder_options::AesEncoderOptions::new(sevenz_rust2::Password::new(pw))
                .into(),
        );
    }
    #[cfg(not(feature = "sevenz-aes"))]
    let _ = password;
    methods
}

fn create_archive_inner(
    inputs: &[ArchiveInput],
    output: &Path,
    format: CreateFormat,
    level: i32,
    password: Option<&str>,
    progress: ProgressFn,
) -> Result<()> {
    let total_bytes: u64 = inputs
        .iter()
        .map(|i| std::fs::metadata(&i.source).map(|m| m.len()).unwrap_or(0))
        .sum();
    let mut prog = Progress {
        total_bytes,
        total_entries: inputs.len(),
        ..Default::default()
    };
    if !progress(&prog) {
        return Err(cancelled());
    }
    match format {
        CreateFormat::Zip => {
            let zip_level = match level {
                0 => Some(1),
                2 => Some(9),
                _ => Some(6),
            };
            let file = create_new_file(output)?;
            let mut writer = zip::ZipWriter::new(file);
            #[cfg_attr(not(feature = "zip-aes"), allow(unused_mut))]
            let mut options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)
                .compression_level(zip_level)
                .large_file(true);
            #[cfg(feature = "zip-aes")]
            if let Some(pw) = password {
                options = options.with_aes_encryption(zip::AesMode::Aes256, pw);
            }
            #[cfg(not(feature = "zip-aes"))]
            let _ = password;
            for input in inputs {
                writer
                    .start_file(input.name.clone(), options)
                    .map_err(|e| Error::Zip(e.to_string()))?;
                prog.current_file = input.name.clone();
                let mut src = File::open(&input.source)?;
                let mut buf = [0u8; 64 * 1024];
                loop {
                    let n = src.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    writer.write_all(&buf[..n])?;
                    prog.done_bytes += n as u64;
                    if !progress(&prog) {
                        drop(writer);
                        let _ = std::fs::remove_file(output);
                        return Err(cancelled());
                    }
                }
                prog.done_entries += 1;
            }
            writer.finish().map_err(|e| Error::Zip(e.to_string()))?;
        }
        CreateFormat::SevenZ => {
            // Claim the unique temp name first so a planted symlink
            // cannot redirect the truncating create below.
            drop(create_new_file(output)?);
            let mut writer = sevenz_rust2::ArchiveWriter::create(output).map_err(sevenz_err)?;
            writer.set_encrypt_header(false);
            for input in inputs {
                // 항목마다 인코더를 고른다(압축 불가 데이터 COPY,
                // 큰 항목 멀티스레드 등 sevenz_methods 참조).
                writer.set_content_methods(sevenz_methods(level, input, password));
                prog.current_file = input.name.clone();
                if !progress(&prog) {
                    drop(writer);
                    let _ = std::fs::remove_file(output);
                    return Err(cancelled());
                }
                let entry =
                    sevenz_rust2::ArchiveEntry::from_path(&input.source, input.name.clone());
                // sevenz-rust2 writer는 4KiB씩 읽으므로 큰 버퍼로 감싼다.
                let src = BufReader::with_capacity(256 << 10, File::open(&input.source)?);
                writer
                    .push_archive_entry(entry, Some(src))
                    .map_err(sevenz_err)?;
                prog.done_bytes += std::fs::metadata(&input.source)
                    .map(|m| m.len())
                    .unwrap_or(0);
                prog.done_entries += 1;
                if !progress(&prog) {
                    drop(writer);
                    let _ = std::fs::remove_file(output);
                    return Err(cancelled());
                }
            }
            writer.finish().map_err(Error::Io)?;
        }
    }
    prog.done_bytes = prog.total_bytes;
    progress(&prog);
    Ok(())
}

/// Verify a password against the first encrypted entry without writing
/// anything. `Ok(true)` also when the archive is not encrypted (or the
/// format has no cheap check, e.g. RAR: extraction will surface it).
/// Wrong passwords fail with [`Error::WrongPassword`] where the format
/// can tell (ALZ/EGG, ZIP).
pub fn verify_password(path: &Path, password: &str) -> Result<bool> {
    let attempt = |pw: &str| match join_split_volumes(path)? {
        Some(joined) => verify_password_inner(&joined.path, pw),
        None => verify_password_inner(path, pw),
    };
    match attempt(password) {
        Err(Error::WrongPassword) => match nfc_password(password) {
            Some(nfc) => attempt(&nfc),
            None => Err(Error::WrongPassword),
        },
        other => other,
    }
}

fn verify_password_inner(path: &Path, password: &str) -> Result<bool> {
    // Header-encrypted 7Z: a wrong password already fails here.
    let listing = list_archive_with_password(path, Some(password))?;
    if !listing.encrypted {
        return Ok(true);
    }
    // Verification decompresses the first entry (ALZ/EGG in memory,
    // 7Z streamed for CRC): apply the same declared-size caps as
    // extraction so a bomb cannot burn memory/CPU at the prompt.
    let lim = limits();
    if listing.total_size > lim.max_total_bytes
        || listing.entries.iter().any(|e| e.size > lim.max_entry_bytes)
    {
        return Err(Error::Bomb("declared size exceeds limit".into()));
    }
    match listing.format {
        Format::Alz | Format::Egg => {
            let archive = parse_alz_egg(path, listing.format)?;
            match archive.entries.iter().find(|e| e.encryption.is_some()) {
                Some(entry) => archive
                    .extract_with_password(entry, Some(password))
                    .map(|_| true)
                    .map_err(alz_egg_err),
                None => Ok(true),
            }
        }
        Format::Zip => {
            crate::check_zip_duplicates(path)?;
            let file = File::open(path)?;
            let mut zip = zip::ZipArchive::new(file).map_err(|e| Error::Zip(e.to_string()))?;
            for i in 0..zip.len() {
                let mut entry = zip
                    .by_index_decrypt(i, password.as_bytes())
                    .map_err(zip_err)?;
                if entry.encrypted() {
                    let mut buf = [0u8; 1];
                    return match entry.read(&mut buf) {
                        Ok(_) => Ok(true),
                        Err(_) => Err(Error::WrongPassword),
                    };
                }
            }
            Ok(true)
        }
        Format::SevenZ => {
            let mut reader =
                sevenz_rust2::ArchiveReader::open(path, sevenz_rust2::Password::new(password))
                    .map_err(sevenz_err)?;
            // 7Z AES에는 인증 태그가 없어 첫 바이트만으로는 틀린
            // 비밀번호를 알 수 없다. 첫 항목을 끝까지 읽어 항목
            // CRC32와 대조해야 맞는 비밀번호로 본다.
            let mut ok = true;
            let result = reader.for_each_entries(|entry, entry_reader| {
                if entry.has_stream {
                    let mut crc = 0xFFFF_FFFFu32;
                    let mut limited = entry_reader.take(entry.size);
                    let mut buf = [0u8; 8192];
                    loop {
                        match limited.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => {
                                for &b in &buf[..n] {
                                    crc ^= b as u32;
                                    for _ in 0..8 {
                                        crc = if crc & 1 != 0 {
                                            (crc >> 1) ^ 0xEDB8_8320
                                        } else {
                                            crc >> 1
                                        };
                                    }
                                }
                            }
                            Err(_) => {
                                ok = false;
                                break;
                            }
                        }
                    }
                    if ok && entry.has_crc {
                        ok = !crc == entry.crc as u32;
                    }
                    return Ok(false);
                }
                Ok(true)
            });
            match result {
                Ok(()) if ok => Ok(true),
                _ => Err(Error::WrongPassword),
            }
        }
        _ => Ok(true),
    }
}
