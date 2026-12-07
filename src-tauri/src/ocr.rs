use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, OnceLock};

enum OcrRequest {
    GetLanguages(Sender<Vec<String>>),
    Recognize(PathBuf, Box<dyn FnOnce(Option<String>) + Send + 'static>),
    Shutdown,
}

pub struct OcrWorker {
    tx: Sender<OcrRequest>,
    cached_langs: Arc<Mutex<Option<Vec<String>>>>,
}

impl OcrWorker {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel::<OcrRequest>();
        let cached_langs = Arc::new(Mutex::new(None));
        let langs_ref = Arc::clone(&cached_langs);

        std::thread::Builder::new()
            .name("hafaclip-ocr".into())
            .spawn(move || {
                #[cfg(windows)]
                unsafe {
                    let _ = windows::Win32::System::WinRT::RoInitialize(
                        windows::Win32::System::WinRT::RO_INIT_MULTITHREADED,
                    );
                }

                #[cfg(windows)]
                let engines = init_engines(&langs_ref);
                #[cfg(not(windows))]
                let engines: Vec<()> = {
                    *langs_ref.lock().unwrap() = Some(Vec::new());
                    Vec::new()
                };

                while let Ok(req) = rx.recv() {
                    match req {
                        OcrRequest::GetLanguages(reply) => {
                            let langs = langs_ref.lock().unwrap().clone().unwrap_or_default();
                            let _ = reply.send(langs);
                        }
                        OcrRequest::Recognize(path, cb) => {
                            #[cfg(windows)]
                            let res = recognize_file(&engines, &path);
                            #[cfg(not(windows))]
                            let res = {
                                let _ = (&engines, &path);
                                None
                            };
                            cb(res);
                        }
                        OcrRequest::Shutdown => break,
                    }
                }
            })
            .expect("failed to spawn OCR worker");

        Self { tx, cached_langs }
    }

    pub fn languages(&self) -> Vec<String> {
        if let Some(langs) = self.cached_langs.lock().unwrap().clone() {
            return langs;
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        if self.tx.send(OcrRequest::GetLanguages(reply_tx)).is_ok() {
            reply_rx.recv().unwrap_or_default()
        } else {
            Vec::new()
        }
    }

    pub fn read_image_text<F>(&self, path: PathBuf, cb: F)
    where
        F: FnOnce(Option<String>) + Send + 'static,
    {
        let _ = self.tx.send(OcrRequest::Recognize(path, Box::new(cb)));
    }

    pub fn recognize_sync(&self, path: PathBuf) -> Option<String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.read_image_text(path, move |res| {
            let _ = reply_tx.send(res);
        });
        reply_rx.recv().ok().flatten()
    }

    pub fn stop(&self) {
        let _ = self.tx.send(OcrRequest::Shutdown);
    }
}

pub fn contains_arabic(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c as u32,
            0x0600..=0x06FF
                | 0x0750..=0x077F
                | 0x08A0..=0x08FF
                | 0xFB50..=0xFDFF
                | 0xFE70..=0xFEFF
        )
    })
}

#[cfg(windows)]
fn init_engines(
    langs_cache: &Arc<Mutex<Option<Vec<String>>>>,
) -> Vec<windows::Media::Ocr::OcrEngine> {
    use windows::Media::Ocr::OcrEngine;
    let mut tags = Vec::new();
    let mut engines = Vec::new();
    if let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() {
        for lang in &langs {
            if let Ok(tag) = lang.LanguageTag() {
                tags.push(tag.to_string_lossy());
            }
            if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                engines.push(engine);
            }
        }
    }
    *langs_cache.lock().unwrap() = Some(tags);
    engines
}

#[cfg(windows)]
fn recognize_file(engines: &[windows::Media::Ocr::OcrEngine], path: &Path) -> Option<String> {
    use windows::Globalization::LanguageLayoutDirection;
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat,
        BitmapTransform, ColorManagementMode, ExifOrientationMode,
    };
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

    if engines.is_empty() {
        return Some(String::new());
    }
    let bytes = std::fs::read(path).ok()?;
    let stream = InMemoryRandomAccessStream::new().ok()?;
    let writer = DataWriter::CreateDataWriter(&stream).ok()?;
    writer.WriteBytes(&bytes).ok()?;
    writer.StoreAsync().ok()?.join().ok()?;
    let _ = writer.FlushAsync().ok()?.join();
    let _ = writer.DetachStream();
    stream.Seek(0).ok()?;

    let dec = BitmapDecoder::CreateAsync(&stream).ok()?.join().ok()?;
    let pw = dec.PixelWidth().ok()?;
    let ph = dec.PixelHeight().ok()?;
    let max_dim = OcrEngine::MaxImageDimension().unwrap_or(2600) as f64;
    let scale = (max_dim / pw.max(ph).max(1) as f64).min(2.0);
    let tf = BitmapTransform::new().ok()?;
    if scale > 1.0 {
        let _ = tf.SetScaledWidth((pw as f64 * scale) as u32);
        let _ = tf.SetScaledHeight((ph as f64 * scale) as u32);
        let _ = tf.SetInterpolationMode(BitmapInterpolationMode::Fant);
    }

    let bmp = dec
        .GetSoftwareBitmapTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &tf,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .ok()?
        .join()
        .ok()?;

    let mut lines_out = Vec::new();
    for engine in engines {
        let rtl = engine
            .RecognizerLanguage()
            .and_then(|l| l.LayoutDirection())
            .is_ok_and(|d| d == LanguageLayoutDirection::Rtl);
        let Ok(op) = engine.RecognizeAsync(&bmp) else { continue };
        let Ok(res) = op.join() else { continue };
        let Ok(lines) = res.Lines() else { continue };
        for line in &lines {
            let line_text = line.Text().map(|s| s.to_string_lossy()).unwrap_or_default();
            let mut words: Vec<String> = line
                .Words()
                .map(|ws| {
                    ws.into_iter()
                        .filter_map(|w| w.Text().ok().map(|s| s.to_string_lossy()))
                        .collect()
                })
                .unwrap_or_default();
            if rtl && contains_arabic(&line_text) {
                words.reverse();
            }
            lines_out.push(words.join(" "));
        }
    }
    let _ = bmp.Close();
    let _ = stream.Close();

    Some(lines_out.join("\n"))
}

pub fn shared_ocr() -> &'static OnceLock<OcrWorker> {
    static WORKER: OnceLock<OcrWorker> = OnceLock::new();
    &WORKER
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_arabic_characters() {
        assert!(contains_arabic("فاتورة الكهرباء"));
        assert!(!contains_arabic("Quarterly Invoice 2026"));
    }
}
