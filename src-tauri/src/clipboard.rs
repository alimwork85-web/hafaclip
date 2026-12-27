use crate::store::HistoryStore;
use crate::types::{HistoryItem, ItemData};
use image::{DynamicImage, GenericImageView, ImageBuffer, ImageFormat, Rgba};
use sha1::{Digest, Sha1};
use std::collections::HashSet;
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, GlobalFree, HANDLE, HGLOBAL, HWND};
#[cfg(windows)]
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardOwner,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
#[cfg(windows)]
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
#[cfg(windows)]
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_V,
};
#[cfg(windows)]
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
};
#[cfg(windows)]
use windows::core::HSTRING;

#[cfg(windows)]
struct ClipboardFormats {
    exclude_monitor: u32,
    viewer_ignore: u32,
    can_include: u32,
    png: u32,
    html: u32,
    rtf: u32,
}

#[cfg(windows)]
fn formats() -> &'static ClipboardFormats {
    static FORMATS: OnceLock<ClipboardFormats> = OnceLock::new();
    FORMATS.get_or_init(|| unsafe {
        ClipboardFormats {
            exclude_monitor: RegisterClipboardFormatW(&HSTRING::from(
                "ExcludeClipboardContentFromMonitorProcessing",
            )),
            viewer_ignore: RegisterClipboardFormatW(&HSTRING::from("Clipboard Viewer Ignore")),
            can_include: RegisterClipboardFormatW(&HSTRING::from("CanIncludeInClipboardHistory")),
            png: RegisterClipboardFormatW(&HSTRING::from("PNG")),
            html: RegisterClipboardFormatW(&HSTRING::from("HTML Format")),
            rtf: RegisterClipboardFormatW(&HSTRING::from("Rich Text Format")),
        }
    })
}

#[cfg(windows)]
struct ClipboardGuard;

#[cfg(windows)]
impl ClipboardGuard {
    fn open() -> Option<Self> {
        unsafe { OpenClipboard(None).ok().map(|()| Self) }
    }
}

#[cfg(windows)]
impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

#[cfg(windows)]
struct GlobalLockGuard(HGLOBAL);

#[cfg(windows)]
impl GlobalLockGuard {
    unsafe fn lock(h: HGLOBAL) -> Option<(Self, *const u8, usize)> {
        if h.is_invalid() {
            return None;
        }
        let ptr = unsafe { GlobalLock(h) };
        if ptr.is_null() {
            return None;
        }
        let size = unsafe { GlobalSize(h) };
        Some((Self(h), ptr as *const u8, size))
    }
}

#[cfg(windows)]
impl Drop for GlobalLockGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = GlobalUnlock(self.0);
        }
    }
}

#[cfg(windows)]
struct OwnedHandle(HANDLE);

#[cfg(windows)]
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Lower-case executable name ("chrome.exe") that put content on the clipboard, or `None`.
#[cfg(windows)]
pub fn source_app() -> Option<String> {
    unsafe {
        let hwnd = GetClipboardOwner()
            .ok()
            .filter(|h| !h.is_invalid())
            .or_else(|| {
                let fg = GetForegroundWindow();
                (!fg.is_invalid()).then_some(fg)
            })?;
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let _guard = OwnedHandle(handle);
        let mut buf = vec![0u16; 520];
        let mut size = buf.len() as u32;
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .ok()?;
        let full = String::from_utf16_lossy(&buf[..size as usize]);
        full.rsplit('\\')
            .next()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase())
    }
}

#[cfg(not(windows))]
pub fn source_app() -> Option<String> {
    None
}

/// True when password managers marked the copy sensitive. `None` when the clipboard is busy.
#[cfg(windows)]
fn is_sensitive() -> Option<bool> {
    let f = formats();
    unsafe {
        if IsClipboardFormatAvailable(f.exclude_monitor).is_ok()
            || IsClipboardFormatAvailable(f.viewer_ignore).is_ok()
        {
            return Some(true);
        }
        if IsClipboardFormatAvailable(f.can_include).is_err() {
            return Some(false);
        }
        let _clip = ClipboardGuard::open()?;
        let Ok(handle) = GetClipboardData(f.can_include) else {
            return Some(false);
        };
        let hglobal = HGLOBAL(handle.0);
        let Some((_lock, ptr, size)) = GlobalLockGuard::lock(hglobal) else {
            return Some(false);
        };
        if size < 4 {
            return Some(false);
        }
        let val = u32::from_le_bytes(*(ptr as *const [u8; 4]));
        Some(val == 0)
    }
}

/// Reads all copied file paths from `CF_HDROP`. `None` when the clipboard is busy.
#[cfg(windows)]
fn read_file_paths() -> Option<Vec<String>> {
    unsafe {
        let _clip = ClipboardGuard::open()?;
        let Ok(handle) = GetClipboardData(CF_HDROP.0 as u32) else {
            return Some(Vec::new());
        };
        let hdrop = HDROP(handle.0);
        let count = DragQueryFileW(hdrop, u32::MAX, None);
        let mut paths = Vec::with_capacity(count as usize);
        for i in 0..count {
            let len = DragQueryFileW(hdrop, i, None) as usize;
            let mut buf = vec![0u16; len + 1];
            DragQueryFileW(hdrop, i, Some(&mut buf));
            paths.push(String::from_utf16_lossy(&buf[..len]));
        }
        Some(paths)
    }
}

/// Reads `CF_UNICODETEXT` from the clipboard. `None` when clipboard is busy, `Some(None)` if unavailable.
#[cfg(windows)]
fn read_unicode_text() -> Option<Option<String>> {
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_err() {
            return Some(None);
        }
        let _clip = ClipboardGuard::open()?;
        let Ok(handle) = GetClipboardData(CF_UNICODETEXT.0 as u32) else {
            return Some(None);
        };
        let Some((_lock, ptr, size)) = GlobalLockGuard::lock(HGLOBAL(handle.0)) else {
            return Some(None);
        };
        let u16_count = size / 2;
        if u16_count == 0 {
            return Some(None);
        }
        let slice = std::slice::from_raw_parts(ptr as *const u16, u16_count);
        let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        Some(Some(String::from_utf16_lossy(&slice[..end])))
    }
}

#[cfg(windows)]
fn read_clipboard_bytes(format: u32) -> Option<Option<Vec<u8>>> {
    unsafe {
        if IsClipboardFormatAvailable(format).is_err() {
            return Some(None);
        }
        let _clip = ClipboardGuard::open()?;
        let Ok(handle) = GetClipboardData(format) else {
            return Some(None);
        };
        let Some((_lock, ptr, size)) = GlobalLockGuard::lock(HGLOBAL(handle.0)) else {
            return Some(None);
        };
        if size == 0 {
            return Some(None);
        }
        Some(Some(std::slice::from_raw_parts(ptr, size).to_vec()))
    }
}

/// Converts raw Windows DIB / DIBv5 bytes into PNG bytes and `(width, height)`.
pub fn dib_to_png(dib: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    if dib.len() < 40 {
        return None;
    }
    let header_size = u32::from_le_bytes(dib[0..4].try_into().ok()?) as usize;
    if header_size < 40 || dib.len() < header_size {
        return None;
    }
    let width_i = i32::from_le_bytes(dib[4..8].try_into().ok()?);
    let height_i = i32::from_le_bytes(dib[8..12].try_into().ok()?);
    if width_i <= 0 || height_i == 0 {
        return None;
    }
    let width = width_i as u32;
    let top_down = height_i < 0;
    let height = height_i.unsigned_abs();
    let bpp = u16::from_le_bytes(dib[14..16].try_into().ok()?);
    let compression = u32::from_le_bytes(dib[16..20].try_into().ok()?);
    let clr_used = u32::from_le_bytes(dib[32..36].try_into().ok()?) as usize;

    // BI_RGB = 0, BI_BITFIELDS = 3
    if compression != 0 && compression != 3 {
        return None;
    }
    if bpp != 24 && bpp != 32 {
        return None;
    }

    let extra_masks = if compression == 3 && header_size == 40 { 12 } else { 0 };
    let palette_bytes = if bpp <= 8 {
        (if clr_used == 0 { 1usize << bpp } else { clr_used }) * 4
    } else if header_size == 40 {
        clr_used * 4
    } else {
        0
    };
    let pixel_offset = header_size + extra_masks + palette_bytes;
    let row_bytes = (width as usize) * (bpp as usize / 8);
    let stride = (row_bytes + 3) & !3;
    let needed = pixel_offset.checked_add(stride.checked_mul(height as usize)?)?;
    if dib.len() < needed {
        return None;
    }

    let (r_mask, g_mask, b_mask, a_mask) = if compression == 3 && dib.len() >= 52 {
        let rm = u32::from_le_bytes(dib[40..44].try_into().ok()?);
        let gm = u32::from_le_bytes(dib[44..48].try_into().ok()?);
        let bm = u32::from_le_bytes(dib[48..52].try_into().ok()?);
        let am = if header_size >= 56 && dib.len() >= 56 {
            u32::from_le_bytes(dib[52..56].try_into().ok()?)
        } else {
            0
        };
        (rm, gm, bm, am)
    } else {
        (0x00FF_0000u32, 0x0000_FF00u32, 0x0000_00FFu32, 0xFF00_0000u32)
    };

    let extract_channel = |px: u32, mask: u32| -> u8 {
        if mask == 0 {
            return 0;
        }
        let shift = mask.trailing_zeros();
        let bits = (mask >> shift).count_ones();
        if bits == 0 {
            return 0;
        }
        let val = (px & mask) >> shift;
        if bits >= 8 {
            (val >> (bits - 8)) as u8
        } else {
            ((val * 255) / ((1u32 << bits) - 1)) as u8
        }
    };

    let pixels = &dib[pixel_offset..];
    let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(width, height);
    let mut any_nonzero_alpha = false;
    if bpp == 32 && compression == 0 {
        for y in 0..height {
            let src_y = if top_down { y } else { height - 1 - y };
            let row = &pixels[src_y as usize * stride..];
            for x in 0..width {
                if row[x as usize * 4 + 3] != 0 {
                    any_nonzero_alpha = true;
                    break;
                }
            }
            if any_nonzero_alpha {
                break;
            }
        }
    }

    for y in 0..height {
        let src_y = if top_down { y } else { height - 1 - y };
        let row = &pixels[src_y as usize * stride..];
        for x in 0..width {
            let off = x as usize * (bpp as usize / 8);
            let (r, g, b, a) = if bpp == 24 {
                (row[off + 2], row[off + 1], row[off], 255)
            } else if compression == 3 {
                let raw = u32::from_le_bytes(row[off..off + 4].try_into().ok()?);
                let alpha = if a_mask != 0 {
                    extract_channel(raw, a_mask)
                } else {
                    255
                };
                (
                    extract_channel(raw, r_mask),
                    extract_channel(raw, g_mask),
                    extract_channel(raw, b_mask),
                    alpha,
                )
            } else {
                let a = if any_nonzero_alpha { row[off + 3] } else { 255 };
                (row[off + 2], row[off + 1], row[off], a)
            };
            img.put_pixel(x, y, Rgba([r, g, b, a]));
        }
    }

    let mut png = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .ok()?;
    Some((png, width, height))
}

/// Encodes PNG bytes as a 32bpp bottom-up Windows `CF_DIB`.
pub fn png_to_dib(png: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(png).map_err(|e| format!("Invalid image: {e}"))?;
    let (w, h) = img.dimensions();
    let rgba = img.to_rgba8();
    let mut dib = Vec::with_capacity(40 + (w as usize) * (h as usize) * 4);
    dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
    dib.extend_from_slice(&(w as i32).to_le_bytes());
    dib.extend_from_slice(&(h as i32).to_le_bytes()); // positive => bottom-up
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    dib.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    dib.extend_from_slice(&(w * h * 4).to_le_bytes());
    dib.extend_from_slice(&[0u8; 16]); // XPels, YPels, ClrUsed, ClrImportant

    for y in (0..h).rev() {
        for x in 0..w {
            let [r, g, b, a] = rgba.get_pixel(x, y).0;
            dib.extend_from_slice(&[b, g, r, a]);
        }
    }
    Ok(dib)
}

const SELF_APPS: &[&str] = &["hafaclip.exe", "msedgewebview2.exe"];

fn normalize_source_app(app: Option<String>) -> Option<String> {
    app.filter(|a| !SELF_APPS.iter().any(|s| a.eq_ignore_ascii_case(s)))
}

#[derive(Clone)]
pub struct CapturePolicy {
    pub capture_text: bool,
    pub capture_images: bool,
    pub capture_files: bool,
    pub ignored_apps: HashSet<String>,
}

pub enum ReadOutcome {
    Busy,
    EmptyOrIgnored,
    Item(HistoryItem),
}

/// Reads the current Windows clipboard according to `policy`.
#[cfg(windows)]
pub fn read_clipboard(images_dir: &Path, policy: &CapturePolicy) -> ReadOutcome {
    unchanged(images_dir, || unsafe { GetClipboardSequenceNumber() }, || read_once(images_dir, policy))
}

/// The clipboard is opened more than once for one read. If it changed in between, the content may not be
/// what the "sensitive" mark and the program's name were read for, so it is dropped and read again.
fn unchanged(images_dir: &Path, seq: impl Fn() -> u32, read: impl FnOnce() -> ReadOutcome) -> ReadOutcome {
    let before = seq();
    let outcome = read();
    if seq() == before {
        return outcome;
    }
    if let ReadOutcome::Item(HistoryItem { data: ItemData::Image { image, .. }, .. }) = &outcome {
        let _ = fs::remove_file(images_dir.join(image));
    }
    ReadOutcome::Busy
}

#[cfg(windows)]
fn read_once(images_dir: &Path, policy: &CapturePolicy) -> ReadOutcome {
    let app = source_app();
    let Some(sensitive) = is_sensitive() else {
        return ReadOutcome::Busy;
    };
    if sensitive
        || app
            .as_deref()
            .is_some_and(|a| policy.ignored_apps.contains(a))
    {
        return ReadOutcome::EmptyOrIgnored;
    }
    let app = normalize_source_app(app);

    let id = Uuid::new_v4().to_string();
    let created_at = now_ms();

    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() {
            let Some(files) = read_file_paths() else {
                return ReadOutcome::Busy;
            };
            if !files.is_empty() {
                if !policy.capture_files {
                    return ReadOutcome::EmptyOrIgnored;
                }
                return ReadOutcome::Item(HistoryItem {
                    id,
                    created_at,
                    pinned: false,
                    slot: None,
                    app,
                    tag: None,
                    data: ItemData::Files { files },
                });
            }
        }
    }

    // Text wins over the picture Office apps also put on the clipboard.
    let Some(maybe_text) = read_unicode_text() else {
        return ReadOutcome::Busy;
    };
    if let Some(text) = maybe_text {
        if !text.trim().is_empty() {
            if !policy.capture_text {
                return ReadOutcome::EmptyOrIgnored;
            }
            // The formatting the app put beside the text, so a paste keeps fonts, colours, links and tables.
            let f = formats();
            let html = match read_clipboard_bytes(f.html) {
                None => return ReadOutcome::Busy,
                Some(bytes) => bytes.and_then(|b| rich_html(&b)),
            };
            let rtf = match read_clipboard_bytes(f.rtf) {
                None => return ReadOutcome::Busy,
                Some(bytes) => bytes.and_then(|b| rich_rtf(&b)),
            };
            return ReadOutcome::Item(HistoryItem {
                id,
                created_at,
                pinned: false,
                slot: None,
                app,
                tag: None,
                data: ItemData::Text { text, html, rtf },
            });
        }
    }

    if policy.capture_images {
        let f = formats();
        let png_bytes = match read_clipboard_bytes(f.png) {
            None => return ReadOutcome::Busy,
            Some(Some(bytes)) => image::load_from_memory(&bytes).ok().map(|img| {
                let (w, h) = img.dimensions();
                (bytes, w, h)
            }),
            Some(None) => match read_clipboard_bytes(CF_DIBV5.0 as u32) {
                None => return ReadOutcome::Busy,
                Some(Some(dib)) => dib_to_png(&dib),
                Some(None) => match read_clipboard_bytes(CF_DIB.0 as u32) {
                    None => return ReadOutcome::Busy,
                    Some(Some(dib)) => dib_to_png(&dib),
                    Some(None) => None,
                },
            },
        };

        if let Some((png, width, height)) = png_bytes {
            let file = format!("{id}.png");
            if fs::write(images_dir.join(&file), &png).is_err() {
                return ReadOutcome::EmptyOrIgnored;
            }
            let hash = format!("{:x}", Sha1::digest(&png));
            return ReadOutcome::Item(HistoryItem {
                id,
                created_at,
                pinned: false,
                slot: None,
                app,
                tag: None,
                data: ItemData::Image {
                    image: file,
                    width,
                    height,
                    hash,
                    ocr_text: None,
                },
            });
        }
    }

    ReadOutcome::EmptyOrIgnored
}

#[cfg(not(windows))]
pub fn read_clipboard(_images_dir: &Path, _policy: &CapturePolicy) -> ReadOutcome {
    ReadOutcome::EmptyOrIgnored
}

#[cfg(windows)]
unsafe fn alloc_hglobal(bytes: &[u8]) -> Result<HGLOBAL, String> {
    let hmem = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) }
        .map_err(|_| "Out of memory".to_string())?;
    let ptr = unsafe { GlobalLock(hmem) };
    if ptr.is_null() {
        unsafe {
            let _ = GlobalFree(Some(hmem));
        }
        return Err("Out of memory".into());
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
        let _ = GlobalUnlock(hmem);
    }
    Ok(hmem)
}

#[cfg(windows)]
fn set_clipboard_entries(entries: Vec<(u32, Vec<u8>)>, fail_msg: &str) -> Result<(), String> {
    let mut handles = Vec::with_capacity(entries.len());
    for (fmt, bytes) in entries {
        match unsafe { alloc_hglobal(&bytes) } {
            Ok(h) => handles.push((fmt, h)),
            Err(e) => {
                for (_, prev) in handles {
                    unsafe {
                        let _ = GlobalFree(Some(prev));
                    }
                }
                return Err(e);
            }
        }
    }

    let Some(_clip) = ClipboardGuard::open() else {
        for (_, h) in handles {
            unsafe {
                let _ = GlobalFree(Some(h));
            }
        }
        return Err("Clipboard is busy, try again".into());
    };

    unsafe {
        let _ = EmptyClipboard();
        for (i, (fmt, h)) in handles.iter().enumerate() {
            if SetClipboardData(*fmt, Some(HANDLE(h.0))).is_err() {
                for (_, rem) in &handles[i..] {
                    let _ = GlobalFree(Some(*rem));
                }
                return Err(fail_msg.into());
            }
        }
    }
    Ok(())
}

/// Writes UTF-16 text directly onto the Windows clipboard.
#[cfg(windows)]
pub fn write_text(text: &str) -> Result<(), String> {
    let mut bytes = Vec::with_capacity((text.len() + 1) * 2);
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes.extend_from_slice(&[0, 0]);
    set_clipboard_entries(
        vec![(CF_UNICODETEXT.0 as u32, bytes)],
        "Clipboard is busy, try again",
    )
}

#[cfg(not(windows))]
pub fn write_text(_text: &str) -> Result<(), String> {
    Ok(())
}

/// The most of one rich format kept with a copy; a bigger one is left out and the plain text is kept.
pub const RICH_LIMIT: usize = 256 * 1024;

fn without_trailing_nuls(bytes: &[u8]) -> &[u8] {
    let end = bytes.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    &bytes[..end]
}

/// Keeps a clipboard "HTML Format" block as it came (its header's offsets stay true), if it is whole and small enough.
pub fn rich_html(bytes: &[u8]) -> Option<String> {
    let bytes = without_trailing_nuls(bytes);
    if bytes.is_empty() || bytes.len() > RICH_LIMIT {
        return None;
    }
    let html = std::str::from_utf8(bytes).ok()?;
    (html.starts_with("Version:") && html.contains("StartFragment:")).then(|| html.to_string())
}

/// Keeps a clipboard "Rich Text Format" block, if it is one and small enough.
pub fn rich_rtf(bytes: &[u8]) -> Option<String> {
    let bytes = without_trailing_nuls(bytes);
    if bytes.is_empty() || bytes.len() > RICH_LIMIT {
        return None;
    }
    let rtf = std::str::from_utf8(bytes).ok()?;
    rtf.starts_with("{\\rtf").then(|| rtf.to_string())
}

/// Writes text with the formatting it was copied with: RTF and HTML first, then the plain text,
/// so an app that reads formatting gets it and any other app gets the text.
#[cfg(windows)]
pub fn write_formatted_text(text: &str, html: Option<&str>, rtf: Option<&str>) -> Result<(), String> {
    if html.is_none() && rtf.is_none() {
        return write_text(text);
    }
    let f = formats();
    let mut entries = Vec::with_capacity(3);
    if let Some(rtf) = rtf {
        let mut bytes = rtf.as_bytes().to_vec();
        bytes.push(0);
        entries.push((f.rtf, bytes));
    }
    if let Some(html) = html {
        let mut bytes = html.as_bytes().to_vec();
        bytes.push(0);
        entries.push((f.html, bytes));
    }
    let mut bytes = Vec::with_capacity((text.len() + 1) * 2);
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes.extend_from_slice(&[0, 0]);
    entries.push((CF_UNICODETEXT.0 as u32, bytes));
    set_clipboard_entries(entries, "Clipboard is busy, try again")
}

#[cfg(not(windows))]
pub fn write_formatted_text(_text: &str, _html: Option<&str>, _rtf: Option<&str>) -> Result<(), String> {
    Ok(())
}

/// Writes a `CF_HDROP` file list onto the Windows clipboard.
#[cfg(windows)]
pub fn write_file_list(paths: &[String]) -> Result<(), String> {
    let mut bytes = vec![0u8; 20]; // DROPFILES
    bytes[0..4].copy_from_slice(&20u32.to_le_bytes()); // pFiles
    bytes[16..20].copy_from_slice(&1u32.to_le_bytes()); // fWide = 1
    for p in paths {
        for unit in p.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes.extend_from_slice(&[0, 0]);
    }
    bytes.extend_from_slice(&[0, 0]);
    set_clipboard_entries(
        vec![(CF_HDROP.0 as u32, bytes)],
        "Could not write files to the clipboard",
    )
}

#[cfg(not(windows))]
pub fn write_file_list(_paths: &[String]) -> Result<(), String> {
    Ok(())
}

/// Writes an image onto the Windows clipboard as both registered `PNG` and `CF_DIB`.
#[cfg(windows)]
pub fn write_image_png(png: &[u8]) -> Result<(), String> {
    let dib = png_to_dib(png)?;
    let png_fmt = formats().png;
    set_clipboard_entries(
        vec![(png_fmt, png.to_vec()), (CF_DIB.0 as u32, dib)],
        "Clipboard is busy, try again",
    )
}

/// Writes a history item back to the clipboard.
pub fn write_item(item: &HistoryItem, images_dir: &Path) -> Result<(), String> {
    match &item.data {
        ItemData::Text { text, html, rtf } => write_formatted_text(text, html.as_deref(), rtf.as_deref()),
        ItemData::Image { image, .. } => {
            let png = fs::read(images_dir.join(image))
                .map_err(|_| "These files no longer exist".to_string())?;
            #[cfg(windows)]
            {
                write_image_png(&png)
            }
            #[cfg(not(windows))]
            {
                let _ = png;
                Ok(())
            }
        }
        ItemData::Files { files } => {
            let existing: Vec<String> = files
                .iter()
                .filter(|f| Path::new(f).exists())
                .cloned()
                .collect();
            if existing.is_empty() {
                return Err("These files no longer exist".into());
            }
            write_file_list(&existing)
        }
        ItemData::Group { parts, .. } => {
            let mut paths = Vec::new();
            for p in parts {
                match &p.data {
                    ItemData::Files { files } => paths.extend(files.iter().cloned()),
                    ItemData::Image { image, .. } => {
                        paths.push(images_dir.join(image).to_string_lossy().into_owned())
                    }
                    _ => {}
                }
            }
            if paths.is_empty() {
                let text = parts
                    .iter()
                    .filter_map(|p| match &p.data {
                        ItemData::Text { text, .. } => Some(text.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                write_text(&text)
            } else {
                let existing: Vec<String> = paths
                    .into_iter()
                    .filter(|f| Path::new(f).exists())
                    .collect();
                if existing.is_empty() {
                    return Err("These files no longer exist".into());
                }
                write_file_list(&existing)
            }
        }
    }
}

/// The window in front, when it is one to paste into. The taskbar, the hidden-icons flyout and our own
/// windows take the front when the tray icon is clicked, and must not replace the user's program.
#[cfg(windows)]
pub fn foreground_paste_target() -> Option<isize> {
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if hwnd.0.is_null() || pid == std::process::id() {
            return None;
        }
        let mut buf = [0u16; 64];
        let len = GetClassNameW(hwnd, &mut buf).max(0) as usize;
        (!is_tray_window_class(&String::from_utf16_lossy(&buf[..len]))).then_some(hwnd.0 as isize)
    }
}

#[cfg(not(windows))]
pub fn foreground_paste_target() -> Option<isize> {
    None
}

fn is_tray_window_class(class: &str) -> bool {
    matches!(
        class,
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForXamlIslands"
            | "TopLevelWindowForOverflowXamlIsland"
    )
}

#[cfg(windows)]
fn send_key(vk: VIRTUAL_KEY, up: bool) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

/// Sends a synthetic keystroke so Windows lets this process take focus without opening menus.
#[cfg(windows)]
pub fn allow_focus() {
    // A code no key has: a real one can mean something while Win is held (Win+F24 takes a screenshot).
    const NO_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
    send_key(NO_KEY, false);
    send_key(NO_KEY, true);
}

#[cfg(not(windows))]
pub fn allow_focus() {}

/// Returns focus to `hwnd` and sends `Ctrl+V` after a short delay.
#[cfg(windows)]
pub fn paste_into(hwnd: isize) {
    if std::env::var_os("HAFACLIP_NO_PASTE").is_some() {
        return;
    }
    if hwnd != 0 {
        allow_focus();
        unsafe {
            let _ = SetForegroundWindow(HWND(hwnd as *mut _));
        }
    }
    std::thread::sleep(Duration::from_millis(80));
    unsafe {
        if (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 {
            send_key(VK_MENU, true);
        }
    }
    send_key(VK_CONTROL, false);
    send_key(VK_V, false);
    send_key(VK_V, true);
    send_key(VK_CONTROL, true);
}

#[cfg(not(windows))]
pub fn paste_into(_hwnd: isize) {}

pub struct ClipboardWatcher {
    last_seq: Arc<AtomicU32>,
    paused: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
}

impl ClipboardWatcher {
    pub fn start<F, P>(store: Arc<HistoryStore>, get_policy: P, on_item: F) -> Self
    where
        F: Fn(HistoryItem) + Send + Sync + 'static,
        P: Fn() -> CapturePolicy + Send + Sync + 'static,
    {
        #[cfg(windows)]
        let initial_seq = unsafe { GetClipboardSequenceNumber() };
        #[cfg(not(windows))]
        let initial_seq = 0u32;

        let last_seq = Arc::new(AtomicU32::new(initial_seq));
        let paused = Arc::new(AtomicBool::new(false));
        let stopped = Arc::new(AtomicBool::new(false));

        let seq_ref = Arc::clone(&last_seq);
        let paused_ref = Arc::clone(&paused);
        let stopped_ref = Arc::clone(&stopped);

        std::thread::Builder::new()
            .name("hafaclip-clipboard-watcher".into())
            .spawn(move || {
                while !stopped_ref.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(250));
                    if stopped_ref.load(Ordering::Relaxed) {
                        break;
                    }
                    #[cfg(windows)]
                    let seq = unsafe { GetClipboardSequenceNumber() };
                    #[cfg(not(windows))]
                    let seq = 0u32;

                    if seq == seq_ref.load(Ordering::Relaxed) {
                        continue;
                    }
                    if paused_ref.load(Ordering::Relaxed) {
                        seq_ref.store(seq, Ordering::Relaxed);
                        continue;
                    }

                    let policy = get_policy();
                    let images_dir = store.images_dir();
                    match read_clipboard(&images_dir, &policy) {
                        ReadOutcome::Busy => continue,
                        ReadOutcome::EmptyOrIgnored => {
                            seq_ref.store(seq, Ordering::Relaxed);
                        }
                        ReadOutcome::Item(item) => {
                            seq_ref.store(seq, Ordering::Relaxed);
                            on_item(item);
                        }
                    }
                }
            })
            .expect("failed to spawn clipboard watcher");

        Self {
            last_seq,
            paused,
            stopped,
        }
    }

    pub fn skip_current(&self) {
        #[cfg(windows)]
        let seq = unsafe { GetClipboardSequenceNumber() };
        #[cfg(not(windows))]
        let seq = 0u32;
        self.last_seq.store(seq, Ordering::Relaxed);
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatting_is_kept_only_when_whole_and_small_enough() {
        let html = "Version:0.9\r\nStartHTML:0000000097\r\nEndHTML:0000000170\r\nStartFragment:0000000131\r\nEndFragment:0000000134\r\n<html><body><!--StartFragment--><b>hi</b><!--EndFragment--></body></html>";
        let mut with_nul = html.as_bytes().to_vec();
        with_nul.extend_from_slice(&[0, 0]);
        assert_eq!(rich_html(&with_nul).as_deref(), Some(html));
        assert_eq!(rich_html(b"<b>no header</b>"), None);
        assert_eq!(rich_html(&[0xff, 0xfe, 0]), None);
        let big = format!("Version:0.9\r\nStartFragment:1\r\n{}", "x".repeat(RICH_LIMIT));
        assert_eq!(rich_html(big.as_bytes()), None);

        assert_eq!(rich_rtf(b"{\\rtf1\\ansi hi}\0").as_deref(), Some("{\\rtf1\\ansi hi}"));
        assert_eq!(rich_rtf(b"plain"), None);
        assert_eq!(rich_rtf(b""), None);
    }

    #[test]
    fn the_tray_is_never_a_paste_target() {
        // The last one is Windows 11's hidden-icons flyout, seen in front on a clean machine.
        for class in ["Shell_TrayWnd", "NotifyIconOverflowWindow", "TopLevelWindowForOverflowXamlIsland"] {
            assert!(is_tray_window_class(class), "{class}");
        }
        assert!(!is_tray_window_class("Notepad"));
        assert!(!is_tray_window_class("CabinetWClass"));
    }

    #[test]
    fn dib_to_png_handles_32bit_bottom_up_and_24bit_stride() {
        // 3x2 24bpp bottom-up BGR image (row stride = ((3*3 + 3) & !3) = 12 bytes)
        let mut dib = vec![0u8; 40 + 24];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&3i32.to_le_bytes());
        dib[8..12].copy_from_slice(&2i32.to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&24u16.to_le_bytes());
        // Bottom row (y=1): blue pixel at (0,1)
        dib[40..43].copy_from_slice(&[255, 0, 0]);
        // Top row (y=0): red pixel at (0,0)
        dib[52..55].copy_from_slice(&[0, 0, 255]);

        let (png, w, h) = dib_to_png(&dib).unwrap();
        assert_eq!((w, h), (3, 2));
        let decoded = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(decoded.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(decoded.get_pixel(0, 1).0, [0, 0, 255, 255]);

        // Round-trip png -> dib -> png
        let dib2 = png_to_dib(&png).unwrap();
        let (_png2, w2, h2) = dib_to_png(&dib2).unwrap();
        assert_eq!((w2, h2), (3, 2));
    }

    #[test]
    fn normalize_source_app_strips_self_apps() {
        assert_eq!(normalize_source_app(Some("hafaclip.exe".into())), None);
        assert_eq!(normalize_source_app(Some("msedgewebview2.exe".into())), None);
        assert_eq!(normalize_source_app(Some("HafaClip.exe".into())), None);
        assert_eq!(
            normalize_source_app(Some("chrome.exe".into())).as_deref(),
            Some("chrome.exe")
        );
        assert_eq!(normalize_source_app(None), None);
    }

    #[test]
    fn a_clipboard_that_changes_while_read_is_read_again() {
        let dir = std::env::temp_dir().join(format!("hafaclip-clip-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let read = |changes: bool| {
            let seq = std::cell::Cell::new(7);
            unchanged(&dir, || seq.get(), || {
                fs::write(dir.join("a.png"), b"png").unwrap();
                seq.set(if changes { 8 } else { 7 });
                let data = ItemData::Image { image: "a.png".into(), width: 1, height: 1, hash: "a".into(), ocr_text: None };
                ReadOutcome::Item(HistoryItem { id: "a".into(), created_at: 1, pinned: false, slot: None, app: None, tag: None, data })
            })
        };
        let steady = matches!(read(false), ReadOutcome::Item(_)) && dir.join("a.png").exists();
        let changed = matches!(read(true), ReadOutcome::Busy);
        let left = dir.join("a.png").exists();
        let _ = fs::remove_dir_all(&dir);
        assert!(steady && changed && !left, "{steady} {changed} {left}");
    }
}
