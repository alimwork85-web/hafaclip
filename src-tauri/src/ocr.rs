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

pub fn score_ocr(lang_tag: &str, text: &str) -> i64 {
    const COMMON_PUNCT: &[char] = &[
        '.', ',', ':', ';', '/', '\\', '-', '_', '(', ')', '[', ']', '"', '\'', '?', '!', '@', '#',
        '%', '&', '*', '+', '=', '؟', '،', '؛',
    ];
    let is_en = lang_tag.to_ascii_lowercase().starts_with("en");
    let mut ascii_alnum: i64 = 0;
    let mut native_alpha: i64 = 0;
    let mut noise: i64 = 0;

    for c in text.chars() {
        if c.is_whitespace() {
            continue;
        }
        if c.is_ascii_alphanumeric() {
            ascii_alnum += 1;
        } else if c.is_alphabetic() {
            if is_en {
                noise += 1;
            } else {
                native_alpha += 1;
            }
        } else if !COMMON_PUNCT.contains(&c) {
            noise += 1;
        }
    }

    if ascii_alnum == 0 && native_alpha == 0 {
        return 0;
    }

    ascii_alnum * 2 + native_alpha * 4 - noise * 3 + if is_en { 10 } else { 0 }
}

#[cfg(test)]
pub fn pick_best_ocr(candidates: &[(String, String)]) -> String {
    candidates
        .iter()
        .filter(|(_, text)| !text.trim().is_empty())
        .max_by_key(|(lang, text)| score_ocr(lang, text))
        .map(|(_, text)| text.trim().to_string())
        .unwrap_or_default()
}

fn is_ltr_word(w: &str) -> bool {
    !contains_arabic(w) && w.chars().any(|c| c.is_ascii_alphanumeric())
}

fn is_neutral_word(w: &str) -> bool {
    !contains_arabic(w) && !w.chars().any(|c| c.is_ascii_alphanumeric())
}

pub fn reorder_rtl_words(words: &mut [String]) {
    words.reverse();
    let mut i = 0;
    while i < words.len() {
        if is_ltr_word(&words[i]) {
            let start = i;
            let mut end = i + 1;
            let mut j = i + 1;
            while j < words.len() && (is_ltr_word(&words[j]) || is_neutral_word(&words[j])) {
                if is_ltr_word(&words[j]) {
                    end = j + 1;
                }
                j += 1;
            }
            if end - start > 1 {
                words[start..end].reverse();
            }
            i = end;
        } else {
            i += 1;
        }
    }
}

#[derive(Debug, Clone)]
pub struct OcrLineBox {
    pub engine_idx: usize,
    pub lang_tag: String,
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

fn boxes_overlap(a: &OcrLineBox, b: &OcrLineBox) -> bool {
    let y_ov = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    let x_ov = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    y_ov >= 0.4 * a.h.min(b.h).max(1.0) && x_ov >= 0.2 * a.w.min(b.w).max(1.0)
}

pub fn merge_ocr_lines(lines: &[OcrLineBox]) -> String {
    use std::collections::{BTreeMap, VecDeque};

    let valid: Vec<&OcrLineBox> = lines.iter().filter(|l| !l.text.trim().is_empty()).collect();
    if valid.is_empty() {
        return String::new();
    }

    let n = valid.len();
    let mut visited = vec![false; n];
    let mut winners: Vec<&OcrLineBox> = Vec::new();

    for start in 0..n {
        if visited[start] {
            continue;
        }
        let mut cluster = Vec::new();
        let mut queue = VecDeque::new();
        visited[start] = true;
        queue.push_back(start);

        while let Some(idx) = queue.pop_front() {
            cluster.push(valid[idx]);
            for j in 0..n {
                if !visited[j]
                    && valid[idx].engine_idx != valid[j].engine_idx
                    && boxes_overlap(valid[idx], valid[j])
                {
                    visited[j] = true;
                    queue.push_back(j);
                }
            }
        }

        let mut by_engine: BTreeMap<usize, Vec<&OcrLineBox>> = BTreeMap::new();
        for item in cluster {
            by_engine.entry(item.engine_idx).or_default().push(item);
        }

        let mut best_score = i64::MIN;
        let mut best_lines: Vec<&OcrLineBox> = Vec::new();

        for (_, mut eng_lines) in by_engine {
            eng_lines.sort_by(|a, b| a.y.total_cmp(&b.y).then_with(|| a.x.total_cmp(&b.x)));
            let joined = eng_lines
                .iter()
                .map(|l| l.text.trim())
                .collect::<Vec<_>>()
                .join("\n");
            let lang = eng_lines
                .first()
                .map(|l| l.lang_tag.as_str())
                .unwrap_or_default();
            let s = score_ocr(lang, &joined);
            if s > best_score {
                best_score = s;
                best_lines = eng_lines;
            }
        }

        if best_score > 0 {
            winners.extend(best_lines);
        }
    }

    // Rows first, then across each row. "Same row" cannot be the sort's own comparison: A may share a row
    // with B and B with C but not A with C, and the standard sort panics on such an order.
    winners.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut start = 0;
    while start < winners.len() {
        let first = winners[start];
        let len = winners[start..]
            .iter()
            .take_while(|l| l.y - first.y <= 0.4 * l.h.min(first.h).max(1.0))
            .count()
            .max(1); // a NaN position would match nothing, not even itself
        winners[start..start + len].sort_by(|a, b| a.x.total_cmp(&b.x));
        start += len;
    }
    winners
        .into_iter()
        .map(|l| l.text.trim())
        .collect::<Vec<_>>()
        .join("\n")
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

    let mut all_lines: Vec<OcrLineBox> = Vec::new();
    for (engine_idx, engine) in engines.iter().enumerate() {
        let lang_info = engine.RecognizerLanguage();
        let lang_tag = lang_info
            .as_ref()
            .ok()
            .and_then(|l| l.LanguageTag().ok())
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        let rtl = lang_info
            .and_then(|l| l.LayoutDirection())
            .is_ok_and(|d| d == LanguageLayoutDirection::Rtl);
        let Ok(op) = engine.RecognizeAsync(&bmp) else { continue };
        let Ok(res) = op.join() else { continue };
        let Ok(lines) = res.Lines() else { continue };
        for line in &lines {
            let line_text = line.Text().map(|s| s.to_string_lossy()).unwrap_or_default();
            let mut words: Vec<String> = Vec::new();
            let mut x_min = f32::MAX;
            let mut y_min = f32::MAX;
            let mut x_max = f32::MIN;
            let mut y_max = f32::MIN;

            if let Ok(ws) = line.Words() {
                for w in ws {
                    if let Ok(t) = w.Text() {
                        words.push(t.to_string_lossy());
                    }
                    if let Ok(r) = w.BoundingRect() {
                        x_min = x_min.min(r.X);
                        y_min = y_min.min(r.Y);
                        x_max = x_max.max(r.X + r.Width);
                        y_max = y_max.max(r.Y + r.Height);
                    }
                }
            }
            if rtl && contains_arabic(&line_text) {
                reorder_rtl_words(&mut words);
            }
            let text = words.join(" ");
            if !text.trim().is_empty() && x_min < x_max && y_min < y_max {
                all_lines.push(OcrLineBox {
                    engine_idx,
                    lang_tag: lang_tag.clone(),
                    text,
                    x: x_min,
                    y: y_min,
                    w: x_max - x_min,
                    h: y_max - y_min,
                });
            }
        }
    }
    let _ = bmp.Close();
    let _ = stream.Close();

    Some(merge_ocr_lines(&all_lines))
}

pub fn shared_ocr() -> &'static OnceLock<OcrWorker> {
    static WORKER: OnceLock<OcrWorker> = OnceLock::new();
    &WORKER
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: String, x: f32, y: f32) -> OcrLineBox {
        OcrLineBox { engine_idx: 0, lang_tag: "en-US".into(), text, x, y, w: 50.0, h: 20.0 }
    }

    #[test]
    fn slanted_lines_do_not_crash_the_sort() {
        // Lines so close that each shares a row with its neighbours but not with those further down.
        // The standard sort notices only some of these orders, so try many (a fixed sequence).
        let mut seed = 1u32;
        let mut next = |max: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 16) % max) as f32
        };
        for _ in 0..500 {
            let lines: Vec<OcrLineBox> =
                (0..40).map(|i| line(format!("line{i}"), next(1000), next(60))).collect();
            assert_eq!(merge_ocr_lines(&lines).lines().count(), 40);
        }
    }

    #[test]
    fn reads_rows_down_and_each_row_across() {
        let lines = vec![
            line("total".into(), 0.0, 41.0),
            line("price".into(), 300.0, 10.0),
            line("90".into(), 300.0, 38.0),
            line("item".into(), 0.0, 14.0),
        ];
        assert_eq!(merge_ocr_lines(&lines), "item\nprice\ntotal\n90");
    }

    #[test]
    fn detects_arabic_characters() {
        assert!(contains_arabic("فاتورة الكهرباء"));
        assert!(!contains_arabic("Quarterly Invoice 2026"));
    }

    #[test]
    fn picks_arabic_over_english_gibberish() {
        let candidates = vec![
            (
                "ar-SA".to_string(),
                "9.2 ميغابايت 0 ميغابايت/ثانية".to_string(),
            ),
            (
                "en-US".to_string(),
                "HafaClip jé<\nQiliJI ül-±æo O Qil.j/ü4UI-å.æo".to_string(),
            ),
        ];
        assert_eq!(
            pick_best_ocr(&candidates),
            "9.2 ميغابايت 0 ميغابايت/ثانية"
        );
    }

    #[test]
    fn picks_english_once_without_duplication() {
        let candidates = vec![
            (
                "ar-SA".to_string(),
                "Model\nGemini+ 4 Neon Medium New O\nOrchestrator Gemini 4 Neon .e.a. New O"
                    .to_string(),
            ),
            (
                "en-US".to_string(),
                "Model\nGemini 4 Neon Medium New O\nOrchestrator Gemini 4 Neon Me... New O"
                    .to_string(),
            ),
        ];
        assert_eq!(
            pick_best_ocr(&candidates),
            "Model\nGemini 4 Neon Medium New O\nOrchestrator Gemini 4 Neon Me... New O"
        );
    }

    #[test]
    fn picks_english_for_powershell_paths() {
        let candidates = vec![
            (
                "ar-SA".to_string(),
                "cache C:\ncache C:\nPS C:".to_string(),
            ),
            (
                "en-US".to_string(),
                "cache C:\\Users\\suailali\\AppData\\Local\\uv\\cache\nPS C:\\Users\\suailali>"
                    .to_string(),
            ),
        ];
        assert_eq!(
            pick_best_ocr(&candidates),
            "cache C:\\Users\\suailali\\AppData\\Local\\uv\\cache\nPS C:\\Users\\suailali>"
        );
    }

    #[test]
    fn picks_arabic_dialog_with_english_filename() {
        let candidates = vec![
            (
                "ar-SA".to_string(),
                "مشكلة في الاختصار\nتم تغيير أو نقل العنصر qasdw.exe الذي يشير إليه هذا الاختصار"
                    .to_string(),
            ),
            (
                "en-US".to_string(),
                "OCR Taal\nJ I-JAi>MI a-l-6-å-o\nI J u.IJs JI.=3il 4+11 LEI lqasdw.exel y-Zi-ell qi"
                    .to_string(),
            ),
        ];
        assert_eq!(
            pick_best_ocr(&candidates),
            "مشكلة في الاختصار\nتم تغيير أو نقل العنصر qasdw.exe الذي يشير إليه هذا الاختصار"
        );
    }

    #[test]
    fn reorders_mixed_arabic_and_multiword_english_in_rtl_line() {
        let mut words: Vec<String> = vec!["بنجاح", "Visual", "Studio", "Code", "تثبيت", "تم"]
            .into_iter()
            .map(String::from)
            .collect();
        reorder_rtl_words(&mut words);
        assert_eq!(words.join(" "), "تم تثبيت Visual Studio Code بنجاح");

        let mut hyphenated: Vec<String> = vec!["الآن", "Visual", "-", "Studio", "افتح"]
            .into_iter()
            .map(String::from)
            .collect();
        reorder_rtl_words(&mut hyphenated);
        assert_eq!(hyphenated.join(" "), "افتح Visual - Studio الآن");

        let mut numbers: Vec<String> = vec!["ميغابايت/ثانية", "0", "ميغابايت", "9.2"]
            .into_iter()
            .map(String::from)
            .collect();
        reorder_rtl_words(&mut numbers);
        assert_eq!(numbers.join(" "), "9.2 ميغابايت 0 ميغابايت/ثانية");
    }

    #[test]
    fn merges_mixed_arabic_and_english_lines_by_bounding_box() {
        let lines = vec![
            OcrLineBox {
                engine_idx: 0,
                lang_tag: "ar-SA".into(),
                text: "مشكلة في الاختصار".into(),
                x: 100.0,
                y: 10.0,
                w: 200.0,
                h: 20.0,
            },
            OcrLineBox {
                engine_idx: 1,
                lang_tag: "en-US".into(),
                text: "OCR Taal J I-JAi>MI".into(),
                x: 100.0,
                y: 10.0,
                w: 200.0,
                h: 20.0,
            },
            OcrLineBox {
                engine_idx: 0,
                lang_tag: "ar-SA".into(),
                text: "cache C:".into(),
                x: 20.0,
                y: 50.0,
                w: 300.0,
                h: 20.0,
            },
            OcrLineBox {
                engine_idx: 1,
                lang_tag: "en-US".into(),
                text: "cache C:\\Users\\suailali\\AppData\\Local\\uv\\cache".into(),
                x: 20.0,
                y: 50.0,
                w: 350.0,
                h: 20.0,
            },
        ];
        assert_eq!(
            merge_ocr_lines(&lines),
            "مشكلة في الاختصار\ncache C:\\Users\\suailali\\AppData\\Local\\uv\\cache"
        );
    }

    #[test]
    fn discards_split_english_gibberish_boxes_overlapping_one_arabic_line() {
        let lines = vec![
            OcrLineBox {
                engine_idx: 0,
                lang_tag: "ar-SA".into(),
                text: "تم تغيير أو نقل العنصر الذي يشير إليه هذا الاختصار".into(),
                x: 20.0,
                y: 30.0,
                w: 400.0,
                h: 22.0,
            },
            OcrLineBox {
                engine_idx: 1,
                lang_tag: "en-US".into(),
                text: "QiliJI ül-±æo".into(),
                x: 25.0,
                y: 31.0,
                w: 160.0,
                h: 20.0,
            },
            OcrLineBox {
                engine_idx: 1,
                lang_tag: "en-US".into(),
                text: "O Qil.j/ü4UI-å.æo".into(),
                x: 220.0,
                y: 31.0,
                w: 180.0,
                h: 20.0,
            },
        ];
        assert_eq!(
            merge_ocr_lines(&lines),
            "تم تغيير أو نقل العنصر الذي يشير إليه هذا الاختصار"
        );
    }
}
