//! HKCU 레지스트리 등록/해제 계획 (순수 데이터, 실제 쓰기 없음).
//!
//! 모든 키는 `HKEY_CURRENT_USER\Software\Classes` 아래에만 만든다.
//! 관리자 권한이 필요 없고, 기본 앱 선택(UserChoice)은 건드리지 않는다.
//! 키·값 전체 목록은 크레이트 루트 `REGISTRY_KEYS.md` 참조.

/// HKCU 아래 기준 경로. 실제 적용 시 HKEY_CURRENT_USER 핸들과 결합한다.
pub const CLASSES_ROOT: &str = r"Software\Classes";

/// 압축 파일 ProgID.
pub const PROG_ID: &str = "JangmunZip.Archive";

/// "연결 프로그램" 후보로 등록할 확장자 (점 제외, 소문자).
pub const ARCHIVE_EXTENSIONS: [&str; 12] = [
    "zip", "7z", "rar", "tar", "gz", "tgz", "xz", "bz2", "zst", "iso", "alz", "egg",
];

pub const VERB_COMPRESS: &str = "JangmunZip.Compress";
pub const VERB_OPEN_BACKGROUND: &str = "JangmunZip.Open";
pub const VERB_EXTRACT_SMART: &str = "extract-smart";

pub const LABEL_COMPRESS: &str = "장문집으로 압축하기";
pub const LABEL_EXTRACT_SMART: &str = "알아서 풀기";
pub const LABEL_OPEN: &str = "장문집 열기";
pub const LABEL_ARCHIVE_TYPE: &str = "압축 파일 (장문집)";

/// Windows 설정 > 기본 앱 목록 등록용 Capabilities 키 (HKCU 기준).
pub const CAPABILITIES_KEY: &str = r"Software\JangmunZip\Capabilities";
pub const REGISTERED_APPLICATIONS_KEY: &str = r"Software\RegisteredApplications";
pub const APP_REGISTRY_NAME: &str = "JangmunZip";

/// 레지스트리 연산 1건. `key`는 HKCU 기준 상대 경로다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegOp {
    /// 값 설정. `name: None`이면 (기본값).
    SetValue {
        key: String,
        name: Option<String>,
        value: String,
    },
    /// 키와 하위 키 전체 삭제 (장문집이 만든 키에만 사용).
    DeleteKey { key: String },
    /// 값 1개 삭제 (OpenWithProgids의 우리 항목만).
    DeleteValue { key: String, name: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    /// exe 경로가 비었거나 큰따옴표를 포함하거나 절대 경로가 아님.
    InvalidExePath(String),
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlanError::InvalidExePath(p) => write!(f, "유효하지 않은 exe 경로: {p:?}"),
        }
    }
}

impl std::error::Error for PlanError {}

fn key(suffix: &str) -> String {
    format!(r"{CLASSES_ROOT}\{suffix}")
}

fn set(key: String, name: Option<&str>, value: String) -> RegOp {
    RegOp::SetValue {
        key,
        name: name.map(str::to_string),
        value,
    }
}

/// Windows 절대 경로인지 순수 판정: `C:\...` 또는 UNC `\\서버\공유\...`.
pub fn is_windows_absolute_path(path: &str) -> bool {
    let b = path.as_bytes();
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
    {
        return true;
    }
    path.starts_with(r"\\") && path.len() > 2
}

/// 셸 명령 문자열: `"<exe>" --flag "<placeholder>"`.
/// placeholder는 파일/폴더 `%1`, 폴더 배경 `%V`.
pub fn shell_command(exe_path: &str, flag: &str, placeholder: &str) -> String {
    format!("\"{exe_path}\" {flag} \"{placeholder}\"")
}

fn compress_verb_ops(exe_path: &str, class: &str) -> Vec<RegOp> {
    let verb_key = key(&format!(r"{class}\shell\{VERB_COMPRESS}"));
    vec![
        set(verb_key.clone(), None, LABEL_COMPRESS.to_string()),
        set(verb_key.clone(), Some("Icon"), format!("{exe_path},0")),
        // 다중 선택 시에도 메뉴 표시 보장.
        set(
            verb_key.clone(),
            Some("MultiSelectModel"),
            "Player".to_string(),
        ),
        set(
            format!(r"{verb_key}\command"),
            None,
            shell_command(exe_path, "--compress", "%1"),
        ),
    ]
}

/// 등록 계획 전체. exe 경로는 절대 경로여야 한다(옮겨진 exe 재등록 감지 기준).
pub fn plan_register(exe_path: &str) -> Result<Vec<RegOp>, PlanError> {
    if exe_path.is_empty() || exe_path.contains('"') || !is_windows_absolute_path(exe_path) {
        return Err(PlanError::InvalidExePath(exe_path.to_string()));
    }

    let mut ops = Vec::new();

    // 1) 파일·폴더 우클릭 "장문집으로 압축하기"
    ops.extend(compress_verb_ops(exe_path, "*"));
    ops.extend(compress_verb_ops(exe_path, "Directory"));

    // 2) 폴더 빈 곳 우클릭 "장문집 열기" (배경은 %V가 현재 폴더)
    let bg_key = key(&format!(
        r"Directory\Background\shell\{VERB_OPEN_BACKGROUND}"
    ));
    ops.push(set(bg_key.clone(), None, LABEL_OPEN.to_string()));
    ops.push(set(bg_key.clone(), Some("Icon"), format!("{exe_path},0")));
    ops.push(set(
        format!(r"{bg_key}\command"),
        None,
        shell_command(exe_path, "--open", "%V"),
    ));

    // 3) ProgID 본체 + 아이콘
    let progid_key = key(PROG_ID);
    ops.push(set(
        progid_key.clone(),
        None,
        LABEL_ARCHIVE_TYPE.to_string(),
    ));
    ops.push(set(
        format!(r"{progid_key}\DefaultIcon"),
        None,
        format!("{exe_path},1"),
    ));

    // 4) ProgID verb: 열기(미리보기), 알아서 풀기
    let open_key = format!(r"{progid_key}\shell\open");
    ops.push(set(open_key.clone(), None, LABEL_OPEN.to_string()));
    ops.push(set(
        format!(r"{open_key}\command"),
        None,
        shell_command(exe_path, "--open", "%1"),
    ));

    let extract_key = format!(r"{progid_key}\shell\{VERB_EXTRACT_SMART}");
    ops.push(set(
        extract_key.clone(),
        None,
        LABEL_EXTRACT_SMART.to_string(),
    ));
    ops.push(set(
        extract_key.clone(),
        Some("Icon"),
        format!("{exe_path},0"),
    ));
    ops.push(set(
        format!(r"{extract_key}\command"),
        None,
        shell_command(exe_path, "--smart-extract", "%1"),
    ));

    // 5) 확장자별 OpenWithProgids 후보 등록 (기본 앱 강제 아님)
    for ext in ARCHIVE_EXTENSIONS {
        ops.push(set(
            key(&format!(r".{ext}\OpenWithProgids")),
            Some(PROG_ID),
            String::new(),
        ));
    }

    // 6) Windows 설정 > 기본 앱 목록에 장문집이 뜨도록 Capabilities 등록.
    //    기본 앱 강제 지정(UserChoice)은 Windows 정책상 불가하며,
    //    사용자가 설정에서 확장자별로 직접 고를 수 있게만 한다.
    ops.push(set(
        CAPABILITIES_KEY.to_string(),
        Some("ApplicationName"),
        "장문집".to_string(),
    ));
    ops.push(set(
        CAPABILITIES_KEY.to_string(),
        Some("ApplicationDescription"),
        "광고 없이 가벼운 압축 프로그램".to_string(),
    ));
    ops.push(set(
        CAPABILITIES_KEY.to_string(),
        Some("ApplicationIcon"),
        format!("{exe_path},0"),
    ));
    for ext in ARCHIVE_EXTENSIONS {
        ops.push(set(
            format!(r"{CAPABILITIES_KEY}\FileAssociations"),
            Some(&format!(".{ext}")),
            PROG_ID.to_string(),
        ));
    }
    ops.push(set(
        REGISTERED_APPLICATIONS_KEY.to_string(),
        Some(APP_REGISTRY_NAME),
        CAPABILITIES_KEY.to_string(),
    ));

    // 7) "연결 프로그램" 목록용 Applications 등록 (단일 EXE도 후보로 표시)
    let app_key = key(r"Applications\jangmunzip.exe");
    ops.push(set(
        app_key.clone(),
        Some("FriendlyAppName"),
        "장문집".to_string(),
    ));
    ops.push(set(
        format!(r"{app_key}\shell\open\command"),
        None,
        shell_command(exe_path, "--open", "%1"),
    ));
    for ext in ARCHIVE_EXTENSIONS {
        ops.push(set(
            format!(r"{app_key}\SupportedTypes"),
            Some(&format!(".{ext}")),
            String::new(),
        ));
    }

    Ok(ops)
}

/// 해제 계획. 장문집이 만든 키·값만 지운다.
/// 다른 프로그램 키와 UserChoice는 절대 건드리지 않는다.
pub fn plan_unregister() -> Vec<RegOp> {
    let mut ops = vec![
        RegOp::DeleteKey {
            key: key(&format!(r"*\shell\{VERB_COMPRESS}")),
        },
        RegOp::DeleteKey {
            key: key(&format!(r"Directory\shell\{VERB_COMPRESS}")),
        },
        RegOp::DeleteKey {
            key: key(&format!(
                r"Directory\Background\shell\{VERB_OPEN_BACKGROUND}"
            )),
        },
        RegOp::DeleteKey { key: key(PROG_ID) },
        RegOp::DeleteKey {
            key: r"Software\JangmunZip".to_string(),
        },
        RegOp::DeleteKey {
            key: key(r"Applications\jangmunzip.exe"),
        },
        RegOp::DeleteValue {
            key: REGISTERED_APPLICATIONS_KEY.to_string(),
            name: APP_REGISTRY_NAME.to_string(),
        },
    ];
    for ext in ARCHIVE_EXTENSIONS {
        ops.push(RegOp::DeleteValue {
            key: key(&format!(r".{ext}\OpenWithProgids")),
            name: PROG_ID.to_string(),
        });
    }
    ops
}

/// 등록된 command 값에서 exe 경로 추출: `"<exe>" --compress "%1"` → `<exe>`.
pub fn parse_exe_from_command(command: &str) -> Option<String> {
    let rest = command.trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// 경로 비교용 정규화: 따옴표 제거, `/`→`\`, 대소문자 무시(Windows 경로 규칙).
fn normalize_path(path: &str) -> String {
    path.trim()
        .trim_matches('"')
        .replace('/', "\\")
        .to_lowercase()
}

/// 등록된 exe 경로와 현재 exe 경로가 다르면 재등록 제안이 필요하다.
/// 등록 기록이 없으면(None) 등록 자체가 안 된 상태이므로 true.
pub fn needs_reregister(registered_exe: Option<&str>, current_exe: &str) -> bool {
    match registered_exe {
        None => true,
        Some(reg) => normalize_path(reg) != normalize_path(current_exe),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Program Files\JangmunZip\jangmunzip.exe";

    fn find_set<'a>(ops: &'a [RegOp], key: &str, name: Option<&str>) -> Option<&'a str> {
        ops.iter().find_map(|op| match op {
            RegOp::SetValue {
                key: k,
                name: n,
                value,
            } if k == key && n.as_deref() == name => Some(value.as_str()),
            _ => None,
        })
    }

    #[test]
    fn register_plan_exact_keys_and_values() {
        let ops = plan_register(EXE).unwrap();
        // 압축 verb 4+4, 배경 3, ProgID 2, open 2, extract-smart 3, 확장자 12,
        // Capabilities 3+12, RegisteredApplications 1, Applications 2+12 = 60
        assert_eq!(ops.len(), 60);
        assert!(ops.iter().all(|op| matches!(op, RegOp::SetValue { .. })));

        let file_verb = r"Software\Classes\*\shell\JangmunZip.Compress";
        assert_eq!(find_set(&ops, file_verb, None), Some("장문집으로 압축하기"));
        assert_eq!(
            find_set(&ops, file_verb, Some("Icon")),
            Some(r"C:\Program Files\JangmunZip\jangmunzip.exe,0")
        );
        assert_eq!(
            find_set(&ops, file_verb, Some("MultiSelectModel")),
            Some("Player")
        );
        assert_eq!(
            find_set(&ops, &format!(r"{file_verb}\command"), None),
            Some(r#""C:\Program Files\JangmunZip\jangmunzip.exe" --compress "%1""#)
        );

        let dir_verb = r"Software\Classes\Directory\shell\JangmunZip.Compress";
        assert_eq!(find_set(&ops, dir_verb, None), Some("장문집으로 압축하기"));

        let bg = r"Software\Classes\Directory\Background\shell\JangmunZip.Open";
        assert_eq!(find_set(&ops, bg, None), Some("장문집 열기"));
        assert_eq!(
            find_set(&ops, &format!(r"{bg}\command"), None),
            Some(r#""C:\Program Files\JangmunZip\jangmunzip.exe" --open "%V""#)
        );

        let progid = r"Software\Classes\JangmunZip.Archive";
        assert_eq!(find_set(&ops, progid, None), Some("압축 파일 (장문집)"));
        assert_eq!(
            find_set(&ops, &format!(r"{progid}\DefaultIcon"), None),
            Some(r"C:\Program Files\JangmunZip\jangmunzip.exe,1")
        );
        assert_eq!(
            find_set(&ops, &format!(r"{progid}\shell\open\command"), None),
            Some(r#""C:\Program Files\JangmunZip\jangmunzip.exe" --open "%1""#)
        );

        let extract = format!(r"{progid}\shell\extract-smart");
        assert_eq!(find_set(&ops, &extract, None), Some("알아서 풀기"));
        assert_eq!(
            find_set(&ops, &format!(r"{extract}\command"), None),
            Some(r#""C:\Program Files\JangmunZip\jangmunzip.exe" --smart-extract "%1""#)
        );
    }

    #[test]
    fn register_plan_all_extensions_open_with_progids() {
        let ops = plan_register(EXE).unwrap();
        for ext in ARCHIVE_EXTENSIONS {
            let k = format!(r"Software\Classes\.{ext}\OpenWithProgids");
            assert_eq!(
                find_set(&ops, &k, Some("JangmunZip.Archive")),
                Some(""),
                "확장자 .{ext}"
            );
        }
        assert_eq!(ARCHIVE_EXTENSIONS.len(), 12);
    }

    #[test]
    fn register_plan_default_apps_capabilities() {
        let ops = plan_register(EXE).unwrap();
        assert_eq!(
            find_set(&ops, CAPABILITIES_KEY, Some("ApplicationName")),
            Some("장문집")
        );
        for ext in ARCHIVE_EXTENSIONS {
            assert_eq!(
                find_set(
                    &ops,
                    &format!(r"{CAPABILITIES_KEY}\FileAssociations"),
                    Some(&format!(".{ext}"))
                ),
                Some(PROG_ID),
                "확장자 .{ext}"
            );
            assert_eq!(
                find_set(
                    &ops,
                    r"Software\Classes\Applications\jangmunzip.exe\SupportedTypes",
                    Some(&format!(".{ext}"))
                ),
                Some("")
            );
        }
        assert_eq!(
            find_set(&ops, REGISTERED_APPLICATIONS_KEY, Some(APP_REGISTRY_NAME)),
            Some(CAPABILITIES_KEY)
        );
        assert_eq!(
            find_set(
                &ops,
                r"Software\Classes\Applications\jangmunzip.exe\shell\open\command",
                None
            ),
            Some(r#""C:\Program Files\JangmunZip\jangmunzip.exe" --open "%1""#)
        );
    }

    #[test]
    fn register_plan_never_touches_hklm_or_userchoice() {
        let ops = plan_register(EXE).unwrap();
        for op in &ops {
            if let RegOp::SetValue { key, .. } = op {
                assert!(
                    key.starts_with(r"Software\Classes\")
                        || key.starts_with(r"Software\JangmunZip")
                        || key == r"Software\RegisteredApplications",
                    "{key}"
                );
                assert!(!key.contains("UserChoice"), "{key}");
                assert!(!key.contains("HKEY_LOCAL_MACHINE"), "{key}");
            }
        }
    }

    #[test]
    fn register_plan_rejects_invalid_exe_path() {
        assert!(plan_register("").is_err());
        assert!(plan_register("jangmunzip.exe").is_err());
        assert!(plan_register(r"relative\jangmunzip.exe").is_err());
        assert!(plan_register(r#"C:\bad"quote.exe"#).is_err());
        assert!(plan_register(r"\\server\share\jangmunzip.exe").is_ok());
        assert!(plan_register("D:/Tools/jangmunzip.exe").is_ok());
    }

    #[test]
    fn unregister_plan_only_own_keys() {
        let ops = plan_unregister();
        // DeleteKey 6 + DeleteValue 13 = 19
        assert_eq!(ops.len(), 19);
        let delete_keys: Vec<&str> = ops
            .iter()
            .filter_map(|op| match op {
                RegOp::DeleteKey { key } => Some(key.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            delete_keys,
            vec![
                r"Software\Classes\*\shell\JangmunZip.Compress",
                r"Software\Classes\Directory\shell\JangmunZip.Compress",
                r"Software\Classes\Directory\Background\shell\JangmunZip.Open",
                r"Software\Classes\JangmunZip.Archive",
                r"Software\JangmunZip",
                r"Software\Classes\Applications\jangmunzip.exe",
            ]
        );
        for op in &ops {
            match op {
                RegOp::DeleteValue { key, name } => {
                    assert!(
                        key.ends_with(r"\OpenWithProgids")
                            || key == r"Software\RegisteredApplications",
                        "{key}"
                    );
                    assert!(name == "JangmunZip.Archive" || name == "JangmunZip");
                }
                RegOp::DeleteKey { key } => assert!(!key.contains("UserChoice")),
                RegOp::SetValue { .. } => panic!("해제 계획에 SetValue 금지"),
            }
        }
    }

    #[test]
    fn parse_exe_and_reregister_detection() {
        let cmd = r#""C:\Program Files\JangmunZip\jangmunzip.exe" --compress "%1""#;
        assert_eq!(
            parse_exe_from_command(cmd).as_deref(),
            Some(r"C:\Program Files\JangmunZip\jangmunzip.exe")
        );
        assert_eq!(parse_exe_from_command("no-quotes"), None);

        // 같은 경로(대소문자·슬래시 차이만) → 재등록 불필요
        assert!(!needs_reregister(
            Some(r"c:/program files/jangmunzip/JANGMUNZIP.EXE"),
            EXE
        ));
        // exe를 옮긴 경우 → 재등록 필요
        assert!(needs_reregister(Some(r"D:\Moved\jangmunzip.exe"), EXE));
        // 등록 없음 → 필요
        assert!(needs_reregister(None, EXE));
    }
}
