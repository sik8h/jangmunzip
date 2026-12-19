//! Windows 11 File Explorer top-level context-menu prototype.
//!
//! One packaged `IExplorerCommand` root ("장문집") with two subcommands:
//! compress the selection, or smart-extract a single archive. The DLL only
//! launches the sibling `jangmunzip.exe`; it contains no archive logic.
//!
//! This crate is not part of the root workspace. See `../README.md`.

/// CLSID registered in `sparse/AppxManifest.xml` (root command).
pub const CLSID_ROOT: &str = "e1ce59f1-78a0-4e83-b4ce-15abac6ab605";
/// Canonical name GUID for the compress subcommand.
pub const GUID_COMPRESS: &str = "b02a5577-8c5e-418a-af88-6d734525bdbb";
/// Canonical name GUID for the smart-extract subcommand.
pub const GUID_EXTRACT: &str = "b7c3c46b-2899-44e9-aaa9-c59f9257dcb4";

pub const ARCHIVE_EXTENSIONS: [&str; 12] = [
    "zip", "7z", "rar", "tar", "gz", "tgz", "xz", "bz2", "zst", "iso", "alz", "egg",
];

/// Pure selection policy, unit-tested on every platform.
pub fn is_archive_path(path: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => {
            ARCHIVE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
        }
        _ => false,
    }
}

/// Quote one argument for a Windows command line (CommandLineToArgvW rules).
pub fn quote_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                backslashes = 0;
                out.push(ch);
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_extension_policy() {
        assert!(is_archive_path(r"C:\a\사진.EGG"));
        assert!(is_archive_path("a.tar.gz"));
        assert!(!is_archive_path(r"C:\a\메모.txt"));
        assert!(!is_archive_path(".zip"));
        assert!(!is_archive_path("noext"));
    }

    #[test]
    fn quoting() {
        assert_eq!(quote_arg(r"C:\a\b.zip"), r"C:\a\b.zip");
        assert_eq!(quote_arg(r"C:\a b\c.zip"), r#""C:\a b\c.zip""#);
        assert_eq!(quote_arg(r#"C:\a"b\"#), r#""C:\a\"b\\""#);
    }
}

#[cfg(windows)]
mod com {
    use super::{is_archive_path, quote_arg};
    use std::cell::Cell;
    use std::ffi::c_void;
    use std::path::PathBuf;
    use windows::core::{implement, Error, GUID, HRESULT, PWSTR, Ref, Result, BOOL};
    use windows_core::Interface;
    use windows::Win32::Foundation::{E_INVALIDARG, E_POINTER, HINSTANCE, S_FALSE, S_OK};
    use windows::Win32::System::Com::{CoTaskMemAlloc, IBindCtx, IClassFactory, IClassFactory_Impl};
    use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
    use windows::Win32::System::Threading::{
        CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW,
    };
    use windows::Win32::UI::Shell::{
        IEnumExplorerCommand, IEnumExplorerCommand_Impl, IExplorerCommand,
        IExplorerCommand_Impl, IShellItemArray, SIGDN_FILESYSPATH,
    };

    // EXPCMDSTATE / EXPCMDFLAGS values (shobjidl_core.h).
    const ECS_ENABLED: u32 = 0;
    const ECS_HIDDEN: u32 = 2;
    const ECF_DEFAULT: u32 = 0;
    const ECF_HASSUBCOMMANDS: u32 = 1;

    pub const CLSID_ROOT_GUID: GUID =
        GUID::from_u128(0xe1ce59f1_78a0_4e83_b4ce_15abac6ab605);
    const GUID_COMPRESS: GUID = GUID::from_u128(0xb02a5577_8c5e_418a_af88_6d734525bdbb);
    const GUID_EXTRACT: GUID = GUID::from_u128(0xb7c3c46b_2899_44e9_aaa9_c59f9257dcb4);

    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        Root,
        Compress,
        Extract,
    }

    fn alloc_pwstr(text: &str) -> Result<PWSTR> {
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        unsafe {
            let ptr = CoTaskMemAlloc(wide.len() * 2) as *mut u16;
            if ptr.is_null() {
                return Err(Error::from_hresult(HRESULT(0x8007000Eu32 as i32)));
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            Ok(PWSTR(ptr))
        }
    }

    fn selection_paths(items: &Ref<IShellItemArray>) -> Vec<String> {
        let Some(array) = items.as_ref() else {
            return Vec::new();
        };
        let Ok(count) = (unsafe { array.GetCount() }) else {
            return Vec::new();
        };
        let mut paths = Vec::new();
        for i in 0..count {
            let Ok(item) = (unsafe { array.GetItemAt(i) }) else {
                continue;
            };
            if let Ok(pwstr) = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) } {
                if !pwstr.is_null() {
                    paths.push(unsafe { pwstr.to_string() }.unwrap_or_default());
                    unsafe { windows::Win32::System::Com::CoTaskMemFree(Some(pwstr.0 as _)) };
                }
            }
        }
        paths.into_iter().filter(|p| !p.is_empty()).collect()
    }

    fn sibling_exe() -> Option<PathBuf> {
        let mut buf = vec![0u16; 32768];
        let len = unsafe {
            GetModuleFileNameW(
                Some(HINSTANCE(module_handle()).into()),
                &mut buf,
            )
        };
        if len == 0 {
            return None;
        }
        let dll = PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]));
        dll.parent().map(|dir| dir.join("jangmunzip.exe"))
    }

    fn launch(flag: &str, paths: &[String]) -> Result<()> {
        let exe = sibling_exe().ok_or_else(|| Error::from_hresult(E_INVALIDARG))?;
        let exe_text = exe.to_string_lossy().into_owned();
        let mut command = quote_arg(&exe_text);
        command.push(' ');
        command.push_str(flag);
        for path in paths {
            command.push(' ');
            command.push_str(&quote_arg(path));
        }
        let mut command_wide: Vec<u16> = command.encode_utf16().chain([0]).collect();
        let exe_wide: Vec<u16> = exe_text.encode_utf16().chain([0]).collect();
        let mut startup = STARTUPINFOW::default();
        startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        let mut process = PROCESS_INFORMATION::default();
        unsafe {
            CreateProcessW(
                windows::core::PCWSTR(exe_wide.as_ptr()),
                Some(PWSTR(command_wide.as_mut_ptr())),
                None,
                None,
                false,
                windows::Win32::System::Threading::PROCESS_CREATION_FLAGS(0),
                None,
                None,
                &startup,
                &mut process,
            )?;
            let _ = windows::Win32::Foundation::CloseHandle(process.hProcess);
            let _ = windows::Win32::Foundation::CloseHandle(process.hThread);
        }
        Ok(())
    }

    #[implement(IExplorerCommand)]
    struct Command {
        kind: Kind,
    }

    impl IExplorerCommand_Impl for Command_Impl {
        fn GetTitle(&self, _items: Ref<IShellItemArray>) -> Result<PWSTR> {
            alloc_pwstr(match self.kind {
                Kind::Root => "장문집",
                Kind::Compress => "장문집으로 압축하기",
                Kind::Extract => "알아서 풀기",
            })
        }

        fn GetIcon(&self, _items: Ref<IShellItemArray>) -> Result<PWSTR> {
            // Icon resource string: "<exe path>,0". Falls back to no icon.
            match sibling_exe() {
                Some(exe) => alloc_pwstr(&format!("{},0", exe.to_string_lossy())),
                None => alloc_pwstr(""),
            }
        }

        fn GetToolTip(&self, _items: Ref<IShellItemArray>) -> Result<PWSTR> {
            alloc_pwstr(match self.kind {
                Kind::Root => "광고 없이 가볍게",
                Kind::Compress => "선택한 파일·폴더를 장문집으로 압축",
                Kind::Extract => "압축 파일을 알아서 풀기",
            })
        }

        fn GetCanonicalName(&self) -> Result<GUID> {
            Ok(match self.kind {
                Kind::Root => CLSID_ROOT_GUID,
                Kind::Compress => GUID_COMPRESS,
                Kind::Extract => GUID_EXTRACT,
            })
        }

        fn GetState(&self, items: Ref<IShellItemArray>, _slow: BOOL) -> Result<u32> {
            // Must stay fast: no file I/O beyond the paths Explorer gave us.
            let paths = selection_paths(&items);
            Ok(match self.kind {
                Kind::Root | Kind::Compress => {
                    if paths.is_empty() {
                        ECS_HIDDEN
                    } else {
                        ECS_ENABLED
                    }
                }
                Kind::Extract => {
                    if paths.len() == 1 && is_archive_path(&paths[0]) {
                        ECS_ENABLED
                    } else {
                        ECS_HIDDEN
                    }
                }
            })
        }

        fn Invoke(&self, items: Ref<IShellItemArray>, _ctx: Ref<IBindCtx>) -> Result<()> {
            let paths = selection_paths(&items);
            match self.kind {
                Kind::Root => Ok(()), // submenu only
                Kind::Compress => {
                    if paths.is_empty() {
                        Err(Error::from_hresult(E_INVALIDARG))
                    } else {
                        launch("--compress", &paths)
                    }
                }
                Kind::Extract => {
                    if paths.len() == 1 {
                        // Existing headless flag in jangmunzip-app.
                        launch("--smart-extract", &paths)
                    } else {
                        Err(Error::from_hresult(E_INVALIDARG))
                    }
                }
            }
        }

        fn GetFlags(&self) -> Result<u32> {
            Ok(if self.kind == Kind::Root {
                ECF_HASSUBCOMMANDS
            } else {
                ECF_DEFAULT
            })
        }

        fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
            if self.kind != Kind::Root {
                return Err(Error::from_hresult(E_INVALIDARG));
            }
            Ok(SubCommands {
                index: Cell::new(0),
            }
            .into())
        }
    }

    #[implement(IEnumExplorerCommand)]
    struct SubCommands {
        index: Cell<usize>,
    }

    impl IEnumExplorerCommand_Impl for SubCommands_Impl {
        fn Next(
            &self,
            celt: u32,
            out: *mut Option<IExplorerCommand>,
            fetched: *mut u32,
        ) -> HRESULT {
            if out.is_null() {
                return E_POINTER;
            }
            let kinds = [Kind::Compress, Kind::Extract];
            let mut written = 0u32;
            while written < celt && self.index.get() < kinds.len() {
                let command: IExplorerCommand = Command {
                    kind: kinds[self.index.get()],
                }
                .into();
                unsafe { *out.add(written as usize) = Some(command) };
                self.index.set(self.index.get() + 1);
                written += 1;
            }
            if !fetched.is_null() {
                unsafe { *fetched = written };
            }
            if written == celt {
                S_OK
            } else {
                S_FALSE
            }
        }

        fn Skip(&self, celt: u32) -> Result<()> {
            let next = self.index.get().saturating_add(celt as usize).min(2);
            self.index.set(next);
            Ok(())
        }

        fn Reset(&self) -> Result<()> {
            self.index.set(0);
            Ok(())
        }

        fn Clone(&self) -> Result<IEnumExplorerCommand> {
            Ok(SubCommands {
                index: Cell::new(self.index.get()),
            }
            .into())
        }
    }

    #[implement(IClassFactory)]
    struct Factory;

    impl IClassFactory_Impl for Factory_Impl {
        fn CreateInstance(
            &self,
            outer: Ref<windows::core::IUnknown>,
            iid: *const GUID,
            out: *mut *mut c_void,
        ) -> Result<()> {
            if out.is_null() {
                return Err(Error::from_hresult(E_POINTER));
            }
            unsafe { *out = std::ptr::null_mut() };
            if outer.is_some() {
                // Aggregation is not supported.
                return Err(Error::from_hresult(HRESULT(0x80040110u32 as i32)));
            }
            let root: IExplorerCommand = Command { kind: Kind::Root }.into();
            unsafe { root.query(iid, out).ok() }
        }

        fn LockServer(&self, _lock: BOOL) -> Result<()> {
            Ok(())
        }
    }

    static MODULE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    pub fn module_handle() -> *mut c_void {
        MODULE.load(std::sync::atomic::Ordering::Relaxed) as *mut c_void
    }

    pub fn set_module(handle: *mut c_void) {
        MODULE.store(handle as usize, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn class_object(clsid: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
        if clsid.is_null() || iid.is_null() || out.is_null() {
            return E_POINTER;
        }
        unsafe { *out = std::ptr::null_mut() };
        if unsafe { *clsid } != CLSID_ROOT_GUID {
            return HRESULT(0x80040111u32 as i32); // CLASS_E_CLASSNOTAVAILABLE
        }
        let factory: IClassFactory = Factory.into();
        unsafe { factory.query(iid, out) }
    }
}

#[cfg(windows)]
#[no_mangle]
pub extern "system" fn DllMain(
    module: *mut std::ffi::c_void,
    reason: u32,
    _reserved: *mut std::ffi::c_void,
) -> i32 {
    if reason == 1 {
        // DLL_PROCESS_ATTACH
        com::set_module(module);
    }
    1
}

#[cfg(windows)]
#[no_mangle]
pub extern "system" fn DllGetClassObject(
    clsid: *const std::ffi::c_void,
    iid: *const std::ffi::c_void,
    out: *mut *mut std::ffi::c_void,
) -> i32 {
    com::class_object(clsid as _, iid as _, out).0
}

#[cfg(windows)]
#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> i32 {
    // S_FALSE: keep the DLL loaded; Explorer/dllhost owns the lifetime.
    1
}
