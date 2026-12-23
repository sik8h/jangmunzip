//! "알아서 풀기" 대상 폴더 결정 규칙 (순수 로직, 파일 시스템 접근 없음).
//!
//! `WINDOWS_SHELL.md` 알아서 풀기 규칙 7항 대응:
//! 1. 해제 전 검사(경로 탈출·심볼릭 링크·압축 폭탄·암호·분할) → [`plan`]의 차단/경고
//! 2. 최상위 항목 판정 → [`Destination`]
//! 3. 이름 충돌 → [`resolve_collision_name`] (폴더), 파일은 [`FileCollisionPolicy::Ask`]
//! 4. 분할 압축 → [`SplitInfo`] 검사
//! 5. 암호 → [`ExtractPlan::needs_password`] (비밀번호 저장 없음)
//! 6. 임시 폴더 후 이동 → [`Strategy`]
//! 7. 완료 후 동작 → `open_folder_after`(기본 false), `delete_source`(항상 false)

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

/// 압축 파일 안 항목 1개 (목록 읽기 단계에서 수집).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryInfo {
    /// 압축 내부 경로 (`/` 또는 `\` 구분).
    pub path: String,
    pub is_dir: bool,
    /// 해제 후 크기(바이트). 폴더는 0.
    pub size: u64,
    pub is_symlink: bool,
}

impl EntryInfo {
    pub fn file(path: &str, size: u64) -> Self {
        EntryInfo {
            path: path.to_string(),
            is_dir: false,
            size,
            is_symlink: false,
        }
    }
    pub fn dir(path: &str) -> Self {
        EntryInfo {
            path: path.to_string(),
            is_dir: true,
            size: 0,
            is_symlink: false,
        }
    }
}

/// 분할 압축 상태 (규칙 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SplitInfo {
    NotSplit,
    Split {
        /// 사용자가 연 파일이 첫 볼륨인지.
        is_first_volume: bool,
        /// 같은 폴더에서 찾지 못한 볼륨 파일 이름들.
        missing_volumes: Vec<String>,
    },
}

/// 목록 읽기 결과 전체.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveInfo {
    /// 압축 파일 이름만 (예: `자료.tar.gz`). 폴더 이름 결정에 쓴다.
    pub archive_file_name: String,
    pub entries: Vec<EntryInfo>,
    /// 압축 파일 자체 크기(바이트). 폭탄 비율 계산용.
    pub compressed_size: u64,
    pub encrypted: bool,
    pub split: SplitInfo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// 해제/압축 비율이 이 값 이상이면 폭탄 경고 (규칙 1).
    pub bomb_ratio_threshold: u64,
    /// 폭탄 경고를 낼 최소 해제 크기. 작은 텍스트 파일 오탐 방지.
    pub bomb_min_uncompressed: u64,
    /// 이 크기 이하면 임시 폴더에 풀고 성공 시 이동 (규칙 6).
    pub temp_extract_max_bytes: u64,
    /// 완료 후 결과 폴더를 탐색기로 열지 (규칙 7, 기본 열지 않음).
    pub open_folder_after: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            bomb_ratio_threshold: 100,
            bomb_min_uncompressed: 100 * 1024 * 1024,
            temp_extract_max_bytes: 1024 * 1024 * 1024,
            open_folder_after: false,
        }
    }
}

/// 해제를 시작하면 안 되는 이유 (규칙 1·4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockReason {
    EmptyArchive,
    /// `..`, 절대 경로, 드라이브 문자, UNC 등 경로 탈출 항목.
    UnsafePath(String),
    SymlinkEntry(String),
    /// 분할 압축인데 첫 볼륨이 아님.
    NotFirstVolume,
    /// 누락 볼륨이 있어 시작 전 오류 표시 대상.
    MissingVolumes(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    /// 압축 폭탄 의심 비율 (사용자 확인 후 진행).
    BombRatio { ratio: u64 },
}

/// 풀 위치 (규칙 2·3). 기준은 압축 파일이 있는 폴더.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    /// 현재 폴더에 바로 푼다 (최상위 폴더 1개 또는 파일 1개).
    CurrentFolder,
    /// 이 이름의 새 폴더를 만들어 그 안에 푼다 (충돌 회피 적용 완료).
    NewFolder(String),
}

/// 해제 방식 (규칙 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    /// 임시 폴더에 풀고 성공 시 이동 (실패 시 부분 결과물 없음).
    TempThenMove,
    /// 대용량이라 디스크 2배 사용을 피하려고 바로 해제.
    Direct,
}

/// 파일 이름 충돌 처리 (규칙 3): 덮어쓰지 않고 사용자에게 묻는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileCollisionPolicy {
    Ask,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractPlan {
    pub destination: Destination,
    /// 최상위 폴더 이름이 기존 항목과 충돌하면 바꿀 이름 (규칙 3).
    pub top_folder_rename: Option<(String, String)>,
    pub warnings: Vec<Warning>,
    /// 암호 파일이면 비밀번호 입력창 1회 (규칙 5, 저장 없음).
    pub needs_password: bool,
    pub strategy: Strategy,
    pub file_collision: FileCollisionPolicy,
    pub open_folder_after: bool,
    /// 원본 압축 파일 삭제 여부. 규칙 7에 따라 항상 false.
    pub delete_source: bool,
    pub total_uncompressed: u64,
}

/// NTFS-style case fold for collision comparison: Unicode uppercase
/// plus the pairs NTFS folds that lowercase keeps apart.
fn fold_key(name: &str) -> String {
    name.chars()
        .flat_map(|c| c.to_uppercase())
        .map(|c| match c {
            '\u{017F}' => 'S',
            '\u{03C2}' => '\u{03A3}',
            '\u{00B5}' => '\u{039C}',
            '\u{212A}' => 'K',
            other => other,
        })
        .collect()
}

fn is_reserved_stem(component: &str) -> bool {
    let stem = component.split('.').next().unwrap_or(component);
    matches!(
        stem.trim_end_matches([' ', '.'])
            .chars()
            .map(|c| match c {
                '¹' => '1',
                '²' => '2',
                '³' => '3',
                other => other,
            })
            .collect::<String>()
            .to_uppercase()
            .as_str(),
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
    )
}

fn is_83_alias(component: &str) -> bool {
    let stem = component.split('.').next().unwrap_or(component);
    match stem.rsplit_once('~') {
        Some((head, tail)) => {
            !head.is_empty()
                && head.chars().count() <= 6
                && !tail.is_empty()
                && tail.chars().all(|c| c.is_ascii_digit())
        }
        None => false,
    }
}

/// 경로 탈출 검사 (규칙 1).
pub fn is_unsafe_path(path: &str) -> bool {
    if path.starts_with('/') || path.starts_with('\\') {
        return true; // 절대 경로·UNC
    }
    let b = path.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return true; // 드라이브 문자 (C:\, C:상대 모두)
    }
    // "."은 현재 폴더를 가리킬 뿐이라 건너뛴다. `tar -C 폴더 -cf x.tar .`로
    // 만든 압축은 모든 항목이 `./`로 시작한다 (core enclosed_path와 동일).
    path.split(['/', '\\']).filter(|c| *c != ".").any(|c| {
        is_83_alias(c)
            || c.chars().any(|ch| {
                matches!(ch, '\u{200B}'..='\u{200D}' | '\u{2060}'..='\u{2065}'
                    | '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{180B}'..='\u{180D}'
                    | '\u{FE00}'..='\u{FE0F}' | '\u{E0100}'..='\u{E01EF}'
                    | '\u{034F}' | '\u{17B4}' | '\u{17B5}' | '\u{FFFC}'
                    | '\u{2800}' | '\u{3164}' | '\u{115F}' | '\u{1160}' | '\u{FFA0}')
            })
            || c == ".."
            || c.ends_with('.')
            || c.ends_with(' ')
            || c.chars().any(|ch| {
                matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*')
                    || (ch as u32) < 0x20
                    || ch == '\u{7F}'
                    || matches!(ch, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}'
                        | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
            })
            || matches!(
                c.split('.')
                    .next()
                    .unwrap_or(c)
                    .trim_end_matches([' ', '.'])
                    .chars()
                    .map(|ch| match ch {
                        '¹' => '1',
                        '²' => '2',
                        '³' => '3',
                        other => other,
                    })
                    .collect::<String>()
                    .to_uppercase()
                    .as_str(),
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
            )
    })
}

/// 항목 경로 정규화: 구분자 `/` 통일, `.`과 빈 조각(`//`, 끝 `/`) 제거.
/// 압축 루트 자체(`./`)는 빈 문자열이 된다.
fn normalize_entry_path(path: &str) -> String {
    path.split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect::<Vec<_>>()
        .join("/")
}

/// 압축 파일 이름에서 폴더 이름 후보 추출.
/// `자료.tar.gz`→`자료`, `백업.part01.rar`→`백업`, `사진.zip`→`사진`.
pub fn archive_stem(file_name: &str) -> String {
    // ASCII만 소문자로 바꾼다. 전체 소문자화는 'İ', 'K' 같은 문자의
    // 바이트 길이를 바꿔 아래 위치 계산이 원본 문자열과 어긋난다.
    let lower = file_name.to_ascii_lowercase();
    let mut stem = file_name.to_string();
    for compound in [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst", ".tar.lz4"] {
        if lower.ends_with(compound) {
            stem.truncate(file_name.len() - compound.len());
            return sanitize_folder_name(&stem);
        }
    }
    if let Some(dot) = stem.rfind('.') {
        if dot > 0 {
            stem.truncate(dot);
        }
    }
    // 분할 표기 .part<숫자> 제거
    let lower_stem = stem.to_ascii_lowercase();
    if let Some(idx) = lower_stem.rfind(".part") {
        let tail = &lower_stem[idx + 5..];
        if !tail.is_empty() && tail.bytes().all(|c| c.is_ascii_digit()) {
            stem.truncate(idx);
        }
    }
    sanitize_folder_name(&stem)
}

/// Windows 폴더 이름으로 쓸 수 없는 문자·예약어 정리.
pub fn sanitize_folder_name(name: &str) -> String {
    let mut cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
                || (c as u32) < 0x20
                || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{2069}' | '\u{FEFF}' | '\u{00AD}' | '\u{061C}'
                    | '\u{180E}' | '\u{2800}' | '\u{3164}' | '\u{115F}' | '\u{1160}'
                    | '\u{FFA0}')
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    while cleaned.ends_with(|c: char| c == '.' || c.is_whitespace()) {
        cleaned.pop();
    }
    // Keep room for a collision suffix within the 255-char limit.
    while cleaned.chars().count() > 240 {
        cleaned.pop();
    }
    while cleaned.ends_with(|c: char| c == '.' || c.is_whitespace()) {
        cleaned.pop();
    }
    if cleaned.is_empty() {
        return "압축 풀기".to_string();
    }
    let reserved = is_reserved_stem(&cleaned)
        || is_83_alias(&cleaned)
        || matches!(
            cleaned.to_uppercase().as_str(),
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
        cleaned.push('_');
    }
    cleaned
}

/// 이름 충돌 회피 (규칙 3): `이름` → `이름 (2)` → `이름 (3)` …
/// 비교는 대소문자 무시(Windows 파일 시스템 규칙).
pub fn resolve_collision_name(desired: &str, existing_names: &[String]) -> String {
    let existing: HashSet<String> = existing_names.iter().map(|e| fold_key(e)).collect();
    let taken = |candidate: &str| existing.contains(&fold_key(candidate));
    if !taken(desired) {
        return desired.to_string();
    }
    let mut n = 2u64;
    loop {
        let candidate = format!("{desired} ({n})");
        if !taken(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// 알아서 풀기 계획 수립. 차단 사유가 있으면 전부 모아 `Err`로 반환한다.
/// `existing_names`는 압축 파일이 있는 폴더의 현재 항목 이름들.
pub fn plan(
    info: &ArchiveInfo,
    existing_names: &[String],
    options: &Options,
) -> Result<ExtractPlan, Vec<BlockReason>> {
    let mut blocks: Vec<BlockReason> = Vec::new();

    // 규칙 4: 분할 검사 (시작 전 오류)
    if let SplitInfo::Split {
        is_first_volume,
        missing_volumes,
    } = &info.split
    {
        if !is_first_volume {
            blocks.push(BlockReason::NotFirstVolume);
        }
        if !missing_volumes.is_empty() {
            blocks.push(BlockReason::MissingVolumes(missing_volumes.clone()));
        }
    }

    // 규칙 1: 경로 탈출·심볼릭 링크 검사
    let mut normalized: Vec<(String, &EntryInfo)> = Vec::new();
    for entry in &info.entries {
        if is_unsafe_path(&entry.path) {
            blocks.push(BlockReason::UnsafePath(entry.path.clone()));
            continue;
        }
        if entry.is_symlink {
            blocks.push(BlockReason::SymlinkEntry(entry.path.clone()));
            continue;
        }
        let p = normalize_entry_path(&entry.path);
        if !p.is_empty() {
            normalized.push((p, entry));
        }
    }
    if normalized.is_empty() && blocks.is_empty() {
        blocks.push(BlockReason::EmptyArchive);
    }
    if !blocks.is_empty() {
        return Err(blocks);
    }

    let total_uncompressed: u64 = info
        .entries
        .iter()
        .map(|e| e.size)
        .fold(0u64, u64::saturating_add);

    // 규칙 1: 압축 폭탄 비율 경고
    let mut warnings = Vec::new();
    if info.compressed_size > 0 && total_uncompressed >= options.bomb_min_uncompressed {
        let ratio = total_uncompressed / info.compressed_size;
        if ratio >= options.bomb_ratio_threshold {
            warnings.push(Warning::BombRatio { ratio });
        }
    }

    // 규칙 2: 최상위 항목 판정
    let mut top_names: Vec<String> = Vec::new();
    let mut top_is_dir: Vec<bool> = Vec::new();
    // 이름 키 → top_names 위치. 최상위 항목이 수만 개여도 선형으로 끝난다.
    let mut top_index: HashMap<String, usize> = HashMap::new();
    for (path, entry) in &normalized {
        let mut parts = path.split('/');
        let top = parts.next().unwrap_or_default().to_string();
        let has_child = parts.next().is_some();
        match top_index.entry(fold_key(&top)) {
            Entry::Occupied(slot) => {
                let i = *slot.get();
                if has_child || entry.is_dir {
                    top_is_dir[i] = true;
                }
            }
            Entry::Vacant(slot) => {
                slot.insert(top_names.len());
                top_names.push(top);
                top_is_dir.push(has_child || entry.is_dir);
            }
        }
    }

    let (destination, top_folder_rename) = if top_names.len() == 1 && top_is_dir[0] {
        // 최상위 폴더 1개 → 그대로 현재 위치 (이중 폴더 방지)
        let top = top_names[0].clone();
        let resolved = resolve_collision_name(&top, existing_names);
        let rename = if resolved != top {
            Some((top, resolved))
        } else {
            None
        };
        (Destination::CurrentFolder, rename)
    } else if normalized.len() == 1 && !normalized[0].1.is_dir {
        // 파일 1개 → 현재 위치에 바로
        (Destination::CurrentFolder, None)
    } else {
        // 파일 여러 개 또는 혼합 → 압축 파일 이름 폴더 생성
        let stem = archive_stem(&info.archive_file_name);
        (
            Destination::NewFolder(resolve_collision_name(&stem, existing_names)),
            None,
        )
    };

    Ok(ExtractPlan {
        destination,
        top_folder_rename,
        warnings,
        needs_password: info.encrypted,
        strategy: if total_uncompressed <= options.temp_extract_max_bytes {
            Strategy::TempThenMove
        } else {
            Strategy::Direct
        },
        file_collision: FileCollisionPolicy::Ask,
        open_folder_after: options.open_folder_after,
        delete_source: false,
        total_uncompressed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(name: &str, entries: Vec<EntryInfo>) -> ArchiveInfo {
        ArchiveInfo {
            archive_file_name: name.to_string(),
            entries,
            compressed_size: 1_000_000,
            encrypted: false,
            split: SplitInfo::NotSplit,
        }
    }

    fn plan_default(info: &ArchiveInfo) -> Result<ExtractPlan, Vec<BlockReason>> {
        plan(info, &[], &Options::default())
    }

    #[test]
    fn rule2_single_top_folder_extracts_here() {
        let a = info(
            "프로젝트.zip",
            vec![
                EntryInfo::dir("프로젝트/"),
                EntryInfo::file("프로젝트/main.rs", 100),
                EntryInfo::file("프로젝트/docs/설명.txt", 50),
            ],
        );
        let p = plan_default(&a).unwrap();
        assert_eq!(p.destination, Destination::CurrentFolder);
        assert_eq!(p.top_folder_rename, None);
    }

    #[test]
    fn rule2_single_file_extracts_here() {
        let a = info("문서.zip", vec![EntryInfo::file("문서.pdf", 100)]);
        assert_eq!(
            plan_default(&a).unwrap().destination,
            Destination::CurrentFolder
        );
    }

    #[test]
    fn rule2_multiple_files_make_named_folder() {
        let a = info(
            "사진모음.zip",
            vec![EntryInfo::file("a.jpg", 1), EntryInfo::file("b.jpg", 1)],
        );
        assert_eq!(
            plan_default(&a).unwrap().destination,
            Destination::NewFolder("사진모음".to_string())
        );
    }

    #[test]
    fn rule2_mixed_files_and_folder_make_named_folder() {
        let a = info(
            "자료.7z",
            vec![
                EntryInfo::file("읽어보기.txt", 1),
                EntryInfo::file("폴더/파일.txt", 1),
            ],
        );
        assert_eq!(
            plan_default(&a).unwrap().destination,
            Destination::NewFolder("자료".to_string())
        );
    }

    #[test]
    fn rule2_compound_extension_stem() {
        assert_eq!(archive_stem("백업.tar.gz"), "백업");
        assert_eq!(archive_stem("백업.TAR.XZ"), "백업");
        assert_eq!(archive_stem("백업.part01.rar"), "백업");
        assert_eq!(archive_stem("백업.001"), "백업");
        assert_eq!(archive_stem("내 자료.zip"), "내 자료");
    }

    #[test]
    fn rule1_unsafe_paths_blocked() {
        for bad in [
            "../evil.txt",
            "폴더/../../evil.txt",
            "/etc/passwd",
            r"C:\Windows\evil.dll",
            r"\\server\share\evil.txt",
            "C:evil.txt",
        ] {
            let a = info("x.zip", vec![EntryInfo::file(bad, 1)]);
            let err = plan_default(&a).unwrap_err();
            assert!(
                err.contains(&BlockReason::UnsafePath(bad.to_string())),
                "{bad}"
            );
        }
    }

    #[test]
    fn rule1_symlink_blocked_and_empty_blocked() {
        let mut link = EntryInfo::file("링크", 0);
        link.is_symlink = true;
        let a = info("x.zip", vec![link, EntryInfo::file("정상.txt", 1)]);
        assert_eq!(
            plan_default(&a).unwrap_err(),
            vec![BlockReason::SymlinkEntry("링크".to_string())]
        );

        let empty = info("x.zip", vec![]);
        assert_eq!(
            plan_default(&empty).unwrap_err(),
            vec![BlockReason::EmptyArchive]
        );
    }

    #[test]
    fn rule1_bomb_ratio_warning() {
        // zeros.egg 실증 사례: 338B → 197,540,460B
        let mut a = info("zeros.egg", vec![EntryInfo::file("zeros.bin", 197_540_460)]);
        a.compressed_size = 338;
        let p = plan_default(&a).unwrap();
        assert_eq!(p.warnings.len(), 1);
        match p.warnings[0] {
            Warning::BombRatio { ratio } => assert!(ratio > 500_000),
        }

        // 작은 파일은 비율이 높아도 경고 없음
        let mut small = info("메모.zip", vec![EntryInfo::file("메모.txt", 200_000)]);
        small.compressed_size = 1_000;
        assert!(plan_default(&small).unwrap().warnings.is_empty());
    }

    #[test]
    fn rule3_collision_numbering_case_insensitive() {
        let existing = vec!["자료".to_string(), "자료 (2)".to_string()];
        assert_eq!(resolve_collision_name("자료", &existing), "자료 (3)");
        assert_eq!(
            resolve_collision_name("자료", &["DATA".to_string()]),
            "자료"
        );
        assert_eq!(
            resolve_collision_name("Data", &["data".to_string()]),
            "Data (2)"
        );

        // 새 폴더 이름에도 적용
        let a = info(
            "자료.zip",
            vec![EntryInfo::file("a.txt", 1), EntryInfo::file("b.txt", 1)],
        );
        let p = plan(&a, &existing, &Options::default()).unwrap();
        assert_eq!(
            p.destination,
            Destination::NewFolder("자료 (3)".to_string())
        );

        // 최상위 폴더 충돌 시 이름 변경 계획
        let b = info("x.zip", vec![EntryInfo::file("자료/파일.txt", 1)]);
        let p = plan(&b, &existing, &Options::default()).unwrap();
        assert_eq!(p.destination, Destination::CurrentFolder);
        assert_eq!(
            p.top_folder_rename,
            Some(("자료".to_string(), "자료 (3)".to_string()))
        );
    }

    #[test]
    fn rule3_reserved_and_invalid_folder_names() {
        assert_eq!(sanitize_folder_name("CON"), "CON_");
        assert_eq!(sanitize_folder_name("a:b*c?"), "a_b_c_");
        assert_eq!(sanitize_folder_name("이름..."), "이름");
        assert_eq!(sanitize_folder_name(""), "압축 풀기");
    }

    #[test]
    fn rule4_split_checks() {
        let mut a = info("백업.part1.rar", vec![EntryInfo::file("파일.txt", 1)]);
        a.split = SplitInfo::Split {
            is_first_volume: false,
            missing_volumes: vec![],
        };
        assert_eq!(
            plan_default(&a).unwrap_err(),
            vec![BlockReason::NotFirstVolume]
        );

        a.split = SplitInfo::Split {
            is_first_volume: true,
            missing_volumes: vec!["백업.part3.rar".to_string()],
        };
        assert_eq!(
            plan_default(&a).unwrap_err(),
            vec![BlockReason::MissingVolumes(vec![
                "백업.part3.rar".to_string()
            ])]
        );

        a.split = SplitInfo::Split {
            is_first_volume: true,
            missing_volumes: vec![],
        };
        assert!(plan_default(&a).is_ok());
    }

    #[test]
    fn rule5_encrypted_needs_password() {
        let mut a = info("비밀.zip", vec![EntryInfo::file("비밀.txt", 1)]);
        a.encrypted = true;
        assert!(plan_default(&a).unwrap().needs_password);
    }

    #[test]
    fn rule6_temp_strategy_threshold() {
        let small = info("작은.zip", vec![EntryInfo::file("a.bin", 1_000_000)]);
        assert_eq!(
            plan_default(&small).unwrap().strategy,
            Strategy::TempThenMove
        );
        let big = info(
            "큰.zip",
            vec![EntryInfo::file("a.bin", 2 * 1024 * 1024 * 1024)],
        );
        assert_eq!(plan_default(&big).unwrap().strategy, Strategy::Direct);
    }

    #[test]
    fn rule7_defaults_no_open_no_delete() {
        let a = info("x.zip", vec![EntryInfo::file("a.txt", 1)]);
        let p = plan_default(&a).unwrap();
        assert!(!p.open_folder_after);
        assert!(!p.delete_source);
        assert_eq!(p.file_collision, FileCollisionPolicy::Ask);
    }

    #[test]
    fn dot_slash_entries_are_planned() {
        // `tar -C 폴더 -czf x.tar.gz .` 모양: 루트 `./` + `./` 접두사.
        let a = info(
            "묶음.tar.gz",
            vec![
                EntryInfo::dir("./"),
                EntryInfo::file("./a.txt", 1),
                EntryInfo::file("./b.txt", 1),
            ],
        );
        assert_eq!(
            plan_default(&a).unwrap().destination,
            Destination::NewFolder("묶음".to_string())
        );

        // 최상위 폴더 하나면 이중 폴더를 만들지 않고 충돌도 감지한다.
        let b = info(
            "x.tar",
            vec![
                EntryInfo::dir("./"),
                EntryInfo::file("./자료/./파일.txt", 1),
            ],
        );
        let p = plan(&b, &["자료".to_string()], &Options::default()).unwrap();
        assert_eq!(p.destination, Destination::CurrentFolder);
        assert_eq!(
            p.top_folder_rename,
            Some(("자료".to_string(), "자료 (2)".to_string()))
        );

        // 루트 항목뿐이면 빈 압축, `..`과 끝점은 여전히 차단.
        assert_eq!(
            plan_default(&info("x.tar", vec![EntryInfo::dir("./")])).unwrap_err(),
            vec![BlockReason::EmptyArchive]
        );
        for bad in ["./../evil.txt", "./a./b.txt", "...", ".\\..\\evil.txt"] {
            assert!(is_unsafe_path(bad), "{bad}");
        }
    }

    #[test]
    fn archive_stem_survives_length_changing_lowercase() {
        // 'İ'(2바이트)는 소문자가 3바이트, 'K'(켈빈, 3바이트)는 1바이트다.
        assert_eq!(archive_stem("İİİİ.part1.rar"), "İİİİ");
        assert_eq!(
            archive_stem("\u{212A}\u{212A}한글.PART01.rar"),
            "\u{212A}\u{212A}한글"
        );
        assert_eq!(archive_stem("İİİİ.TAR.GZ"), "İİİİ");
    }

    #[test]
    fn many_top_level_files_plan_quickly() {
        // 최상위 파일 2만 개에서 1분 넘게 걸리던 제곱 비교 회귀 방지.
        let entries = (0..20_000)
            .map(|i| EntryInfo::file(&format!("사진 {i:05}.jpg"), 1))
            .collect();
        let started = std::time::Instant::now();
        let p = plan_default(&info("사진.zip", entries)).unwrap();
        assert_eq!(p.destination, Destination::NewFolder("사진".to_string()));
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn review20261220_reserved_and_bidi_unsafe() {
        for name in ["COM0.txt", "LPT0", "CONIN$", "file\u{202E}exe.txt"] {
            assert!(is_unsafe_path(name), "{name:?}");
        }
        assert_eq!(sanitize_folder_name("COM0"), "COM0_");
        assert_eq!(sanitize_folder_name("CONIN$"), "CONIN$_");
    }

    #[test]
    fn audit20261221_sanitize_reserved_stem_and_83() {
        assert_eq!(sanitize_folder_name("CON.txt"), "CON.txt_");
        assert_eq!(sanitize_folder_name("PROGRA~1"), "PROGRA~1_");
        assert!(is_unsafe_path("PROGRA~1/evil.exe"));
        assert!(is_unsafe_path("file\u{200B}.txt"));
        assert_eq!(
            resolve_collision_name("änderung", &["Änderung".to_string()]),
            "änderung (2)"
        );
        assert_eq!(
            resolve_collision_name("k", &["\u{212A}".to_string()]),
            "k (2)"
        );
    }
}
