#![cfg_attr(windows, windows_subsystem = "windows")]

//! 장문집 앱: UI A안 + core 연결.
//! 파일 열기→목록, 알아서 풀기, 선택 풀기, 폴더 압축(ZIP/7Z),
//! 진행률(스레드+취소), 오류 표시. 파일 대화상자는 dialog 모듈(무의존).

mod dialog;

slint::include_modules!();

use jangmunzip_core::archive_ops::{
    collect_inputs, create_archive, create_archive_overwriting, create_archive_with_options,
    detect_format, extract_archive_with_policy, find_conflicts_with_password, is_archive,
    list_archive, list_archive_with_password, smart_extract, smart_extract_with_password,
    test_archive, verify_password, ArchiveListing, CreateFormat, CreateOptions, OverwritePolicy,
    Progress,
};
use jangmunzip_core::ArchiveInput;
use slint::{Color, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const SCREEN_EMPTY: i32 = 0;
pub const SCREEN_LIST: i32 = 1;
pub const SCREEN_COMPRESS: i32 = 2;
pub const SCREEN_PROGRESS: i32 = 3;
pub const SCREEN_ABOUT: i32 = 4;
pub const SCREEN_PASSWORD: i32 = 5;
pub const SCREEN_CONFLICT: i32 = 6;
pub const SCREEN_LOADING: i32 = 7;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PendingExtract {
    All,
    Selected,
    Test,
    /// Header-encrypted archive: list it once the password verifies.
    Open,
}

/// Work waiting on the overwrite dialog (screen 6).
enum PendingConflict {
    ExtractSelected { dest: PathBuf },
    Compress,
}

/// A listing finished on a worker thread, waiting for the UI thread.
struct Loaded {
    seq: u64,
    path: PathBuf,
    password: Option<String>,
    result: Result<ArchiveListing, jangmunzip_core::Error>,
}

/// Where workers leave finished listings.
type LoadedSlot = Arc<Mutex<Vec<Loaded>>>;

#[derive(Default)]
struct State {
    archive_path: Option<PathBuf>,
    listing: Option<ArchiveListing>,
    selected: HashSet<String>,
    search: String,
    compress_sources: Vec<PathBuf>,
    pending_conflict: Option<PendingConflict>,
    conflict_return_screen: i32,
    prev_screen: i32,
    /// Session-only password for the currently open archive.
    /// Never persisted; cleared when another archive opens.
    password: Option<String>,
    pending_extract: Option<PendingExtract>,
    /// Number of the listing the user is waiting for. Opening another
    /// archive or cancelling moves it on, so older results are dropped.
    load_seq: u64,
    /// Status line to show once that listing arrives.
    load_note: Option<&'static str>,
    loaded: LoadedSlot,
}

type SharedState = Rc<RefCell<State>>;

fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

fn kind_icon(name: &str, is_dir: bool) -> (&'static str, (u8, u8, u8)) {
    if is_dir {
        return ("▸", (0xd9, 0xa4, 0x41));
    }
    let lower = name.to_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    match ext {
        "hwp" | "hwpx" => ("한", (0x2f, 0x6f, 0xb2)),
        "ppt" | "pptx" => ("P", (0xd2, 0x69, 0x1e)),
        "xls" | "xlsx" | "csv" => ("X", (0x2e, 0x7d, 0x4f)),
        "doc" | "docx" | "pdf" => ("W", (0x2b, 0x57, 0x9e)),
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" => ("▦", (0x7c, 0x5c, 0xbf)),
        "zip" | "7z" | "alz" | "egg" | "rar" | "tar" | "gz" | "iso" => ("▣", (0xb3, 0x38, 0x2c)),
        "mp3" | "wav" | "flac" => ("♪", (0xc2, 0x18, 0x5b)),
        "mp4" | "mkv" | "avi" | "mov" => ("▶", (0x5e, 0x35, 0xb1)),
        "exe" | "dll" | "msi" => ("⚙", (0x45, 0x5a, 0x64)),
        _ => ("≡", (0x8a, 0x8f, 0x98)),
    }
}

fn refresh_entries(ui: &MainWindow, state: &SharedState) {
    let st = state.borrow();
    let Some(listing) = &st.listing else { return };
    let needle = st.search.to_lowercase();
    let rows: Vec<Entry> = listing
        .entries
        .iter()
        .filter(|e| needle.is_empty() || e.name.to_lowercase().contains(&needle))
        .map(|e| {
            let (kind, rgb) = kind_icon(&e.name, e.is_dir);
            Entry {
                name: e.name.clone().into(),
                size: if e.is_dir {
                    "-".into()
                } else {
                    human_size(e.size).into()
                },
                packed: e
                    .packed_size
                    .map(|p| human_size(p).into())
                    .unwrap_or_else(|| "-".into()),
                modified: e.modified.clone().into(),
                kind: kind.into(),
                kind_color: Color::from_rgb_u8(rgb.0, rgb.1, rgb.2),
                selected: st.selected.contains(&e.name),
                is_dir: e.is_dir,
            }
        })
        .collect();
    let total = listing.entries.len();
    let shown = rows.len();
    // 키보드 커서를 표시 범위 안으로 유지 (검색·토글 후에도)
    let cursor = ui.get_cursor_index();
    ui.set_cursor_index(if shown == 0 {
        -1
    } else if cursor < 0 {
        0
    } else {
        cursor.min(shown as i32 - 1)
    });
    ui.set_entries(ModelRc::from(Rc::new(VecModel::from(rows))));
    ui.set_status_left(
        format!(
            "선택 {}개 · 전체 {total}개{}",
            st.selected.len(),
            if shown != total {
                format!(" · 표시 {shown}개")
            } else {
                String::new()
            }
        )
        .into(),
    );
}

/// 우클릭 메뉴 등록 상태 문구와 버튼 활성화를 정보 화면에 반영한다.
fn refresh_shell_status(ui: &MainWindow) {
    #[cfg(windows)]
    {
        use jangmunzip_core::shell::registry_win::registered_exe_path;
        match registered_exe_path() {
            Ok(Some(path)) => {
                let current = std::env::current_exe()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if jangmunzip_core::shell::registry_plan::needs_reregister(Some(&path), &current) {
                    ui.set_shell_registered(false);
                    ui.set_shell_status(
                        format!(
                            "우클릭 메뉴가 다른 위치({path})로 등록돼 있습니다. 다시 등록해 주세요"
                        )
                        .into(),
                    );
                } else {
                    ui.set_shell_registered(true);
                    ui.set_shell_status("탐색기 우클릭 메뉴가 등록돼 있습니다".into());
                }
            }
            Ok(None) => {
                ui.set_shell_registered(false);
                ui.set_shell_status(
                    "탐색기 우클릭 메뉴가 등록돼 있지 않습니다 (관리자 권한 없이 현재 사용자 계정에 등록)"
                        .into(),
                );
            }
            Err(e) => {
                ui.set_shell_registered(false);
                ui.set_shell_status(format!("등록 상태를 확인할 수 없습니다: {e}").into());
            }
        }
    }
    #[cfg(not(windows))]
    {
        ui.set_shell_supported(false);
        ui.set_shell_registered(false);
        ui.set_shell_status("우클릭 메뉴 등록은 Windows에서만 쓸 수 있습니다".into());
    }
}

fn shell_register(ui: &MainWindow) {
    #[cfg(windows)]
    {
        match std::env::current_exe() {
            Ok(exe) => {
                let path = exe.to_string_lossy().into_owned();
                match jangmunzip_core::shell::registry_win::register(&path) {
                    Ok(()) => ui.set_status_right("우클릭 메뉴를 등록했습니다".into()),
                    Err(e) => show_error(ui, &format!("우클릭 메뉴 등록 실패: {e}")),
                }
            }
            Err(e) => show_error(ui, &format!("실행 파일 경로를 확인할 수 없습니다: {e}")),
        }
    }
    #[cfg(not(windows))]
    show_error(ui, "우클릭 메뉴 등록은 Windows에서만 쓸 수 있습니다");
    refresh_shell_status(ui);
}

fn shell_unregister(ui: &MainWindow) {
    #[cfg(windows)]
    {
        match jangmunzip_core::shell::registry_win::unregister() {
            Ok(()) => ui.set_status_right("우클릭 메뉴 등록을 해제했습니다".into()),
            Err(e) => show_error(ui, &format!("우클릭 메뉴 등록 해제 실패: {e}")),
        }
    }
    #[cfg(not(windows))]
    show_error(ui, "우클릭 메뉴 등록은 Windows에서만 쓸 수 있습니다");
    refresh_shell_status(ui);
}

fn show_error(ui: &MainWindow, msg: &str) {
    ui.set_status_right(format!("오류: {msg}").into());
    eprintln!("jangmunzip: {msg}");
}

fn open_archive(ui: &MainWindow, state: &SharedState, path: PathBuf) {
    open_archive_with_password(ui, state, path, None);
}

/// Read the list on a worker thread so the window keeps responding.
/// A large TAR.GZ or split archive can take many seconds. The result
/// comes back through the `list-loaded` callback ([`finish_load`]).
fn open_archive_with_password(
    ui: &MainWindow,
    state: &SharedState,
    path: PathBuf,
    password: Option<String>,
) {
    let (seq, slot) = {
        let mut st = state.borrow_mut();
        st.load_seq += 1;
        st.load_note = None;
        (st.load_seq, Arc::clone(&st.loaded))
    };
    ui.set_loading_name(
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
            .into(),
    );
    ui.set_screen(SCREEN_LOADING);
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let result = read_list(&path, password.as_deref());
        slot.lock().unwrap_or_else(|e| e.into_inner()).push(Loaded {
            seq,
            path,
            password,
            result,
        });
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ui.invoke_list_loaded();
            }
        });
    });
}

/// The worker's job. A typed password is verified first: listing alone
/// does not prove it for every format.
fn read_list(
    path: &Path,
    password: Option<&str>,
) -> Result<ArchiveListing, jangmunzip_core::Error> {
    if let Some(pw) = password {
        verify_password(path, pw)?;
    }
    list_archive_with_password(path, password)
}

/// Stop waiting for the listing in flight, if any. The worker cannot be
/// interrupted; its result is ignored when it arrives.
fn abandon_load(state: &SharedState) {
    let mut st = state.borrow_mut();
    st.load_seq += 1;
    st.load_note = None;
}

/// The finished listing numbered `seq`, if it has arrived. Every other
/// finished listing is stale and is thrown away.
fn take_current(slot: &LoadedSlot, seq: u64) -> Option<Loaded> {
    slot.lock()
        .unwrap_or_else(|e| e.into_inner())
        .drain(..)
        .find(|l| l.seq == seq)
}

/// Leave the loading screen. If the user opened the about dialog while
/// waiting, keep it open and go to `screen` when it closes.
fn show_after_load(ui: &MainWindow, state: &SharedState, screen: i32) {
    if ui.get_screen() == SCREEN_ABOUT {
        state.borrow_mut().prev_screen = screen;
    } else {
        ui.set_screen(screen);
    }
}

/// UI-thread half of [`open_archive_with_password`].
fn finish_load(ui: &MainWindow, state: &SharedState) {
    let (slot, seq) = {
        let st = state.borrow();
        (Arc::clone(&st.loaded), st.load_seq)
    };
    let Some(Loaded {
        path,
        password,
        result,
        ..
    }) = take_current(&slot, seq)
    else {
        return;
    };
    let note = state.borrow_mut().load_note.take();
    match result {
        Ok(listing) => {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            ui.set_archive_name(name.into());
            ui.set_archive_summary(
                format!(
                    "· {} · {}개 항목 · {}",
                    listing.format.label(),
                    listing.entries.len(),
                    human_size(listing.total_size)
                )
                .into(),
            );
            ui.set_archive_badge(if !listing.warnings.is_empty() {
                "경고".into()
            } else if listing.encrypted {
                "암호 걸림".into()
            } else if listing.split {
                "분할 압축".into()
            } else {
                "".into()
            });
            if listing.warnings.is_empty() {
                ui.set_status_right(note.unwrap_or("목록 읽기 완료").into());
            } else {
                // H1: 폭탄 경고를 화면에 표시한다.
                ui.set_status_right(format!("경고: {}", listing.warnings.join(" / ")).into());
            }
            {
                let mut st = state.borrow_mut();
                st.archive_path = Some(path);
                st.listing = Some(listing);
                st.selected.clear();
                st.search.clear();
                st.password = password;
                st.pending_extract = None;
            }
            ui.set_password_text("".into());
            ui.set_search_text("".into());
            refresh_entries(ui, state);
            show_after_load(ui, state, SCREEN_LIST);
        }
        // A typed password did not work: stay on the password dialog.
        Err(e) if password.is_some() => {
            ui.set_password_error(e.to_string().into());
            show_after_load(ui, state, SCREEN_PASSWORD);
        }
        // Header-encrypted 7Z: names cannot be listed yet. Keep the
        // path, prompt, and list after the password verifies.
        Err(jangmunzip_core::Error::PasswordRequired) => {
            {
                let mut st = state.borrow_mut();
                st.archive_path = Some(path);
                st.listing = None;
                st.selected.clear();
                st.search.clear();
                st.password = None;
                st.pending_extract = Some(PendingExtract::Open);
            }
            ui.set_password_text("".into());
            ui.set_password_error("".into());
            show_after_load(ui, state, SCREEN_PASSWORD);
        }
        Err(e) => {
            // 열기 실패 시 이전 목록·비밀번호가 남아 오인하지 않게 비운다.
            {
                let mut st = state.borrow_mut();
                st.archive_path = None;
                st.listing = None;
                st.selected.clear();
                st.search.clear();
                st.password = None;
                st.pending_extract = None;
            }
            ui.set_archive_name("".into());
            ui.set_archive_summary("".into());
            ui.set_archive_badge("".into());
            ui.set_search_text("".into());
            refresh_entries(ui, state);
            show_after_load(ui, state, SCREEN_EMPTY);
            show_error(ui, &e.to_string());
        }
    }
}

fn setup_compress(ui: &MainWindow, state: &SharedState, source: PathBuf) {
    setup_compress_multi(ui, state, vec![source]);
}

fn setup_compress_multi(ui: &MainWindow, state: &SharedState, sources: Vec<PathBuf>) {
    let first_name = sources
        .first()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "archive".into());
    let total: u64 = sources
        .iter()
        .filter_map(|src| collect_inputs(src).ok())
        .flatten()
        .map(|i| std::fs::metadata(&i.source).map(|m| m.len()).unwrap_or(0))
        .sum();
    let label = if sources.len() > 1 {
        format!(
            "{first_name} 외 {}개 · {}",
            sources.len() - 1,
            human_size(total)
        )
    } else {
        format!("{first_name} · {}", human_size(total))
    };
    ui.set_opt_source(label.into());
    ui.set_opt_name(format!("{first_name}.zip").into());
    ui.set_opt_password(false);
    ui.set_opt_password_text("".into());
    ui.set_opt_password_confirm("".into());
    abandon_load(state);
    state.borrow_mut().compress_sources = sources;
    ui.set_screen(SCREEN_COMPRESS);
}

/// Inputs for one or more dropped/picked sources. A single source
/// keeps collect_inputs naming; multiple sources are stored under
/// each source's own name (files) or folder name (folders, already
/// prefixed by collect_inputs).
fn collect_multi(sources: &[PathBuf]) -> Result<Vec<ArchiveInput>, String> {
    let mut inputs = Vec::new();
    for src in sources {
        let mut part = collect_inputs(src).map_err(|e| e.to_string())?;
        if sources.len() > 1 && src.is_file() {
            // collect_inputs stores a lone file under its file name;
            // that is already the right archive name.
        }
        inputs.append(&mut part);
    }
    // Duplicate archive names from different folders: keep first,
    // rename later ones with a numeric suffix instead of failing.
    let mut seen: HashSet<String> = HashSet::new();
    for input in &mut inputs {
        if !seen.insert(input.name.clone()) {
            let (stem, ext) = match input.name.rfind('.') {
                Some(i) if i > 0 => (input.name[..i].to_string(), input.name[i..].to_string()),
                _ => (input.name.clone(), String::new()),
            };
            let mut n = 2;
            loop {
                let candidate = format!("{stem} ({n}){ext}");
                if seen.insert(candidate.clone()) {
                    input.name = candidate;
                    break;
                }
                n += 1;
            }
        }
    }
    Ok(inputs)
}

/// Dropped paths: one archive opens, anything else goes to compress.
fn open_dropped(ui: &MainWindow, state: &SharedState, paths: Vec<PathBuf>) {
    let existing: Vec<PathBuf> = paths.into_iter().filter(|p| p.exists()).collect();
    match existing.len() {
        0 => show_error(ui, "놓은 파일을 찾을 수 없습니다"),
        1 => open_path(ui, state, existing.into_iter().next().unwrap()),
        _ => {
            if existing.iter().all(|p| p.is_file() && is_archive(p)) {
                open_archive(ui, state, existing.into_iter().next().unwrap());
                state.borrow_mut().load_note = Some("압축 파일은 한 번에 하나씩 엽니다");
            } else {
                setup_compress_multi(ui, state, existing);
            }
        }
    }
}

fn open_path(ui: &MainWindow, state: &SharedState, path: PathBuf) {
    if path.is_dir() {
        setup_compress(ui, state, path);
    } else if is_archive(&path) {
        open_archive(ui, state, path);
    } else if path.is_file() {
        setup_compress(ui, state, path);
    } else {
        show_error(ui, "파일을 찾을 수 없습니다");
    }
}

/// Run a job on a worker thread with progress + cancel wired to the UI.
/// `job` receives a progress callback (false = cancelled) and returns a
/// completion message. `done_screen` is shown on success/failure unless
/// the user already navigated away (background mode).
fn run_job<F>(
    ui: &MainWindow,
    busy: &Arc<AtomicBool>,
    cancel: &Arc<AtomicBool>,
    title: &str,
    done_screen: i32,
    job: F,
) where
    F: FnOnce(&mut dyn FnMut(&Progress) -> bool) -> Result<String, String> + Send + 'static,
{
    if busy.swap(true, Ordering::SeqCst) {
        show_error(ui, "이미 작업 중입니다");
        return;
    }
    cancel.store(false, Ordering::SeqCst);
    ui.set_progress_title(title.into());
    ui.set_progress_fraction(0.0);
    ui.set_progress_file("".into());
    ui.set_progress_meta_left("".into());
    ui.set_progress_meta_right("".into());
    ui.set_screen(SCREEN_PROGRESS);

    let weak = ui.as_weak();
    let cancel_flag = Arc::clone(cancel);
    let busy_flag = Arc::clone(busy);
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let mut last = std::time::Instant::now() - std::time::Duration::from_millis(200);
        let mut cb = |prog: &Progress| -> bool {
            if cancel_flag.load(Ordering::SeqCst) {
                return false;
            }
            if last.elapsed() < std::time::Duration::from_millis(80) && prog.fraction() < 1.0 {
                return true;
            }
            last = std::time::Instant::now();
            let weak = weak.clone();
            let (frac, file, done, total, entries_done, entries_total) = (
                prog.fraction(),
                prog.current_file.clone(),
                prog.done_bytes,
                prog.total_bytes,
                prog.done_entries,
                prog.total_entries,
            );
            let elapsed = started.elapsed().as_secs_f64();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    if ui.get_screen() == SCREEN_PROGRESS {
                        ui.set_progress_fraction(frac);
                        ui.set_progress_file(file.into());
                        ui.set_progress_meta_left(
                            format!("{} / {}", human_size(done), human_size(total)).into(),
                        );
                        let speed = if elapsed > 0.1 {
                            format!("{}/s · ", human_size((done as f64 / elapsed) as u64))
                        } else {
                            String::new()
                        };
                        ui.set_progress_meta_right(
                            format!("{speed}{entries_done}/{entries_total}개").into(),
                        );
                    }
                }
            });
            true
        };
        let result = job(&mut cb);
        busy_flag.store(false, Ordering::SeqCst);
        let weak2 = weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak2.upgrade() {
                match &result {
                    Ok(msg) => ui.set_status_right(msg.clone().into()),
                    Err(msg) => show_error(&ui, msg),
                }
                if ui.get_screen() == SCREEN_PROGRESS {
                    ui.set_screen(done_screen);
                }
            }
        });
    });
}

/// If the open archive is encrypted and no password is stored yet,
/// show the password screen and remember what to run after submit.
fn password_gate(ui: &MainWindow, state: &SharedState, pending: PendingExtract) -> bool {
    let needs = {
        let st = state.borrow();
        st.listing.as_ref().map(|l| l.encrypted).unwrap_or(false) && st.password.is_none()
    };
    if needs {
        state.borrow_mut().pending_extract = Some(pending);
        ui.set_password_text("".into());
        ui.set_password_error("".into());
        ui.set_screen(SCREEN_PASSWORD);
        true
    } else {
        false
    }
}

fn start_test(
    ui: &MainWindow,
    state: &SharedState,
    busy: &Arc<AtomicBool>,
    cancel: &Arc<AtomicBool>,
) {
    let Some(path) = state.borrow().archive_path.clone() else {
        show_error(ui, "먼저 압축 파일을 여세요");
        return;
    };
    if password_gate(ui, state, PendingExtract::Test) {
        return;
    }
    let password = state.borrow().password.clone();
    run_job(
        ui,
        busy,
        cancel,
        "무결성 검사 중",
        SCREEN_LIST,
        move |cb| {
            test_archive(&path, password.as_deref(), cb)
                .map(|r| {
                    let mut msg = format!(
                        "무결성 검사 통과 · {} {}개 · {}",
                        r.format.label(),
                        r.entries,
                        human_size(r.total_size)
                    );
                    if let Some(w) = &r.cleanup_warning {
                        msg.push_str(&format!(" · 경고: {w}"));
                    }
                    msg
                })
                .map_err(|e| format!("무결성 검사 실패: {e}"))
        },
    );
}

fn start_extract_all(
    ui: &MainWindow,
    state: &SharedState,
    busy: &Arc<AtomicBool>,
    cancel: &Arc<AtomicBool>,
) {
    let Some(path) = state.borrow().archive_path.clone() else {
        show_error(ui, "먼저 압축 파일을 여세요");
        return;
    };
    if password_gate(ui, state, PendingExtract::All) {
        return;
    }
    let password = state.borrow().password.clone();
    run_job(
        ui,
        busy,
        cancel,
        "알아서 푸는 중",
        SCREEN_LIST,
        move |cb| {
            smart_extract_with_password(&path, password.as_deref(), cb)
                .map(|(dest, files, warnings)| {
                    let warn = if warnings.is_empty() {
                        String::new()
                    } else {
                        format!(" (경고: {})", warnings.join(" / "))
                    };
                    format!(
                        "{}개 파일을 {}에 풀었습니다{warn}",
                        files.len(),
                        dest.display()
                    )
                })
                .map_err(|e| e.to_string())
        },
    );
}

fn start_extract_selected(
    ui: &MainWindow,
    state: &SharedState,
    busy: &Arc<AtomicBool>,
    cancel: &Arc<AtomicBool>,
) {
    let (path, selected) = {
        let st = state.borrow();
        (
            st.archive_path.clone(),
            st.selected.iter().cloned().collect::<Vec<_>>(),
        )
    };
    let Some(path) = path else {
        show_error(ui, "먼저 압축 파일을 여세요");
        return;
    };
    if selected.is_empty() {
        show_error(ui, "풀 항목을 먼저 선택하세요");
        return;
    }
    if password_gate(ui, state, PendingExtract::Selected) {
        return;
    }
    let parent = path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    let stem = jangmunzip_core::shell::extract_smart::archive_stem(
        &path.file_name().unwrap_or_default().to_string_lossy(),
    );
    let dest = parent.join(&stem);
    // Overwrite dialog: pre-scan conflicts before writing anything.
    let stored_password = state.borrow().password.clone();
    match find_conflicts_with_password(&path, &dest, Some(&selected), stored_password.as_deref()) {
        Ok(conflicts) if !conflicts.is_empty() => {
            let shown: Vec<&str> = conflicts.iter().take(5).map(|c| c.as_str()).collect();
            ui.set_conflict_title(format!("이미 있는 파일 {}개", conflicts.len()).into());
            ui.set_conflict_detail(
                format!(
                    "{} 폴더에 같은 이름이 있습니다:\n{}{}\n\n덮어쓰면 기존 파일이 교체됩니다. 기본값은 취소입니다.",
                    dest.display(),
                    shown.join("\n"),
                    if conflicts.len() > 5 {
                        format!("\n외 {}개", conflicts.len() - 5)
                    } else {
                        String::new()
                    }
                )
                .into(),
            );
            {
                let mut st = state.borrow_mut();
                st.pending_conflict = Some(PendingConflict::ExtractSelected { dest });
                st.conflict_return_screen = SCREEN_LIST;
            }
            ui.set_screen(SCREEN_CONFLICT);
        }
        Ok(_) => run_extract_selected(ui, state, busy, cancel, dest, OverwritePolicy::Refuse),
        Err(e) => show_error(ui, &e.to_string()),
    }
}

fn run_extract_selected(
    ui: &MainWindow,
    state: &SharedState,
    busy: &Arc<AtomicBool>,
    cancel: &Arc<AtomicBool>,
    dest: PathBuf,
    policy: OverwritePolicy,
) {
    let (path, selected) = {
        let st = state.borrow();
        (
            st.archive_path.clone(),
            st.selected.iter().cloned().collect::<Vec<_>>(),
        )
    };
    let Some(path) = path else { return };
    let password = state.borrow().password.clone();
    run_job(
        ui,
        busy,
        cancel,
        "선택한 항목 푸는 중",
        SCREEN_LIST,
        move |cb| {
            extract_archive_with_policy(
                &path,
                &dest,
                Some(&selected),
                password.as_deref(),
                policy,
                cb,
            )
            .map(|files| format!("{}개 파일을 {}에 풀었습니다", files.len(), dest.display()))
            .map_err(|e| e.to_string())
        },
    );
}

/// Compress start, reading options from the UI properties.
/// `force_overwrite` is set after the user picks 덮어쓰기 in the
/// conflict dialog. The old archive is replaced only after the new one
/// is complete, so a failed or cancelled compression keeps it.
fn start_compress(
    ui: &MainWindow,
    state: &SharedState,
    busy: &Arc<AtomicBool>,
    cancel: &Arc<AtomicBool>,
    force_overwrite: bool,
) {
    let name = ui.get_opt_name();
    let format = ui.get_opt_format();
    let level = ui.get_opt_level();
    let split = ui.get_opt_split();
    let password_on = ui.get_opt_password();
    let pw_text = ui.get_opt_password_text();
    let pw_confirm = ui.get_opt_password_confirm();
    // 분할 크기 단계: 0=안 함, 1=100MB, 2=1GB (MiB 기준).
    let split_size = match split {
        1 => Some(100 * 1024 * 1024),
        2 => Some(1024 * 1024 * 1024),
        _ => None,
    };
    let password = if password_on {
        if format != 1 {
            show_error(
                ui,
                "암호 압축은 7Z AES-256만 지원합니다. 형식을 7Z로 바꿔 주세요",
            );
            return;
        }
        if pw_text.is_empty() {
            show_error(ui, "비밀번호를 입력해 주세요");
            return;
        }
        if pw_text != pw_confirm {
            show_error(ui, "비밀번호 확인이 일치하지 않습니다");
            return;
        }
        Some(pw_text.to_string())
    } else {
        None
    };
    let sources = state.borrow().compress_sources.clone();
    let Some(first_source) = sources.first().cloned() else {
        show_error(ui, "압축할 대상이 없습니다");
        return;
    };
    let fmt = if format == 1 {
        CreateFormat::SevenZ
    } else {
        CreateFormat::Zip
    };
    let ext = if format == 1 { "7z" } else { "zip" };
    let mut out_name = name.to_string();
    if !out_name.to_lowercase().ends_with(&format!(".{ext}")) {
        out_name = format!("{out_name}.{ext}");
    }
    // M7: 출력 이름 정제 (경로 탈출·ADS·예약어 차단).
    if let Err(e) = jangmunzip_core::validate_output_name(&out_name) {
        show_error(ui, &format!("출력 이름을 쓸 수 없습니다: {e}"));
        return;
    }
    let parent = first_source
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    let output = parent.join(&out_name);
    let first_output = if split_size.is_some() {
        let mut os = output.as_os_str().to_owned();
        os.push(".001");
        PathBuf::from(os)
    } else {
        output.clone()
    };
    if !force_overwrite && first_output.symlink_metadata().is_ok() {
        ui.set_conflict_title("같은 이름의 파일이 이미 있습니다".into());
        ui.set_conflict_detail(
            format!(
                "{}\n\n덮어쓰면 기존 파일이 교체됩니다. 건너뛰면 압축하지 않습니다. 기본값은 취소입니다.",
                first_output.display()
            )
            .into(),
        );
        {
            let mut st = state.borrow_mut();
            st.pending_conflict = Some(PendingConflict::Compress);
            st.conflict_return_screen = SCREEN_COMPRESS;
        }
        ui.set_screen(SCREEN_CONFLICT);
        return;
    }
    // 덮어쓰기 확인 뒤 다시 들어올 때 읽어야 하므로 실제 시작 직전에 비운다.
    ui.set_opt_password_text("".into());
    ui.set_opt_password_confirm("".into());
    run_job(
        ui,
        busy,
        cancel,
        "압축하는 중",
        SCREEN_LIST,
        move |cb| {
            let inputs = collect_multi(&sources)?;
            if inputs.is_empty() {
                return Err("압축할 파일이 없습니다".into());
            }
            let options = CreateOptions {
                split_size,
                password,
            };
            let create = if force_overwrite {
                create_archive_overwriting
            } else {
                create_archive_with_options
            };
            create(&inputs, &output, fmt, level, &options, cb)
                .map(|files| {
                    if files.len() > 1 {
                        format!(
                            "{} 외 {}개 볼륨으로 만들었습니다",
                            files[0].display(),
                            files.len() - 1
                        )
                    } else {
                        format!("{} 만들었습니다", output.display())
                    }
                })
                .map_err(|e| e.to_string())
        },
    );
}

/// Command-line contract. The Explorer verbs and the Win11 menu call
/// `--smart-extract <archive>`, `--open <path>` and
/// `--compress <file...>`; everything after `--compress` is a path
/// (multi-select passes several). `--extract-smart` is accepted as an
/// alias of `--smart-extract` so registrations written by older
/// versions keep working.
#[derive(Debug, PartialEq, Eq)]
enum CliAction {
    Selftest,
    List {
        path: PathBuf,
        password: Option<String>,
        password_stdin: bool,
    },
    SmartExtract {
        path: PathBuf,
        password: Option<String>,
        password_stdin: bool,
    },
    Test {
        path: PathBuf,
        password: Option<String>,
        password_stdin: bool,
    },
    Compress(Vec<PathBuf>),
    Gui(Option<PathBuf>),
}

fn parse_cli(args: &[String]) -> Result<CliAction, String> {
    if args.iter().any(|a| a == "--selftest") {
        return Ok(CliAction::Selftest);
    }
    if let Some(pos) = args.iter().position(|a| a == "--list") {
        let path = args.get(pos + 1).ok_or("--list <archive>")?;
        let password = args
            .iter()
            .position(|a| a == "--password")
            .and_then(|i| args.get(i + 1))
            .cloned();
        return Ok(CliAction::List {
            path: PathBuf::from(path),
            password,
            password_stdin: args.iter().any(|a| a == "--password-stdin"),
        });
    }
    if let Some(pos) = args.iter().position(|a| a == "--test") {
        let path = args.get(pos + 1).ok_or("--test <archive>")?;
        let password = args
            .iter()
            .position(|a| a == "--password")
            .and_then(|i| args.get(i + 1))
            .cloned();
        return Ok(CliAction::Test {
            path: PathBuf::from(path),
            password,
            password_stdin: args.iter().any(|a| a == "--password-stdin"),
        });
    }
    if let Some(pos) = args
        .iter()
        .position(|a| a == "--smart-extract" || a == "--extract-smart")
    {
        let path = args.get(pos + 1).ok_or("--smart-extract <archive>")?;
        let password = args
            .iter()
            .position(|a| a == "--password")
            .and_then(|i| args.get(i + 1))
            .cloned();
        return Ok(CliAction::SmartExtract {
            path: PathBuf::from(path),
            password,
            password_stdin: args.iter().any(|a| a == "--password-stdin"),
        });
    }
    if let Some(pos) = args.iter().position(|a| a == "--open") {
        let path = args.get(pos + 1).ok_or("--open <path>")?;
        return Ok(CliAction::Gui(Some(PathBuf::from(path))));
    }
    if let Some(pos) = args.iter().position(|a| a == "--compress") {
        let paths: Vec<PathBuf> = args[pos + 1..].iter().map(PathBuf::from).collect();
        if paths.is_empty() {
            return Err("--compress <file...>".into());
        }
        return Ok(CliAction::Compress(paths));
    }
    Ok(CliAction::Gui(
        args.iter()
            .find(|a| !a.starts_with("--"))
            .map(PathBuf::from),
    ))
}

/// The binary uses the Windows GUI subsystem so launching the app (or
/// the Explorer verbs) never flashes a terminal window. Headless CLI
/// modes still need output: attach to the parent process console when
/// there is one (terminal launch) and point only missing standard
/// handles at it. Inherited pipe/file redirection (for example
/// `--password-stdin` or `--list > file`) must be preserved. From
/// Explorer there is no parent console, AttachConsole fails, and the
/// command runs silently as before.
#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *mut std::ffi::c_void,
            disposition: u32,
            flags: u32,
            template: *mut std::ffi::c_void,
        ) -> *mut std::ffi::c_void;
        fn SetStdHandle(which: u32, handle: *mut std::ffi::c_void) -> i32;
        fn GetStdHandle(which: u32) -> *mut std::ffi::c_void;
    }
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ_WRITE: u32 = 0x3;
    const OPEN_EXISTING: u32 = 3;
    const STD_INPUT_HANDLE: u32 = 0xFFFF_FFF6; // -10
    const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5; // -11
    const STD_ERROR_HANDLE: u32 = 0xFFFF_FFF4; // -12
    unsafe {
        // A valid inherited handle may be a pipe or redirected file;
        // replacing it with the console would break that redirection.
        let missing = |which: u32| {
            let handle = GetStdHandle(which);
            handle.is_null() || handle as isize == -1
        };
        let need_input = missing(STD_INPUT_HANDLE);
        let need_output = missing(STD_OUTPUT_HANDLE);
        let need_error = missing(STD_ERROR_HANDLE);
        if !need_input && !need_output && !need_error {
            return;
        }
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }
        if need_output || need_error {
            let conout: Vec<u16> = "CONOUT$\0".encode_utf16().collect();
            let out = CreateFileW(
                conout.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ_WRITE,
                std::ptr::null_mut(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if !out.is_null() && out as isize != -1 {
                if need_output {
                    SetStdHandle(STD_OUTPUT_HANDLE, out);
                }
                if need_error {
                    SetStdHandle(STD_ERROR_HANDLE, out);
                }
            }
        }
        if need_input {
            let conin: Vec<u16> = "CONIN$\0".encode_utf16().collect();
            let input = CreateFileW(
                conin.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ_WRITE,
                std::ptr::null_mut(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if !input.is_null() && input as isize != -1 {
                SetStdHandle(STD_INPUT_HANDLE, input);
            }
        }
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}

/// CLI 비밀번호: --password-stdin 우선, --password는 노출 경고.
fn cli_password(password: &Option<String>, password_stdin: bool) -> Option<String> {
    if password.is_some() {
        eprintln!(
            "경고: --password 값은 프로세스 목록과 셸 기록에 남습니다. --password-stdin 사용을 권장합니다."
        );
    }
    if password_stdin {
        use std::io::BufRead;
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line).ok();
        return Some(line.trim_end_matches(['\r', '\n']).to_string());
    }
    password.clone()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let action = match parse_cli(&args) {
        Ok(action) => action,
        Err(e) => {
            attach_parent_console();
            return Err(e.into());
        }
    };
    if matches!(
        action,
        CliAction::Selftest
            | CliAction::List { .. }
            | CliAction::SmartExtract { .. }
            | CliAction::Test { .. }
    ) {
        attach_parent_console();
    }
    // Headless helpers (also what the Explorer menu invokes).
    match &action {
        CliAction::Selftest => return selftest(),
        CliAction::List {
            path,
            password,
            password_stdin,
        } => {
            let effective = cli_password(password, *password_stdin);
            let listing = list_archive_with_password(path, effective.as_deref())
                .map_err(|e| e.to_string())?;
            println!(
                "format={} entries={}",
                listing.format.label(),
                listing.entries.len()
            );
            for e in &listing.entries {
                println!("{}\t{}\t{}", e.size, e.packed_size.unwrap_or(0), e.name);
            }
            return Ok(());
        }
        CliAction::SmartExtract {
            path,
            password,
            password_stdin,
        } => {
            let effective = cli_password(password, *password_stdin);
            let (dest, files, warnings) =
                smart_extract_with_password(path, effective.as_deref(), &mut |_| true)
                    .map_err(|e| e.to_string())?;
            for w in &warnings {
                println!("warning: {w}");
            }
            println!("extracted {} files to {}", files.len(), dest.display());
            return Ok(());
        }
        CliAction::Test {
            path,
            password,
            password_stdin,
        } => {
            let effective = cli_password(password, *password_stdin);
            let report = test_archive(path, effective.as_deref(), &mut |_| true)
                .map_err(|e| e.to_string())?;
            println!(
                "test ok format={} entries={} total_size={}",
                report.format.label(),
                report.entries,
                report.total_size
            );
            if let Some(w) = &report.cleanup_warning {
                eprintln!("warning: {w}");
            }
            return Ok(());
        }
        CliAction::Compress(_) | CliAction::Gui(_) => {}
    }

    let ui = MainWindow::new()?;
    ui.set_version(env!("CARGO_PKG_VERSION").into());
    ui.set_screen(SCREEN_EMPTY);
    let state: SharedState = Rc::new(RefCell::new(State::default()));
    let cancel = Arc::new(AtomicBool::new(false));

    let busy = Arc::new(AtomicBool::new(false));

    macro_rules! handler {
        ($on:ident, $body:expr) => {{
            let weak = ui.as_weak();
            let state = Rc::clone(&state);
            let cancel = Arc::clone(&cancel);
            ui.$on(move |arg| {
                let _ = &cancel;
                if let Some(ui) = weak.upgrade() {
                    let f: &dyn Fn(&MainWindow, &SharedState, &Arc<AtomicBool>, _) = &$body;
                    f(&ui, &state, &cancel, arg);
                }
            });
        }};
    }

    // No-arg callbacks need separate wiring (macro above is for 1-arg).
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        ui.on_open_file_clicked(move || {
            if let Some(ui) = weak.upgrade() {
                match dialog::pick_file() {
                    Some(path) => open_path(&ui, &state, path),
                    None => show_error(
                        &ui,
                        "파일 선택 창을 열 수 없습니다. 파일을 끌어다 놓거나 인자로 넘겨 주세요",
                    ),
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        ui.on_compress_folder_clicked(move || {
            if let Some(ui) = weak.upgrade() {
                match dialog::pick_folder() {
                    Some(path) => setup_compress(&ui, &state, path),
                    None => show_error(
                        &ui,
                        "폴더 선택 창을 열 수 없습니다. 폴더를 끌어다 놓아 주세요",
                    ),
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        ui.on_compress_clicked(move || {
            if let Some(ui) = weak.upgrade() {
                if let Some(path) = state.borrow().archive_path.clone() {
                    // Re-compress the archive's folder contents is not
                    // meaningful; compress selected entries' archive file
                    // itself is also odd. Ask for a folder instead.
                    let _ = path;
                }
                match dialog::pick_folder() {
                    Some(path) => setup_compress(&ui, &state, path),
                    None => show_error(&ui, "압축할 폴더를 선택해 주세요"),
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        let cancel = Arc::clone(&cancel);
        let busy = Arc::clone(&busy);
        ui.on_extract_all_clicked(move || {
            if let Some(ui) = weak.upgrade() {
                start_extract_all(&ui, &state, &busy, &cancel);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        let cancel = Arc::clone(&cancel);
        let busy = Arc::clone(&busy);
        ui.on_extract_selected_clicked(move || {
            if let Some(ui) = weak.upgrade() {
                start_extract_selected(&ui, &state, &busy, &cancel);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        let cancel = Arc::clone(&cancel);
        let busy = Arc::clone(&busy);
        ui.on_test_clicked(move || {
            if let Some(ui) = weak.upgrade() {
                start_test(&ui, &state, &busy, &cancel);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        let cancel = Arc::clone(&cancel);
        let busy = Arc::clone(&busy);
        ui.on_password_submit(move |pw| {
            if let Some(ui) = weak.upgrade() {
                let pw = pw.to_string();
                let Some(path) = state.borrow().archive_path.clone() else {
                    ui.set_screen(SCREEN_LIST);
                    return;
                };
                // Header-encrypted archive: verifying and listing can be
                // slow, so both run on the worker.
                if state.borrow().pending_extract == Some(PendingExtract::Open) {
                    ui.set_password_error("".into());
                    open_archive_with_password(&ui, &state, path, Some(pw));
                    return;
                }
                match verify_password(&path, &pw) {
                    Ok(_) => {
                        let pending = {
                            let mut st = state.borrow_mut();
                            st.password = Some(pw);
                            st.pending_extract.take()
                        };
                        ui.set_password_text("".into());
                        ui.set_password_error("".into());
                        ui.set_screen(SCREEN_LIST);
                        match pending {
                            Some(PendingExtract::All) => {
                                start_extract_all(&ui, &state, &busy, &cancel)
                            }
                            Some(PendingExtract::Selected) => {
                                start_extract_selected(&ui, &state, &busy, &cancel)
                            }
                            Some(PendingExtract::Test) => start_test(&ui, &state, &busy, &cancel),
                            // Open returned above.
                            Some(PendingExtract::Open) | None => {}
                        }
                    }
                    Err(e) => {
                        ui.set_password_error(e.to_string().into());
                    }
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        ui.on_password_cancel(move || {
            if let Some(ui) = weak.upgrade() {
                let has_listing = {
                    let mut st = state.borrow_mut();
                    st.pending_extract = None;
                    st.listing.is_some()
                };
                ui.set_password_text("".into());
                ui.set_password_error("".into());
                ui.set_screen(if has_listing {
                    SCREEN_LIST
                } else {
                    SCREEN_EMPTY
                });
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        ui.on_list_loaded(move || {
            if let Some(ui) = weak.upgrade() {
                finish_load(&ui, &state);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        ui.on_load_cancel(move || {
            if let Some(ui) = weak.upgrade() {
                abandon_load(&state);
                let has_listing = {
                    let mut st = state.borrow_mut();
                    st.pending_extract = None;
                    st.listing.is_some()
                };
                ui.set_password_text("".into());
                ui.set_password_error("".into());
                ui.set_screen(if has_listing {
                    SCREEN_LIST
                } else {
                    SCREEN_EMPTY
                });
            }
        });
    }
    handler!(
        on_entry_toggled,
        |ui: &MainWindow, state: &SharedState, _c: &Arc<AtomicBool>, index: i32| {
            let entries = ui.get_entries();
            if let Some(row) = entries.row_data(index as usize) {
                let name = row.name.to_string();
                let mut st = state.borrow_mut();
                if !st.selected.remove(&name) {
                    st.selected.insert(name);
                }
                drop(st);
                refresh_entries(ui, state);
            }
        }
    );
    handler!(
        on_entry_activated,
        |ui: &MainWindow, state: &SharedState, _c: &Arc<AtomicBool>, index: i32| {
            let entries = ui.get_entries();
            if let Some(row) = entries.row_data(index as usize) {
                if row.is_dir {
                    let prefix = row.name.to_string();
                    state.borrow_mut().search = prefix.clone();
                    ui.set_search_text(prefix.into());
                    refresh_entries(ui, state);
                } else {
                    ui.set_status_right(format!("{} · {}", row.name, row.size).into());
                }
            }
        }
    );
    handler!(
        on_search_changed,
        |ui: &MainWindow, state: &SharedState, _c: &Arc<AtomicBool>, text: SharedString| {
            state.borrow_mut().search = text.to_string();
            refresh_entries(ui, state);
        }
    );
    // OS file drop: backend dispatches cumulative path lists (one
    // winit event per file, no end marker), so debounce 200ms and
    // process the final batch once.
    ui.on_can_drop_files(|data| data.has_file_paths());
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        let pending: Rc<RefCell<Vec<PathBuf>>> = Rc::new(RefCell::new(Vec::new()));
        let timer = Rc::new(slint::Timer::default());
        ui.on_dropped_files_data(move |data| {
            let paths: Vec<PathBuf> = data
                .file_paths()
                .map(|it| it.map(|p| p.to_path_buf()).collect())
                .unwrap_or_default();
            if paths.is_empty() {
                return;
            }
            *pending.borrow_mut() = paths;
            let weak = weak.clone();
            let state = Rc::clone(&state);
            let pending = Rc::clone(&pending);
            timer.start(
                slint::TimerMode::SingleShot,
                std::time::Duration::from_millis(200),
                move || {
                    let batch = std::mem::take(&mut *pending.borrow_mut());
                    if let Some(ui) = weak.upgrade() {
                        if !batch.is_empty() {
                            open_dropped(&ui, &state, batch);
                        }
                    }
                },
            );
        });
    }
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        let cancel = Arc::clone(&cancel);
        let busy = Arc::clone(&busy);
        ui.on_conflict_choice(move |choice| {
            if let Some(ui) = weak.upgrade() {
                let (pending, return_screen) = {
                    let mut st = state.borrow_mut();
                    (st.pending_conflict.take(), st.conflict_return_screen)
                };
                // Default (0 = 취소) and any unknown value: do nothing.
                match (pending, choice) {
                    (Some(PendingConflict::ExtractSelected { dest }), 1) => {
                        ui.set_screen(SCREEN_LIST);
                        run_extract_selected(
                            &ui,
                            &state,
                            &busy,
                            &cancel,
                            dest,
                            OverwritePolicy::Overwrite,
                        );
                    }
                    (Some(PendingConflict::ExtractSelected { dest }), 2) => {
                        ui.set_screen(SCREEN_LIST);
                        run_extract_selected(
                            &ui,
                            &state,
                            &busy,
                            &cancel,
                            dest,
                            OverwritePolicy::Skip,
                        );
                    }
                    (Some(PendingConflict::Compress), 1) => {
                        ui.set_screen(SCREEN_COMPRESS);
                        start_compress(&ui, &state, &busy, &cancel, true);
                    }
                    (Some(PendingConflict::Compress), 2) => {
                        ui.set_screen(SCREEN_COMPRESS);
                        ui.set_status_right("기존 파일이 있어 압축을 건너뛰었습니다".into());
                    }
                    _ => {
                        ui.set_screen(return_screen);
                        ui.set_status_right("취소했습니다".into());
                    }
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        let cancel = Arc::clone(&cancel);
        let busy = Arc::clone(&busy);
        ui.on_compress_start(
            move |_name, _format, _level, _split, _pw, _pw_text, _pw_confirm| {
                if let Some(ui) = weak.upgrade() {
                    start_compress(&ui, &state, &busy, &cancel, false);
                }
            },
        );
    }
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        let cancel = Arc::clone(&cancel);
        ui.on_cancel_clicked(move || {
            cancel.store(true, Ordering::SeqCst);
            if let Some(ui) = weak.upgrade() {
                if ui.get_screen() == SCREEN_PROGRESS {
                    ui.set_status_right("취소하는 중…".into());
                } else {
                    ui.set_screen(if state.borrow().listing.is_some() {
                        SCREEN_LIST
                    } else {
                        SCREEN_EMPTY
                    });
                }
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        ui.on_background_clicked(move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_screen(if state.borrow().listing.is_some() {
                    SCREEN_LIST
                } else {
                    SCREEN_EMPTY
                });
                ui.set_status_right("백그라운드에서 작업 중…".into());
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        ui.on_about_clicked(move || {
            if let Some(ui) = weak.upgrade() {
                state.borrow_mut().prev_screen = ui.get_screen();
                refresh_shell_status(&ui);
                ui.set_screen(SCREEN_ABOUT);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_shell_register_clicked(move || {
            if let Some(ui) = weak.upgrade() {
                shell_register(&ui);
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_shell_unregister_clicked(move || {
            if let Some(ui) = weak.upgrade() {
                shell_unregister(&ui);
            }
        });
    }
    {
        let weak = ui.as_weak();
        let state = Rc::clone(&state);
        ui.on_close_dialog_clicked(move || {
            if let Some(ui) = weak.upgrade() {
                let prev = state.borrow().prev_screen;
                ui.set_screen(if prev == SCREEN_ABOUT {
                    SCREEN_EMPTY
                } else {
                    prev
                });
            }
        });
    }

    match action {
        // --compress <file...>: multi-select from the Explorer verb or
        // the Win11 menu lands on the compress setup screen.
        CliAction::Compress(paths) => {
            let total = paths.len();
            let existing: Vec<PathBuf> = paths.into_iter().filter(|p| p.exists()).collect();
            if existing.is_empty() {
                show_error(&ui, "압축할 파일을 찾을 수 없습니다");
            } else {
                let missing = total - existing.len();
                setup_compress_multi(&ui, &state, existing);
                if missing > 0 {
                    ui.set_status_right(format!("찾을 수 없는 항목 {missing}개 제외").into());
                }
            }
        }
        // Positional arg: open archive / folder (Explorer menu, drag target).
        CliAction::Gui(Some(first)) => open_path(&ui, &state, first),
        _ => {}
    }

    ui.run()?;
    Ok(())
}

fn selftest() -> Result<(), Box<dyn std::error::Error>> {
    use jangmunzip_core::{sevenz_ops, zip_ops, ArchiveInput};

    let dir = std::env::temp_dir().join(format!("jangmunzip-selftest-{}", std::process::id()));
    let src = dir.join("src");
    std::fs::create_dir_all(&src)?;
    let payload: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
    let file = src.join("자료.bin");
    std::fs::write(&file, &payload)?;
    let inputs = vec![ArchiveInput::new("자료.bin", file)];

    let zip_path = dir.join("test.zip");
    zip_ops::create_zip(&inputs, &zip_path)?;
    let zip_out = dir.join("zip-out");
    zip_ops::extract_zip(&zip_path, &zip_out)?;
    assert_eq!(std::fs::read(zip_out.join("자료.bin"))?, payload);
    println!("zip roundtrip OK");

    let sevenz_path = dir.join("test.7z");
    sevenz_ops::create_7z(&inputs, &sevenz_path)?;
    let sevenz_out = dir.join("7z-out");
    sevenz_ops::extract_7z(&sevenz_path, &sevenz_out)?;
    assert_eq!(std::fs::read(sevenz_out.join("자료.bin"))?, payload);
    println!("7z roundtrip OK");

    use jangmunzip_core::{alz_egg, formats, shell};
    const GZ: &[u8] = &[
        31, 139, 8, 0, 0, 0, 0, 0, 2, 3, 237, 201, 193, 13, 0, 16, 12, 64, 209, 187, 41, 186, 154,
        3, 66, 40, 209, 186, 152, 222, 28, 146, 255, 174, 175, 69, 45, 227, 232, 173, 75, 242, 220,
        35, 186, 137, 165, 158, 61, 153, 135, 198, 113, 28, 199, 113, 28, 199, 113, 159, 223, 3,
        93, 248, 101, 194, 240, 10, 0, 0,
    ];
    let gz_out = dir.join("formats-out.txt");
    let n = formats::extract_gz(
        GZ,
        &gz_out,
        Some(GZ.len() as u64),
        &formats::Limits::default(),
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(n, 2800);
    assert!(formats::safe_join(&dir, "../evil.txt").is_err());
    println!("formats gz OK");

    assert!(alz_egg::Archive::parse_alz(b"not an archive").is_err());
    assert!(alz_egg::Archive::parse_egg(&[b"not an archive"]).is_err());
    println!("alz-egg parse-reject OK");

    let info = shell::extract_smart::ArchiveInfo {
        archive_file_name: "자료.zip".to_string(),
        entries: vec![shell::extract_smart::EntryInfo::file("문서.txt", 10)],
        compressed_size: 100,
        encrypted: false,
        split: shell::extract_smart::SplitInfo::NotSplit,
    };
    let plan = shell::extract_smart::plan(&info, &[], &shell::extract_smart::Options::default())
        .map_err(|e| format!("{e:?}"))?;
    assert!(!plan.delete_source);
    let ops = shell::registry_plan::plan_register(r"C:\Apps\jangmunzip.exe")
        .map_err(|e| format!("{e:?}"))?;
    assert!(!ops.is_empty());
    println!("shell plan OK");

    // App-connection paths: unified list/smart-extract/create with progress.
    let listing = list_archive(&zip_path).map_err(|e| e.to_string())?;
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(
        detect_format(&zip_path),
        Some(jangmunzip_core::archive_ops::Format::Zip)
    );
    let mut seen_progress = false;
    let (dest, files, _) = smart_extract(&zip_path, &mut |p| {
        seen_progress = true;
        let _ = p.fraction();
        true
    })
    .map_err(|e| e.to_string())?;
    assert!(seen_progress);
    assert_eq!(files.len(), 1);
    assert_eq!(std::fs::read(dest.join("자료.bin"))?, payload);
    let folder = dir.join("폴더");
    std::fs::create_dir_all(folder.join("하위"))?;
    std::fs::write(folder.join("하위/문서.txt"), b"hello")?;
    let out7z = dir.join("폴더.7z");
    let inputs = collect_inputs(&folder).map_err(|e| e.to_string())?;
    create_archive(&inputs, &out7z, CreateFormat::SevenZ, 1, &mut |_| true)
        .map_err(|e| e.to_string())?;
    let listing7z = list_archive(&out7z).map_err(|e| e.to_string())?;
    assert_eq!(listing7z.entries.len(), 1);
    println!("archive_ops list/smart-extract/create OK");

    let _ = std::fs::remove_dir_all(&dir);
    println!("selftest OK");
    Ok(())
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn only_the_awaited_listing_is_applied() {
        let slot = LoadedSlot::default();
        for seq in [1, 2, 3] {
            slot.lock().unwrap().push(Loaded {
                seq,
                path: PathBuf::from(format!("{seq}.zip")),
                password: None,
                result: Err(jangmunzip_core::Error::PasswordRequired),
            });
        }
        let got = take_current(&slot, 2).expect("listing 2");
        assert_eq!(got.path, PathBuf::from("2.zip"));
        assert!(slot.lock().unwrap().is_empty());
        assert!(take_current(&slot, 4).is_none());
    }

    #[test]
    fn worker_checks_a_typed_password() {
        let dir = std::env::temp_dir().join(format!("jangmunzip-readlist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("memo.txt");
        std::fs::write(&file, b"hello").unwrap();
        let archive = dir.join("locked.7z");
        let options = CreateOptions {
            split_size: None,
            password: Some("right".into()),
        };
        create_archive_with_options(
            &[ArchiveInput::new("memo.txt", file)],
            &archive,
            CreateFormat::SevenZ,
            1,
            &options,
            &mut |_| true,
        )
        .unwrap();

        let listing = read_list(&archive, Some("right")).unwrap();
        assert_eq!(listing.entries.len(), 1);
        assert!(matches!(
            read_list(&archive, Some("wrong")),
            Err(jangmunzip_core::Error::WrongPassword)
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn compress_single_and_multi() {
        assert_eq!(
            parse_cli(&args(&["--compress", "a.txt"])).unwrap(),
            CliAction::Compress(vec![PathBuf::from("a.txt")])
        );
        assert_eq!(
            parse_cli(&args(&["--compress", "a.txt", "폴더", "b c.zip"])).unwrap(),
            CliAction::Compress(vec![
                PathBuf::from("a.txt"),
                PathBuf::from("폴더"),
                PathBuf::from("b c.zip"),
            ])
        );
    }

    #[test]
    fn compress_requires_a_path() {
        assert_eq!(
            parse_cli(&args(&["--compress"])).unwrap_err(),
            "--compress <file...>"
        );
    }

    #[test]
    fn compress_takes_everything_after_as_paths() {
        // A file literally named like a flag stays a path.
        assert_eq!(
            parse_cli(&args(&["--compress", "--password", "a.txt"])).unwrap(),
            CliAction::Compress(vec![PathBuf::from("--password"), PathBuf::from("a.txt")])
        );
    }

    #[test]
    fn shell_verb_flags_all_parse() {
        // Every flag registry_plan writes must land on its action:
        // --compress, --open (%1 archive / %V folder), --smart-extract.
        assert_eq!(
            parse_cli(&args(&["--open", "a.zip"])).unwrap(),
            CliAction::Gui(Some(PathBuf::from("a.zip")))
        );
        assert_eq!(
            parse_cli(&args(&["--open", "C:\\자료 폴더"])).unwrap(),
            CliAction::Gui(Some(PathBuf::from("C:\\자료 폴더")))
        );
        assert_eq!(parse_cli(&args(&["--open"])).unwrap_err(), "--open <path>");
        // Legacy alias from older registrations.
        assert_eq!(
            parse_cli(&args(&["--extract-smart", "a.zip"])).unwrap(),
            CliAction::SmartExtract {
                path: PathBuf::from("a.zip"),
                password: None,
                password_stdin: false,
            }
        );
        assert_eq!(
            parse_cli(&args(&["--extract-smart", "a.zip", "--password", "pw"])).unwrap(),
            CliAction::SmartExtract {
                path: PathBuf::from("a.zip"),
                password: Some("pw".into()),
                password_stdin: false,
            }
        );
    }

    #[test]
    fn existing_contracts_unchanged() {
        assert_eq!(
            parse_cli(&args(&["--selftest"])).unwrap(),
            CliAction::Selftest
        );
        assert_eq!(
            parse_cli(&args(&["--list", "a.zip"])).unwrap(),
            CliAction::List {
                path: PathBuf::from("a.zip"),
                password: None,
                password_stdin: false,
            }
        );
        assert_eq!(
            parse_cli(&args(&["--list", "a.7z", "--password-stdin"])).unwrap(),
            CliAction::List {
                path: PathBuf::from("a.7z"),
                password: None,
                password_stdin: true,
            }
        );
        assert_eq!(
            parse_cli(&args(&["--list", "a.7z", "--password", "pw"])).unwrap(),
            CliAction::List {
                path: PathBuf::from("a.7z"),
                password: Some("pw".into()),
                password_stdin: false,
            }
        );
        assert_eq!(
            parse_cli(&args(&["--smart-extract", "a.zip"])).unwrap(),
            CliAction::SmartExtract {
                path: PathBuf::from("a.zip"),
                password: None,
                password_stdin: false,
            }
        );
        assert_eq!(
            parse_cli(&args(&["--smart-extract", "a.zip", "--password", "pw"])).unwrap(),
            CliAction::SmartExtract {
                path: PathBuf::from("a.zip"),
                password: Some("pw".into()),
                password_stdin: false,
            }
        );
        assert_eq!(
            parse_cli(&args(&["--smart-extract", "a.zip", "--password-stdin"])).unwrap(),
            CliAction::SmartExtract {
                path: PathBuf::from("a.zip"),
                password: None,
                password_stdin: true,
            }
        );
        assert_eq!(parse_cli(&args(&[])).unwrap(), CliAction::Gui(None));
        assert_eq!(
            parse_cli(&args(&["a.zip"])).unwrap(),
            CliAction::Gui(Some(PathBuf::from("a.zip")))
        );
    }
}
