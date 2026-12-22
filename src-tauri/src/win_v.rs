//! Optional: opens the panel with Win+V instead of Windows' own clipboard window.
//!
//! Windows reserves Win+V, so `RegisterHotKey` refuses it. A low-level keyboard hook sees the key first.
//! It exists only while the setting is on, looks at nothing but the V key, and changes nothing in
//! Windows: when HafaClip quits, Win+V is Windows' again.

use std::sync::{mpsc, Mutex, OnceLock};
use tauri::AppHandle;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
    HC_ACTION, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

static APP: OnceLock<AppHandle> = OnceLock::new();
/// The hook's thread while it is installed.
static HOOK_THREAD: Mutex<Option<u32>> = Mutex::new(None);
/// Whether the V now held down was taken, so its repeats and its release are taken too.
static V_TAKEN: Mutex<bool> = Mutex::new(false);

#[derive(Debug, PartialEq)]
enum Action {
    Pass,
    Swallow,
    Open,
}

fn on_v(down: bool, win: bool, other_modifier: bool, taken: &mut bool) -> Action {
    if *taken {
        *taken = down;
        return Action::Swallow;
    }
    if down && win && !other_modifier {
        *taken = true;
        return Action::Open;
    }
    Action::Pass
}

fn is_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && (*(lparam.0 as *const KBDLLHOOKSTRUCT)).vkCode == VK_V.0 as u32 {
        let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let win = is_down(VK_LWIN) || is_down(VK_RWIN);
        let other = is_down(VK_CONTROL) || is_down(VK_MENU) || is_down(VK_SHIFT);
        let action = on_v(down, win, other, &mut V_TAKEN.lock().unwrap());
        if action == Action::Open {
            // Windows never sees this V, and a Win key pressed alone opens Start: give it another key.
            crate::clipboard::allow_focus();
            if let Some(app) = APP.get().cloned() {
                // Every key press on the PC waits for this function, so the work happens elsewhere.
                tauri::async_runtime::spawn(async move { crate::trigger_shortcut_toggle(&app) });
            }
        }
        if action != Action::Pass {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

/// Installs or removes the hook. Returns false when Windows refuses to install it.
pub fn set_enabled(app: &AppHandle, on: bool) -> bool {
    let mut thread = HOOK_THREAD.lock().unwrap();
    if on == thread.is_some() {
        return true;
    }
    if let Some(id) = thread.take() {
        let _ = unsafe { PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        return true;
    }
    let _ = APP.set(app.clone());
    *V_TAKEN.lock().unwrap() = false;
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("hafaclip-win-v".into())
        .spawn(move || unsafe {
            let module = GetModuleHandleW(None).ok().map(Into::into);
            let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), module, 0) {
                Ok(hook) => hook,
                Err(err) => {
                    eprintln!("[win+v] {err}");
                    return; // dropping `tx` reports the failure
                }
            };
            let _ = tx.send(GetCurrentThreadId());
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
            let _ = UnhookWindowsHookEx(hook);
        });
    *thread = spawned.ok().and_then(|_| rx.recv().ok());
    thread.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_win_v_once_and_leaves_every_other_v_alone() {
        let mut taken = false;
        assert_eq!(on_v(true, false, false, &mut taken), Action::Pass); // typing v
        assert_eq!(on_v(false, false, false, &mut taken), Action::Pass);
        assert_eq!(on_v(true, false, true, &mut taken), Action::Pass); // Ctrl+V
        assert_eq!(on_v(true, true, true, &mut taken), Action::Pass); // Win+Ctrl+V, Win+Shift+V

        assert_eq!(on_v(true, true, false, &mut taken), Action::Open);
        assert_eq!(on_v(true, true, false, &mut taken), Action::Swallow); // held down
        assert_eq!(on_v(false, false, false, &mut taken), Action::Swallow); // released after Win
        assert_eq!(on_v(true, false, false, &mut taken), Action::Pass);
    }
}
