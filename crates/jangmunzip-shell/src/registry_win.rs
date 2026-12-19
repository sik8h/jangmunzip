//! Windows 전용: 등록 계획을 실제 HKCU 레지스트리에 적용.
//!
//! - `HKEY_CURRENT_USER` 아래만 쓰므로 관리자 권한 불필요.
//! - 의존성 없이 advapi32/shell32 FFI를 직접 선언한다.
//! - 해제 시 없는 키·값은 성공으로 취급(멱등).
//! - 적용 후 `SHChangeNotify(SHCNE_ASSOCCHANGED)`로 Explorer에 알린다.

use crate::registry_plan::{plan_register, plan_unregister, RegOp, CLASSES_ROOT, VERB_COMPRESS};
use std::ffi::c_void;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::ptr;

type Hkey = *mut c_void;
const HKEY_CURRENT_USER: Hkey = 0x8000_0001usize as Hkey;

const KEY_QUERY_VALUE: u32 = 0x0001;
const KEY_SET_VALUE: u32 = 0x0002;
const KEY_CREATE_SUB_KEY: u32 = 0x0004;
const REG_OPTION_NON_VOLATILE: u32 = 0;
const REG_SZ: u32 = 1;
const ERROR_SUCCESS: i32 = 0;
const ERROR_FILE_NOT_FOUND: i32 = 2;
const SHCNE_ASSOCCHANGED: u32 = 0x0800_0000;
const SHCNF_IDLIST: u32 = 0x0000;

#[link(name = "advapi32")]
extern "system" {
    fn RegCreateKeyExW(
        hkey: Hkey,
        sub_key: *const u16,
        reserved: u32,
        class: *const u16,
        options: u32,
        sam_desired: u32,
        security_attributes: *const c_void,
        result: *mut Hkey,
        disposition: *mut u32,
    ) -> i32;
    fn RegOpenKeyExW(
        hkey: Hkey,
        sub_key: *const u16,
        options: u32,
        sam_desired: u32,
        result: *mut Hkey,
    ) -> i32;
    fn RegSetValueExW(
        hkey: Hkey,
        value_name: *const u16,
        reserved: u32,
        data_type: u32,
        data: *const u8,
        data_len: u32,
    ) -> i32;
    fn RegQueryValueExW(
        hkey: Hkey,
        value_name: *const u16,
        reserved: *mut u32,
        data_type: *mut u32,
        data: *mut u8,
        data_len: *mut u32,
    ) -> i32;
    fn RegDeleteTreeW(hkey: Hkey, sub_key: *const u16) -> i32;
    fn RegDeleteValueW(hkey: Hkey, value_name: *const u16) -> i32;
    fn RegCloseKey(hkey: Hkey) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn SHChangeNotify(
        event_id: u32,
        flags: u32,
        item1: *const c_void,
        item2: *const c_void,
    );
}

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn check(code: i32) -> io::Result<()> {
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code))
    }
}

struct KeyGuard(Hkey);

impl Drop for KeyGuard {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}

fn create_key(sub_key: &str) -> io::Result<KeyGuard> {
    let wide_key = wide(sub_key);
    let mut handle: Hkey = ptr::null_mut();
    let code = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide_key.as_ptr(),
            0,
            ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE | KEY_CREATE_SUB_KEY,
            ptr::null(),
            &mut handle,
            ptr::null_mut(),
        )
    };
    check(code)?;
    Ok(KeyGuard(handle))
}

fn set_string_value(key: &str, name: Option<&str>, value: &str) -> io::Result<()> {
    let guard = create_key(key)?;
    let wide_name = name.map(wide);
    let wide_value = wide(value);
    let code = unsafe {
        RegSetValueExW(
            guard.0,
            wide_name
                .as_ref()
                .map_or(ptr::null(), |v| v.as_ptr()),
            0,
            REG_SZ,
            wide_value.as_ptr() as *const u8,
            (wide_value.len() * 2) as u32,
        )
    };
    check(code)
}

fn delete_key_tree(key: &str) -> io::Result<()> {
    let wide_key = wide(key);
    let code = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide_key.as_ptr()) };
    if code == ERROR_FILE_NOT_FOUND {
        Ok(()) // 이미 없음: 멱등
    } else {
        check(code)
    }
}

fn delete_value(key: &str, name: &str) -> io::Result<()> {
    let wide_key = wide(key);
    let mut handle: Hkey = ptr::null_mut();
    let code = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide_key.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut handle,
        )
    };
    if code == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    check(code)?;
    let guard = KeyGuard(handle);
    let wide_name = wide(name);
    let code = unsafe { RegDeleteValueW(guard.0, wide_name.as_ptr()) };
    if code == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        check(code)
    }
}

/// 문자열 값 읽기. 키·값이 없으면 `Ok(None)`.
pub fn read_string_value(key: &str, name: Option<&str>) -> io::Result<Option<String>> {
    let wide_key = wide(key);
    let mut handle: Hkey = ptr::null_mut();
    let code = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide_key.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &mut handle,
        )
    };
    if code == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    check(code)?;
    let guard = KeyGuard(handle);
    let wide_name = name.map(wide);
    let name_ptr = wide_name.as_ref().map_or(ptr::null(), |v| v.as_ptr());

    let mut data_len: u32 = 0;
    let code = unsafe {
        RegQueryValueExW(
            guard.0,
            name_ptr,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut data_len,
        )
    };
    if code == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    check(code)?;

    let mut buf: Vec<u16> = vec![0; (data_len as usize).div_ceil(2)];
    let code = unsafe {
        RegQueryValueExW(
            guard.0,
            name_ptr,
            ptr::null_mut(),
            ptr::null_mut(),
            buf.as_mut_ptr() as *mut u8,
            &mut data_len,
        )
    };
    check(code)?;
    while buf.last() == Some(&0) {
        buf.pop();
    }
    Ok(Some(String::from_utf16_lossy(&buf)))
}

fn apply_op(op: &RegOp) -> io::Result<()> {
    match op {
        RegOp::SetValue { key, name, value } => set_string_value(key, name.as_deref(), value),
        RegOp::DeleteKey { key } => delete_key_tree(key),
        RegOp::DeleteValue { key, name } => delete_value(key, name),
    }
}

fn notify_assoc_changed() {
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, ptr::null(), ptr::null());
    }
}

/// 우클릭 메뉴·파일 연결 등록 (HKCU, 관리자 권한 없음).
pub fn register(exe_path: &str) -> io::Result<()> {
    let ops = plan_register(exe_path)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
    for op in &ops {
        apply_op(op)?;
    }
    notify_assoc_changed();
    Ok(())
}

/// 등록 해제. 장문집이 만든 키·값만 지운다.
pub fn unregister() -> io::Result<()> {
    for op in &plan_unregister() {
        apply_op(op)?;
    }
    notify_assoc_changed();
    Ok(())
}

/// 현재 등록된 압축 명령의 exe 경로. 미등록이면 `Ok(None)`.
/// 앱 시작 시 `registry_plan::needs_reregister`와 함께 재등록 제안에 쓴다.
pub fn registered_exe_path() -> io::Result<Option<String>> {
    let command_key = format!(r"{CLASSES_ROOT}\*\shell\{VERB_COMPRESS}\command");
    let command = read_string_value(&command_key, None)?;
    Ok(command.and_then(|c| crate::registry_plan::parse_exe_from_command(&c)))
}
