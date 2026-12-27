use crate::image_meta::{is_cleanable, strip_metadata};
use crate::pdf::build_images_pdf;
use crate::types::{HistoryItem, ItemData};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, ImageBuffer};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub fn temp_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("temp")
}

pub fn clean_temp(data_dir: &Path) {
    let dir = temp_dir(data_dir);
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
}

fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect()
}

fn format_local_stamp(created_at_ms: i64) -> String {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
        use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

        let secs_since_1601 = (created_at_ms / 1000).saturating_add(11_644_473_600);
        let ticks = (secs_since_1601.max(0) as u64).saturating_mul(10_000_000);
        let ft = FILETIME {
            dwLowDateTime: (ticks & 0xFFFF_FFFF) as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        let mut utc_st = SYSTEMTIME::default();
        let mut st = SYSTEMTIME::default();
        unsafe {
            if FileTimeToSystemTime(&ft, &mut utc_st).is_ok()
                && SystemTimeToTzSpecificLocalTime(None, &utc_st, &mut st).is_ok()
            {
                return format!(
                    "{:04}-{:02}-{:02} {:02}-{:02}-{:02}",
                    st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
                );
            }
        }
    }
    format!("{}", created_at_ms / 1000)
}

fn image_copy_name(data_dir: &Path, created_at_ms: i64, ext: &str) -> PathBuf {
    let dir = temp_dir(data_dir);
    let _ = fs::create_dir_all(&dir);
    dir.join(format!(
        "Clipboard image {}.{ext}",
        format_local_stamp(created_at_ms)
    ))
}

pub fn group_images(item: &HistoryItem, images_dir: &Path) -> Vec<PathBuf> {
    let ItemData::Group { parts, .. } = &item.data else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for p in parts {
        match &p.data {
            ItemData::Image { image, .. } => {
                let path = images_dir.join(image);
                if path.exists() {
                    out.push(path);
                }
            }
            ItemData::Files { files } => {
                for f in files {
                    if is_cleanable(f) {
                        let path = PathBuf::from(f);
                        if path.exists() {
                            out.push(path);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn to_jpeg_bytes(png_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(png_bytes).map_err(|e| format!("Invalid image: {e}"))?;
    let (w, h) = img.dimensions();
    let rgba = img.to_rgba8();
    let mut rgb_img: ImageBuffer<image::Rgb<u8>, Vec<u8>> = ImageBuffer::new(w, h);
    for (x, y, px) in rgba.enumerate_pixels() {
        let [r, g, b, a] = px.0;
        let out = if a == 255 {
            [r, g, b]
        } else {
            let alpha = a as u16;
            let inv = 255 - alpha;
            [
                ((r as u16 * alpha + 255 * inv) / 255) as u8,
                ((g as u16 * alpha + 255 * inv) / 255) as u8,
                ((b as u16 * alpha + 255 * inv) / 255) as u8,
            ]
        };
        rgb_img.put_pixel(x, y, image::Rgb(out));
    }
    let mut out = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut out, 85);
    encoder
        .encode_image(&DynamicImage::ImageRgb8(rgb_img))
        .map_err(|e| format!("JPEG encode failed: {e}"))?;
    Ok(out)
}

/// Converts an image/files/group item into temporary files for pasting (`png`, `jpg`, `clean`, `pdf`).
pub fn converted_files(
    item: &HistoryItem,
    mode: &str,
    data_dir: &Path,
) -> Result<Vec<String>, String> {
    let images_dir = data_dir.join("images");
    match (&item.data, mode) {
        (ItemData::Group { name, .. }, "pdf") => {
            let files = group_images(item, &images_dir);
            if files.is_empty() {
                return Err("These files no longer exist".into());
            }
            let pdf = build_images_pdf(&files)?;
            let dir = temp_dir(data_dir);
            let _ = fs::create_dir_all(&dir);
            let stem = sanitize_filename(name.as_deref().unwrap_or("Images"));
            let dest = dir.join(format!("{stem}.pdf"));
            fs::write(&dest, pdf).map_err(|e| e.to_string())?;
            Ok(vec![dest.to_string_lossy().into_owned()])
        }
        (ItemData::Image { image, .. }, "png" | "jpg") => {
            let src = images_dir.join(image);
            if !src.exists() {
                return Err("These files no longer exist".into());
            }
            let png = fs::read(&src).map_err(|_| "These files no longer exist".to_string())?;
            let dest = image_copy_name(data_dir, item.created_at, mode);
            let bytes = if mode == "png" {
                strip_metadata(&png).unwrap_or(png)
            } else {
                to_jpeg_bytes(&png)?
            };
            fs::write(&dest, bytes).map_err(|e| e.to_string())?;
            Ok(vec![dest.to_string_lossy().into_owned()])
        }
        (ItemData::Files { files }, "clean") => {
            let cleanable: Vec<PathBuf> = files
                .iter()
                .filter(|f| is_cleanable(f))
                .map(PathBuf::from)
                .filter(|p| p.exists())
                .collect();
            if cleanable.is_empty() {
                return Err("These files no longer exist".into());
            }
            let dir = temp_dir(data_dir).join(Uuid::new_v4().to_string());
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let mut out = Vec::with_capacity(cleanable.len());
            for src in cleanable {
                let bytes =
                    fs::read(&src).map_err(|_| "These files no longer exist".to_string())?;
                let fname = src.file_name().unwrap_or_default();
                let dest = dir.join(fname);
                let cleaned = strip_metadata(&bytes).unwrap_or(bytes);
                fs::write(&dest, cleaned).map_err(|e| e.to_string())?;
                out.push(dest.to_string_lossy().into_owned());
            }
            Ok(out)
        }
        _ => Err("Nothing to add".into()),
    }
}

pub enum DragContent {
    Files {
        paths: Vec<String>,
        icon_rgba: (u32, u32, Vec<u8>),
    },
    Text {
        text: String,
    },
}

fn generic_tile_icon() -> (u32, u32, Vec<u8>) {
    let size = 32u32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for _ in 0..(size * size) {
        rgba.extend_from_slice(&[0x7c, 0x8c, 0xff, 0xff]);
    }
    (size, size, rgba)
}

fn image_preview_icon(path: &Path) -> (u32, u32, Vec<u8>) {
    let Ok(bytes) = fs::read(path) else {
        return generic_tile_icon();
    };
    let Ok(img) = image::load_from_memory(&bytes) else {
        return generic_tile_icon();
    };
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return generic_tile_icon();
    }
    let new_h = 64u32;
    let new_w = ((w as f64 / h as f64) * new_h as f64).round().max(1.0) as u32;
    let resized = img.resize_exact(new_w, new_h, FilterType::Triangle).to_rgba8();
    (new_w, new_h, resized.into_raw())
}

fn collect_drag_files(item: &HistoryItem, data_dir: &Path) -> Vec<String> {
    let images_dir = data_dir.join("images");
    match &item.data {
        ItemData::Group { parts, .. } => parts
            .iter()
            .flat_map(|p| collect_drag_files(p, data_dir))
            .collect(),
        ItemData::Files { files } => files
            .iter()
            .filter(|f| Path::new(f).exists())
            .cloned()
            .collect(),
        ItemData::Image { image, .. } => {
            let src = images_dir.join(image);
            if !src.exists() {
                return Vec::new();
            }
            let dest = image_copy_name(data_dir, item.created_at, "png");
            if fs::copy(&src, &dest).is_ok() {
                vec![dest.to_string_lossy().into_owned()]
            } else {
                Vec::new()
            }
        }
        ItemData::Text { .. } => Vec::new(),
    }
}

pub fn build_drag_content(item: &HistoryItem, as_file: bool, data_dir: &Path) -> Option<DragContent> {
    if as_file {
        let text = match &item.data {
            ItemData::Text { text, .. } => Some(text.clone()),
            ItemData::Group { parts, .. }
                if parts
                    .iter()
                    .all(|p| matches!(p.data, ItemData::Text { .. })) =>
            {
                Some(
                    parts
                        .iter()
                        .filter_map(|p| match &p.data {
                            ItemData::Text { text, .. } => Some(text.as_str()),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                        .join("\r\n"),
                )
            }
            _ => None,
        }?;
        if text.is_empty() {
            return None;
        }
        let first_line = text.trim().lines().next().unwrap_or("");
        let words: String = first_line
            .chars()
            .map(|c| match c {
                '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
                _ => c,
            })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(40)
            .collect();
        let group_name = match &item.data {
            ItemData::Group { name: Some(n), .. } => {
                let s = sanitize_filename(n);
                (!s.trim().is_empty()).then_some(s)
            }
            _ => None,
        };
        let title = group_name
            .or_else(|| (!words.trim().is_empty()).then_some(words))
            .unwrap_or_else(|| "Text".into());
        let dir = temp_dir(data_dir).join(Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).ok()?;
        let dest = dir.join(format!("{title}.txt"));
        fs::write(&dest, text).ok()?;
        return Some(DragContent::Files {
            paths: vec![dest.to_string_lossy().into_owned()],
            icon_rgba: generic_tile_icon(),
        });
    }

    match &item.data {
        ItemData::Text { text, .. } => (!text.is_empty()).then_some(DragContent::Text {
            text: text.clone(),
        }),
        ItemData::Image { image, .. } => {
            let paths = collect_drag_files(item, data_dir);
            if paths.is_empty() {
                return None;
            }
            let icon = image_preview_icon(&data_dir.join("images").join(image));
            Some(DragContent::Files {
                paths,
                icon_rgba: icon,
            })
        }
        ItemData::Files { .. } | ItemData::Group { .. } => {
            let paths = collect_drag_files(item, data_dir);
            if paths.is_empty() {
                if let ItemData::Group { parts, .. } = &item.data {
                    if parts
                        .iter()
                        .all(|p| matches!(p.data, ItemData::Text { .. }))
                    {
                        let joined = parts
                            .iter()
                            .filter_map(|p| match &p.data {
                                ItemData::Text { text, .. } => Some(text.as_str()),
                                _ => None,
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        if !joined.is_empty() {
                            return Some(DragContent::Text { text: joined });
                        }
                    }
                }
                return None;
            }
            Some(DragContent::Files {
                paths,
                icon_rgba: generic_tile_icon(),
            })
        }
    }
}

/// Builds a history item for files dropped onto the panel, ignoring HafaClip's own temp drag files.
pub fn item_from_dropped_paths(paths: &[String], data_dir: &Path) -> Option<HistoryItem> {
    let temp = temp_dir(data_dir).to_string_lossy().to_ascii_lowercase();
    let files: Vec<String> = paths
        .iter()
        .filter(|p| {
            !p.is_empty()
                && !p.to_ascii_lowercase().starts_with(&temp)
                && Path::new(p).exists()
        })
        .cloned()
        .collect();
    if files.is_empty() {
        return None;
    }
    let created_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    Some(HistoryItem {
        id: Uuid::new_v4().to_string(),
        created_at,
        pinned: false,
        slot: None,
        app: None,
        tag: None,
        data: ItemData::Files { files },
    })
}

/// Performs a native Win32 OLE drag-out (`DoDragDrop`) on the UI thread.
#[cfg(windows)]
pub fn start_native_drag(content: DragContent) {
    use std::cell::RefCell;
    use windows::Win32::Foundation::{
        DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, DV_E_FORMATETC, E_NOTIMPL,
        HGLOBAL, SIZE, S_OK,
    };
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, IAdviseSink, IDataObject, IDataObject_Impl, IEnumFORMATETC,
        IEnumSTATDATA, CLSCTX_INPROC_SERVER, DATADIR_GET, DVASPECT_CONTENT, FORMATETC,
        STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::{
        DoDragDrop, IDropSource, IDropSource_Impl, ReleaseStgMedium, CF_HDROP, CF_UNICODETEXT,
        DROPEFFECT, DROPEFFECT_COPY,
    };
    use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
    use windows::Win32::UI::Shell::{
        CLSID_DragDropHelper, IDragSourceHelper, SHCreateStdEnumFmtEtc, SHDRAGIMAGE,
    };
    use windows_core::{implement, BOOL, HRESULT, Ref};

    fn clone_hglobal_bytes(bytes: &[u8]) -> windows_core::Result<HGLOBAL> {
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
            let ptr = GlobalLock(h);
            if ptr.is_null() {
                return Err(windows::Win32::Foundation::E_OUTOFMEMORY.into());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr as *mut u8, bytes.len());
            let _ = GlobalUnlock(h);
            Ok(h)
        }
    }

    #[implement(IDropSource)]
    struct DropSource;

    impl IDropSource_Impl for DropSource_Impl {
        fn QueryContinueDrag(
            &self,
            fescapepressed: BOOL,
            grfkeystate: MODIFIERKEYS_FLAGS,
        ) -> HRESULT {
            if fescapepressed.as_bool() {
                DRAGDROP_S_CANCEL
            } else if (grfkeystate.0 & MK_LBUTTON.0) == 0 {
                DRAGDROP_S_DROP
            } else {
                S_OK
            }
        }

        fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> HRESULT {
            DRAGDROP_S_USEDEFAULTCURSORS
        }
    }

    #[implement(IDataObject)]
    struct DragDataObject {
        format: u16,
        payload: Vec<u8>,
        extra: RefCell<Vec<(FORMATETC, STGMEDIUM)>>,
    }

    impl Drop for DragDataObject {
        fn drop(&mut self) {
            for (_, mut med) in self.extra.borrow_mut().drain(..) {
                unsafe {
                    ReleaseStgMedium(&mut med);
                }
            }
        }
    }

    impl DragDataObject {
        fn base_formatetc(&self) -> FORMATETC {
            FORMATETC {
                cfFormat: self.format,
                ptd: std::ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_HGLOBAL.0 as u32,
            }
        }

        fn matches(a: &FORMATETC, b: &FORMATETC) -> bool {
            a.cfFormat == b.cfFormat && (a.tymed & b.tymed) != 0 && a.dwAspect == b.dwAspect
        }
    }

    impl IDataObject_Impl for DragDataObject_Impl {
        fn GetData(&self, pformatetcin: *const FORMATETC) -> windows_core::Result<STGMEDIUM> {
            let req = unsafe { &*pformatetcin };
            let base = self.base_formatetc();
            if DragDataObject::matches(&base, req) {
                let h = clone_hglobal_bytes(&self.payload)?;
                return Ok(STGMEDIUM {
                    tymed: TYMED_HGLOBAL.0 as u32,
                    u: STGMEDIUM_0 { hGlobal: h },
                    pUnkForRelease: std::mem::ManuallyDrop::new(None),
                });
            }
            for (fmt, med) in self.extra.borrow().iter() {
                if DragDataObject::matches(fmt, req) && (med.tymed & TYMED_HGLOBAL.0 as u32) != 0 {
                    unsafe {
                        let h = med.u.hGlobal;
                        let size = windows::Win32::System::Memory::GlobalSize(h);
                        let ptr = GlobalLock(h);
                        if !ptr.is_null() && size > 0 {
                            let bytes = std::slice::from_raw_parts(ptr as *const u8, size);
                            let copy = clone_hglobal_bytes(bytes);
                            let _ = GlobalUnlock(h);
                            if let Ok(h2) = copy {
                                return Ok(STGMEDIUM {
                                    tymed: TYMED_HGLOBAL.0 as u32,
                                    u: STGMEDIUM_0 { hGlobal: h2 },
                                    pUnkForRelease: std::mem::ManuallyDrop::new(None),
                                });
                            }
                        } else if !ptr.is_null() {
                            let _ = GlobalUnlock(h);
                        }
                    }
                }
            }
            Err(DV_E_FORMATETC.into())
        }

        fn GetDataHere(
            &self,
            _pformatetc: *const FORMATETC,
            _pmedium: *mut STGMEDIUM,
        ) -> windows_core::Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn QueryGetData(&self, pformatetc: *const FORMATETC) -> HRESULT {
            let req = unsafe { &*pformatetc };
            if DragDataObject::matches(&self.base_formatetc(), req)
                || self.extra.borrow().iter().any(|(f, _)| DragDataObject::matches(f, req))
            {
                S_OK
            } else {
                DV_E_FORMATETC
            }
        }

        fn GetCanonicalFormatEtc(
            &self,
            _pformatectin: *const FORMATETC,
            pformatetcout: *mut FORMATETC,
        ) -> HRESULT {
            if !pformatetcout.is_null() {
                unsafe { (*pformatetcout).ptd = std::ptr::null_mut() };
            }
            windows::Win32::Foundation::DATA_S_SAMEFORMATETC
        }

        fn SetData(
            &self,
            pformatetc: *const FORMATETC,
            pmedium: *const STGMEDIUM,
            frelease: BOOL,
        ) -> windows_core::Result<()> {
            if !frelease.as_bool() || pformatetc.is_null() || pmedium.is_null() {
                return Err(E_NOTIMPL.into());
            }
            let fmt = unsafe { *pformatetc };
            let med = unsafe { std::ptr::read(pmedium) };
            let mut extra = self.extra.borrow_mut();
            if let Some(pos) = extra.iter().position(|(f, _)| DragDataObject::matches(f, &fmt)) {
                let (_, mut old) = extra.remove(pos);
                unsafe { ReleaseStgMedium(&mut old) };
            }
            extra.push((fmt, med));
            Ok(())
        }

        fn EnumFormatEtc(&self, dwdirection: u32) -> windows_core::Result<IEnumFORMATETC> {
            if dwdirection != DATADIR_GET.0 as u32 {
                return Err(E_NOTIMPL.into());
            }
            let mut fmts = vec![self.base_formatetc()];
            for (f, _) in self.extra.borrow().iter() {
                fmts.push(*f);
            }
            unsafe { SHCreateStdEnumFmtEtc(&fmts) }
        }

        fn DAdvise(
            &self,
            _pformatetc: *const FORMATETC,
            _advf: u32,
            _padvsink: Ref<IAdviseSink>,
        ) -> windows_core::Result<u32> {
            Err(E_NOTIMPL.into())
        }

        fn DUnadvise(&self, _dwconnection: u32) -> windows_core::Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn EnumDAdvise(&self) -> windows_core::Result<IEnumSTATDATA> {
            Err(E_NOTIMPL.into())
        }
    }

    let (format, payload, icon_rgba) = match content {
        DragContent::Files { paths, icon_rgba } => {
            let mut bytes = vec![0u8; 20];
            bytes[0..4].copy_from_slice(&20u32.to_le_bytes());
            bytes[16..20].copy_from_slice(&1u32.to_le_bytes());
            for p in &paths {
                for unit in p.encode_utf16() {
                    bytes.extend_from_slice(&unit.to_le_bytes());
                }
                bytes.extend_from_slice(&[0, 0]);
            }
            bytes.extend_from_slice(&[0, 0]);
            (CF_HDROP.0, bytes, Some(icon_rgba))
        }
        DragContent::Text { text } => {
            let mut bytes = Vec::with_capacity((text.len() + 1) * 2);
            for unit in text.encode_utf16() {
                bytes.extend_from_slice(&unit.to_le_bytes());
            }
            bytes.extend_from_slice(&[0, 0]);
            (CF_UNICODETEXT.0, bytes, None)
        }
    };

    let data_obj: IDataObject = DragDataObject {
        format,
        payload,
        extra: RefCell::new(Vec::new()),
    }
    .into();
    let drop_src: IDropSource = DropSource.into();

    if let Some((w, h, rgba)) = icon_rgba {
        unsafe {
            if let Ok(helper) = CoCreateInstance::<_, IDragSourceHelper>(
                &CLSID_DragDropHelper,
                None,
                CLSCTX_INPROC_SERVER,
            ) {
                if let Ok(hdc) = Some(CreateCompatibleDC(None)).ok_or(()) {
                    let bmi = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: w as i32,
                            biHeight: -(h as i32), // top-down DIB
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB.0,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
                    if let Ok(hbmp) = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                    {
                        if !bits.is_null() {
                            let dst = std::slice::from_raw_parts_mut(
                                bits as *mut u8,
                                (w * h * 4) as usize,
                            );
                            for (px_src, px_dst) in
                                rgba.as_chunks::<4>().0.iter().zip(dst.as_chunks_mut::<4>().0.iter_mut())
                            {
                                let a = px_src[3] as u16;
                                px_dst[0] = ((px_src[2] as u16 * a) / 255) as u8;
                                px_dst[1] = ((px_src[1] as u16 * a) / 255) as u8;
                                px_dst[2] = ((px_src[0] as u16 * a) / 255) as u8;
                                px_dst[3] = px_src[3];
                            }
                            let shdi = SHDRAGIMAGE {
                                sizeDragImage: SIZE {
                                    cx: w as i32,
                                    cy: h as i32,
                                },
                                ptOffset: windows::Win32::Foundation::POINT {
                                    x: (w / 2) as i32,
                                    y: (h / 2) as i32,
                                },
                                hbmpDragImage: hbmp,
                                crColorKey: windows::Win32::Foundation::COLORREF(0),
                            };
                            if helper.InitializeFromBitmap(&shdi, &data_obj).is_err() {
                                let _ = DeleteObject(hbmp.into());
                            }
                        } else {
                            let _ = DeleteObject(hbmp.into());
                        }
                    }
                    let _ = DeleteDC(hdc);
                }
            }
        }
    }

    let mut effect = DROPEFFECT(0);
    unsafe {
        let _ = DoDragDrop(&data_obj, &drop_src, DROPEFFECT_COPY, &mut effect);
    }
}

#[cfg(not(windows))]
pub fn start_native_drag(_content: DragContent) {}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    use std::io::Cursor;

    #[test]
    fn dropped_paths_ignores_temp_dir_and_missing_files() {
        let dir = std::env::temp_dir().join(format!("hafaclip-drag-test-{}", std::process::id()));
        clean_temp(&dir);
        let temp_file = temp_dir(&dir).join("temp.png");
        fs::write(&temp_file, b"png").unwrap();
        let real_file = dir.join("real.txt");
        fs::write(&real_file, b"hello").unwrap();
        let missing = dir.join("missing.txt");

        let paths = vec![
            temp_file.to_string_lossy().into_owned(),
            missing.to_string_lossy().into_owned(),
            real_file.to_string_lossy().into_owned(),
        ];
        let item = item_from_dropped_paths(&paths, &dir).unwrap();
        let ItemData::Files { files } = item.data else { panic!() };
        assert_eq!(files, vec![real_file.to_string_lossy().into_owned()]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn converted_files_exports_jpg_png_and_pdf() {
        let dir = std::env::temp_dir().join(format!("hafaclip-conv-test-{}", std::process::id()));
        let images = dir.join("images");
        fs::create_dir_all(&images).unwrap();
        clean_temp(&dir);

        let img: ImageBuffer<Rgba<u8>, Vec<u8>> =
            ImageBuffer::from_pixel(16, 16, Rgba([10, 200, 100, 128]));
        let mut png = Vec::new();
        DynamicImage::ImageRgba8(img)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        fs::write(images.join("sample.png"), &png).unwrap();

        let item = HistoryItem {
            id: "1".into(),
            created_at: 1_700_000_000_000,
            pinned: false,
            slot: None,
            app: None,
            tag: None,
            data: ItemData::Image {
                image: "sample.png".into(),
                width: 16,
                height: 16,
                hash: "abc".into(),
                ocr_text: None,
            },
        };

        let jpg_paths = converted_files(&item, "jpg", &dir).unwrap();
        assert!(Path::new(&jpg_paths[0]).exists());
        assert!(jpg_paths[0].ends_with(".jpg"));

        let png_paths = converted_files(&item, "png", &dir).unwrap();
        assert!(Path::new(&png_paths[0]).exists());

        let group = HistoryItem {
            id: "g".into(),
            created_at: 1_700_000_000_000,
            pinned: false,
            slot: None,
            app: None,
            tag: None,
            data: ItemData::Group {
                parts: vec![item],
                name: Some("Album:1".into()),
            },
        };
        let pdf_paths = converted_files(&group, "pdf", &dir).unwrap();
        assert!(pdf_paths[0].ends_with("Album_1.pdf"));
        assert!(fs::read(&pdf_paths[0]).unwrap().starts_with(b"%PDF-1.4"));

        let _ = fs::remove_dir_all(&dir);
    }
}

