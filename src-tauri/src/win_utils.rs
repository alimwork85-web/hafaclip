use crate::hot_zone::{panel_width_px, PREVIEW_SPACE, WINDOW_SHADOW_PAD};
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

#[cfg(windows)]
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
#[cfg(windows)]
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegEnumValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, REG_SZ,
    RRF_RT_REG_DWORD,
};
#[cfg(windows)]
use windows::Win32::System::Threading::CreateMutexW;
#[cfg(windows)]
use windows::Win32::UI::HiDpi::GetDpiForWindow;
#[cfg(windows)]
use windows::Win32::UI::Shell::{
    DefSubclassProc, FileOpenDialog, FileSaveDialog, IFileDialog, RemoveWindowSubclass,
    SetWindowSubclass, ShellExecuteW, FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH,
};
#[cfg(windows)]
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
#[cfg(windows)]
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowLongW, GetWindowRect, MessageBoxW, SetWindowLongW, GWL_EXSTYLE,
    MA_NOACTIVATE, MB_ICONWARNING, MB_RIGHT, MB_RTLREADING, MB_SETFOREGROUND, MB_TOPMOST,
    STYLESTRUCT, SWP_NOACTIVATE, SW_SHOWNORMAL, WINDOWPOS, WM_MOUSEACTIVATE, WM_NCDESTROY,
    WM_STYLECHANGING, WM_WINDOWPOSCHANGING, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
#[cfg(windows)]
use windows::core::{HSTRING, PCWSTR};

/// The portable copy's data folder: `data` beside the program, when `portable.txt` is there too.
pub fn portable_data_dir() -> Option<PathBuf> {
    portable_data_in(std::env::current_exe().ok()?.parent()?)
}

fn portable_data_in(exe_dir: &Path) -> Option<PathBuf> {
    exe_dir.join("portable.txt").is_file().then(|| exe_dir.join("data"))
}

/// Prepares the portable copy: WebView2 keeps its files in the data folder too.
/// Returns false, after telling the user, when nothing can be saved there.
pub fn prepare_portable(data: &Path) -> bool {
    let probe = data.join(".write-test");
    let writable = std::fs::create_dir_all(data).and_then(|_| std::fs::write(&probe, b"")).is_ok();
    let _ = std::fs::remove_file(&probe);
    if writable {
        std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", data.join("webview"));
        return true;
    }
    #[cfg(windows)]
    {
        let (text, direction) = if crate::i18n::resolve_lang("system", &system_locale()) == "ar" {
            ("لا يمكن الحفظ في هذا المجلد. انقل مجلد HafaClip إلى مكان آخر ثم شغّله.", MB_RTLREADING | MB_RIGHT)
        } else {
            ("HafaClip cannot save in this folder. Move the HafaClip folder somewhere else, then start it again.", Default::default())
        };
        unsafe {
            MessageBoxW(None, &HSTRING::from(text), &HSTRING::from("HafaClip"), MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND | direction);
        }
    }
    false
}

/// Returns the user data folder: `EDGE_CLIPBOARD_DATA` if set, then the portable copy's own folder,
/// otherwise `%APPDATA%\edge-clipboard`.
pub fn data_dir() -> PathBuf {
    if let Some(custom) = std::env::var_os("EDGE_CLIPBOARD_DATA") {
        if !custom.is_empty() {
            return PathBuf::from(custom);
        }
    }
    if let Some(portable) = portable_data_dir() {
        return portable;
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("edge-clipboard");
    }
    std::env::temp_dir().join("edge-clipboard")
}

/// Holds a named Win32 mutex so only one HafaClip instance runs per data directory.
pub struct SingleInstanceGuard {
    #[cfg(windows)]
    handle: isize,
}

impl SingleInstanceGuard {
    pub fn acquire(data_dir: &Path) -> Option<Self> {
        #[cfg(windows)]
        unsafe {
            let mut hash = 0xcbf29ce484222325u64;
            for b in data_dir.to_string_lossy().to_ascii_lowercase().bytes() {
                hash ^= b as u64;
                hash = hash.wrapping_mul(0x100000001b3);
            }
            let name = HSTRING::from(format!("Local\\HafaClip-{hash:016x}"));
            let handle = CreateMutexW(None, false, &name).ok()?;
            if windows::Win32::Foundation::GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                return None;
            }
            Some(Self {
                handle: handle.0 as isize,
            })
        }
        #[cfg(not(windows))]
        {
            let _ = data_dir;
            Some(Self {})
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            let handle = HANDLE(self.handle as *mut _);
            if !handle.is_invalid() {
                let _ = CloseHandle(handle);
            }
        }
    }
}

pub fn is_windows_dark_mode() -> bool {
    #[cfg(windows)]
    unsafe {
        let subkey = HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let val_name = HSTRING::from("AppsUseLightTheme");
        let mut data = 1u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        let ok = RegGetValueW(
            HKEY_CURRENT_USER,
            &subkey,
            &val_name,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut _),
            Some(&mut size),
        );
        if ok.is_ok() {
            return data == 0;
        }
    }
    true
}

pub fn system_locale() -> String {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES};
        let lcid = GetUserDefaultUILanguage() as u32;
        let mut buf = [0u16; 85];
        let len = LCIDToLocaleName(lcid, Some(&mut buf), LOCALE_ALLOW_NEUTRAL_NAMES);
        if len > 1 {
            return String::from_utf16_lossy(&buf[..(len as usize - 1)]);
        }
    }
    "en-US".into()
}

/// Adds or removes the HKCU Run startup entry (and drops the old "Edge Clipboard" entry).
pub fn apply_launch_at_login(enabled: bool) {
    // A portable copy leaves nothing in the registry, nor touches the installed copy's entry.
    if std::env::var_os("EDGE_CLIPBOARD_DATA").is_some() || portable_data_dir().is_some() {
        return;
    }
    #[cfg(windows)]
    unsafe {
        let subkey = HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &subkey, Some(0), KEY_SET_VALUE | KEY_READ, &mut hkey).is_err() {
            return;
        }
        let old_name = HSTRING::from("Edge Clipboard");
        let _ = RegDeleteValueW(hkey, &old_name);

        let name = HSTRING::from("HafaClip");
        if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\"", exe.to_string_lossy());
                let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
                let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
                let _ = RegSetValueExW(hkey, &name, Some(0), REG_SZ, Some(bytes));
            }
        } else {
            let _ = RegDeleteValueW(hkey, &name);
        }
        let _ = RegCloseKey(hkey);
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
    }
}

/// Windows' own file window for a ZIP: where to save one named `save_as`, or which one to open.
/// Blocks until it closes; `None` when the user cancels.
pub fn pick_zip(owner: isize, save_as: Option<&str>) -> Option<PathBuf> {
    #[cfg(windows)]
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let picked = (|| -> windows::core::Result<PathBuf> {
            let kind = if save_as.is_some() { &FileSaveDialog } else { &FileOpenDialog };
            let dialog: IFileDialog = CoCreateInstance(kind, None, CLSCTX_INPROC_SERVER)?;
            let (label, pattern) = (HSTRING::from("ZIP"), HSTRING::from("*.zip"));
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: PCWSTR(label.as_ptr()),
                pszSpec: PCWSTR(pattern.as_ptr()),
            }])?;
            dialog.SetDefaultExtension(&HSTRING::from("zip"))?;
            if let Some(name) = save_as {
                dialog.SetFileName(&HSTRING::from(name))?;
            }
            dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM)?;
            dialog.Show(Some(HWND(owner as *mut _)))?;
            let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let picked = PathBuf::from(path.to_string().unwrap_or_default());
            CoTaskMemFree(Some(path.0 as *const _));
            Ok(picked)
        })();
        if com.is_ok() {
            CoUninitialize();
        }
        picked.ok()
    }
    #[cfg(not(windows))]
    {
        let _ = (owner, save_as);
        None
    }
}

pub fn open_path_in_shell(target: &str) {
    #[cfg(windows)]
    unsafe {
        let op = HSTRING::from("open");
        let file = HSTRING::from(target);
        ShellExecuteW(None, &op, &file, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
    #[cfg(not(windows))]
    {
        let _ = target;
    }
}

pub fn show_in_folder(path: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{path}\""))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

pub fn open_terminal_in(dir: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        let dir_str = dir.to_string_lossy().into_owned();
        if Command::new("wt.exe")
            .args(["-d", &dir_str])
            .creation_flags(DETACHED_PROCESS)
            .spawn()
            .is_err()
        {
            let _ = Command::new("cmd.exe")
                .current_dir(dir)
                .creation_flags(CREATE_NEW_CONSOLE)
                .spawn();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
    }
}

pub fn text_scale_factor() -> f64 {
    #[cfg(windows)]
    {
        if let Ok(ui) = windows::UI::ViewManagement::UISettings::new() {
            if let Ok(scale) = ui.TextScaleFactor() {
                if scale.is_finite() && scale > 0.5 && scale < 4.0 {
                    return scale;
                }
            }
        }
    }
    1.0
}

/// Positions and sizes the window against the primary monitor's work area.
pub fn place_window(win: &WebviewWindow, edge: &str, panel_width: &str, preview_open: bool) {
    let Ok(Some(monitor)) = win.primary_monitor() else {
        return;
    };
    let wa = monitor.work_area();
    let scale = monitor.scale_factor() * text_scale_factor();
    let logical_w =
        panel_width_px(panel_width) + WINDOW_SHADOW_PAD + if preview_open { PREVIEW_SPACE } else { 0 };
    let phys_w = ((logical_w as f64) * scale).round() as i32;
    let phys_x = if edge == "right" {
        wa.position.x + wa.size.width as i32 - phys_w
    } else {
        wa.position.x
    };
    let _ = win.set_position(PhysicalPosition::new(phys_x, wa.position.y));
    let _ = win.set_size(PhysicalSize::new(phys_w.max(1) as u32, wa.size.height));
}

#[cfg(windows)]
const NOACTIVATE_SUBCLASS_ID: usize = 0x4841_4641;

#[cfg(windows)]
unsafe extern "system" fn noactivate_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    uid_subclass: usize,
    _dw_ref_data: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        let _ = RemoveWindowSubclass(hwnd, Some(noactivate_subclass_proc), uid_subclass);
        return DefSubclassProc(hwnd, msg, wparam, lparam);
    }
    // tao rewrites the extended style on every focus or click-through change and puts
    // WS_EX_APPWINDOW back, which brings back the taskbar button `skip_taskbar` removed.
    // A tool window never gets one, so every change keeps it a tool window.
    if msg == WM_STYLECHANGING && wparam.0 as i32 == GWL_EXSTYLE.0 && lparam.0 != 0 {
        let ss = &mut *(lparam.0 as *mut STYLESTRUCT);
        ss.styleNew = (ss.styleNew | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0;
    }
    let noactivate = (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0) != 0;
    if noactivate {
        if msg == WM_WINDOWPOSCHANGING && lparam.0 != 0 {
            let wp = &mut *(lparam.0 as *mut WINDOWPOS);
            wp.flags |= SWP_NOACTIVATE;
        } else if msg == WM_MOUSEACTIVATE {
            return LRESULT(MA_NOACTIVATE as isize);
        }
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

/// Prevents `ShowWindow(SW_SHOW)` from activating `hwnd` while `WS_EX_NOACTIVATE` is set.
pub fn install_noactivate_guard(hwnd: isize) {
    #[cfg(windows)]
    if hwnd != 0 {
        unsafe {
            let h = HWND(hwnd as *mut _);
            // Subclass first, so this style change already becomes a tool window (see the proc).
            let _ = SetWindowSubclass(h, Some(noactivate_subclass_proc), NOACTIVATE_SUBCLASS_ID, 0);
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            SetWindowLongW(h, GWL_EXSTYLE, (ex | WS_EX_NOACTIVATE.0) as i32);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
    }
}

/// Updates `WS_EX_NOACTIVATE` immediately alongside Tauri's `set_focusable`.
pub fn set_window_focusable(win: &WebviewWindow, focusable: bool) {
    #[cfg(windows)]
    if let Ok(h) = win.hwnd() {
        unsafe {
            let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            let next = if focusable {
                ex & !WS_EX_NOACTIVATE.0
            } else {
                ex | WS_EX_NOACTIVATE.0
            };
            if next != ex {
                SetWindowLongW(h, GWL_EXSTYLE, next as i32);
            }
        }
    }
    let _ = win.set_focusable(focusable);
}

#[cfg(windows)]
pub fn window_hwnd(win: &WebviewWindow) -> isize {
    win.hwnd().map(|h| h.0 as isize).unwrap_or(0)
}

#[cfg(not(windows))]
pub fn window_hwnd(_win: &WebviewWindow) -> isize {
    0
}

#[cfg(windows)]
pub fn cursor_and_logical_bounds(hwnd: isize) -> Option<(f64, f64, f64, f64)> {
    if hwnd == 0 {
        return None;
    }
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).ok()?;
        let mut rect = RECT::default();
        GetWindowRect(HWND(hwnd as *mut _), &mut rect).ok()?;
        let dpi = GetDpiForWindow(HWND(hwnd as *mut _));
        let base_scale = if dpi > 0 { dpi as f64 / 96.0 } else { 1.0 };
        let scale = base_scale * text_scale_factor();
        let rel_x = (pt.x - rect.left) as f64 / scale;
        let rel_y = (pt.y - rect.top) as f64 / scale;
        let width = (rect.right - rect.left) as f64 / scale;
        let height = (rect.bottom - rect.top) as f64 / scale;
        Some((rel_x, rel_y, width, height))
    }
}

#[cfg(not(windows))]
pub fn cursor_and_logical_bounds(_hwnd: isize) -> Option<(f64, f64, f64, f64)> {
    None
}

pub fn windows_version_label() -> String {
    #[cfg(windows)]
    unsafe {
        let subkey = HSTRING::from(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        let read_str = |name: &str| -> Option<String> {
            let vname = HSTRING::from(name);
            let mut buf = [0u16; 64];
            let mut size = (buf.len() * 2) as u32;
            RegGetValueW(
                windows::Win32::System::Registry::HKEY_LOCAL_MACHINE,
                &subkey,
                &vname,
                windows::Win32::System::Registry::RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr() as *mut _),
                Some(&mut size),
            )
            .ok()
            .ok()?;
            let len = (size as usize / 2).saturating_sub(1);
            Some(String::from_utf16_lossy(&buf[..len]))
        };
        if let Some(build) = read_str("CurrentBuildNumber") {
            let disp = read_str("DisplayVersion").unwrap_or_default();
            return if disp.is_empty() {
                format!("Windows build {build} ({})", std::env::consts::ARCH)
            } else {
                format!("Windows {disp} (build {build}, {})", std::env::consts::ARCH)
            };
        }
    }
    format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH)
}

const FONT_STYLE_SUFFIXES: &[&str] = &[
    "regular",
    "bold",
    "italic",
    "light",
    "medium",
    "semibold",
    "extrabold",
    "black",
    "thin",
    "narrow",
    "condensed",
    "oblique",
];

fn clean_font_family(raw: &str) -> Vec<String> {
    let base = match raw.rfind('(') {
        Some(idx) if raw.trim_end().ends_with(')') => raw[..idx].trim(),
        _ => raw.trim(),
    };
    base.split('&')
        .filter_map(|part| {
            let mut s = part.trim();
            loop {
                let lower = s.to_ascii_lowercase();
                let mut stripped = false;
                for suffix in FONT_STYLE_SUFFIXES {
                    if let Some(rest) = lower.strip_suffix(suffix) {
                        if rest.ends_with(char::is_whitespace) || rest.is_empty() {
                            s = s[..rest.len()].trim_end();
                            stripped = true;
                            break;
                        }
                    }
                }
                if !stripped {
                    break;
                }
            }
            let s = s.trim();
            (!s.is_empty()).then(|| s.to_string())
        })
        .collect()
}

/// Returns sorted, deduplicated font family names installed in Windows Registry.
pub fn installed_system_fonts() -> Vec<String> {
    let mut seen = std::collections::HashSet::<String>::new();
    let mut out = Vec::new();
    #[cfg(windows)]
    unsafe {
        let subkey = HSTRING::from(r"Software\Microsoft\Windows NT\CurrentVersion\Fonts");
        for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, &subkey, Some(0), KEY_READ, &mut hkey).is_err() {
                continue;
            }
            let mut index = 0u32;
            loop {
                let mut name_buf = [0u16; 260];
                let mut name_len = name_buf.len() as u32;
                let res = RegEnumValueW(
                    hkey,
                    index,
                    Some(windows::core::PWSTR(name_buf.as_mut_ptr())),
                    &mut name_len,
                    None,
                    None,
                    None,
                    None,
                );
                if res.is_err() {
                    break;
                }
                let raw = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                for fam in clean_font_family(&raw) {
                    let key = fam.to_ascii_lowercase();
                    if seen.insert(key) {
                        out.push(fam);
                    }
                }
                index += 1;
            }
            let _ = RegCloseKey(hkey);
        }
    }
    out.sort_by_key(|a| a.to_ascii_lowercase());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_only_with_its_marker_file() {
        let dir = std::env::temp_dir().join(format!("hafaclip-portable-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(portable_data_in(&dir), None);
        std::fs::write(dir.join("portable.txt"), "").unwrap();
        assert_eq!(portable_data_in(&dir), Some(dir.join("data")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn clean_font_family_strips_format_and_style_suffixes() {
        assert_eq!(
            clean_font_family("Segoe UI Bold Italic (TrueType)"),
            vec!["Segoe UI"]
        );
        assert_eq!(
            clean_font_family("Cascadia Mono SemiBold (TrueType)"),
            vec!["Cascadia Mono"]
        );
        assert_eq!(clean_font_family("Cairo Regular (OpenType)"), vec!["Cairo"]);
        assert_eq!(
            clean_font_family("Cambria & Cambria Math (TrueType)"),
            vec!["Cambria", "Cambria Math"]
        );
    }
}
