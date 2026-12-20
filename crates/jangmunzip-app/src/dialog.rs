//! Native file/folder picker with zero added dependencies.
//!
//! Decision (see APP_CONNECT.md): rfd/native-dialog/tinyfiledialogs are
//! all permissively licensed, but each adds code or a C build step.
//! Windows is the primary target, so we call the Win32 common dialogs
//! directly (same FFI approach as the shell crate). On Linux we shell
//! out to zenity/kdialog when present; drag-and-drop and CLI args are
//! the fallback everywhere.

use std::path::PathBuf;

pub fn pick_file() -> Option<PathBuf> {
    imp::pick_file()
}

pub fn pick_folder() -> Option<PathBuf> {
    imp::pick_folder()
}

#[cfg(windows)]
mod imp {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::PathBuf;

    #[repr(C)]
    struct OpenFilenameW {
        l_struct_size: u32,
        hwnd_owner: *mut std::ffi::c_void,
        h_instance: *mut std::ffi::c_void,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: *mut std::ffi::c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut std::ffi::c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[repr(C)]
    struct BrowseInfoW {
        hwnd_owner: *mut std::ffi::c_void,
        pidl_root: *const std::ffi::c_void,
        psz_display_name: *mut u16,
        lpsz_title: *const u16,
        ul_flags: u32,
        lpfn: *mut std::ffi::c_void,
        l_param: isize,
        i_image: i32,
    }

    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFilenameW) -> i32;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHBrowseForFolderW(bi: *mut BrowseInfoW) -> *mut std::ffi::c_void;
        fn SHGetPathFromIDListW(pidl: *const std::ffi::c_void, path: *mut u16) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoTaskMemFree(pv: *mut std::ffi::c_void);
    }

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn from_wide(buf: &[u16]) -> PathBuf {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        PathBuf::from(OsString::from_wide(&buf[..len]))
    }

    pub fn pick_file() -> Option<PathBuf> {
        let filter = wide(
            "압축 파일\0*.zip;*.7z;*.alz;*.egg;*.rar;*.tar;*.gz;*.bz2;*.xz;*.zst;*.iso\0모든 파일\0*.*\0",
        );
        let title = wide("압축 파일 열기");
        let mut file_buf = vec![0u16; 4096];
        let mut ofn = OpenFilenameW {
            l_struct_size: std::mem::size_of::<OpenFilenameW>() as u32,
            hwnd_owner: std::ptr::null_mut(),
            h_instance: std::ptr::null_mut(),
            lpstr_filter: filter.as_ptr(),
            lpstr_custom_filter: std::ptr::null_mut(),
            n_max_cust_filter: 0,
            n_filter_index: 1,
            lpstr_file: file_buf.as_mut_ptr(),
            n_max_file: file_buf.len() as u32,
            lpstr_file_title: std::ptr::null_mut(),
            n_max_file_title: 0,
            lpstr_initial_dir: std::ptr::null(),
            lpstr_title: title.as_ptr(),
            // OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_EXPLORER
            flags: 0x0000_1000 | 0x0000_0800 | 0x0008_0000,
            n_file_offset: 0,
            n_file_extension: 0,
            lpstr_def_ext: std::ptr::null(),
            l_cust_data: 0,
            lpfn_hook: std::ptr::null_mut(),
            lp_template_name: std::ptr::null(),
            pv_reserved: std::ptr::null_mut(),
            dw_reserved: 0,
            flags_ex: 0,
        };
        let ok = unsafe { GetOpenFileNameW(&mut ofn) };
        if ok == 0 {
            None
        } else {
            Some(from_wide(&file_buf))
        }
    }

    pub fn pick_folder() -> Option<PathBuf> {
        let title = wide("압축할 폴더 선택");
        let mut display = vec![0u16; 260];
        let mut bi = BrowseInfoW {
            hwnd_owner: std::ptr::null_mut(),
            pidl_root: std::ptr::null(),
            psz_display_name: display.as_mut_ptr(),
            lpsz_title: title.as_ptr(),
            // BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE
            ul_flags: 0x0000_0001 | 0x0000_0040,
            lpfn: std::ptr::null_mut(),
            l_param: 0,
            i_image: 0,
        };
        let pidl = unsafe { SHBrowseForFolderW(&mut bi) };
        if pidl.is_null() {
            return None;
        }
        let mut path_buf = vec![0u16; 4096];
        let ok = unsafe { SHGetPathFromIDListW(pidl, path_buf.as_mut_ptr()) };
        unsafe { CoTaskMemFree(pidl) };
        if ok == 0 {
            None
        } else {
            Some(from_wide(&path_buf))
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::PathBuf;
    use std::process::Command;

    fn run(cmd: &str, args: &[&str]) -> Option<PathBuf> {
        let out = Command::new(cmd).args(args).output().ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() {
            None
        } else {
            Some(PathBuf::from(text))
        }
    }

    pub fn pick_file() -> Option<PathBuf> {
        run(
            "zenity",
            &[
                "--file-selection",
                "--title=압축 파일 열기",
                "--file-filter=압축 파일 | *.zip *.7z *.alz *.egg *.rar *.tar *.gz *.bz2 *.xz *.zst *.iso",
                "--file-filter=모든 파일 | *",
            ],
        )
        .or_else(|| run("kdialog", &["--getopenfilename", "."]))
    }

    pub fn pick_folder() -> Option<PathBuf> {
        run(
            "zenity",
            &[
                "--file-selection",
                "--directory",
                "--title=압축할 폴더 선택",
            ],
        )
        .or_else(|| run("kdialog", &["--getexistingdirectory", "."]))
    }
}
