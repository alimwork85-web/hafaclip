/// Resolves UI/tray language (`en` | `ar`) matching `src/renderer/src/i18n.js`.
pub fn resolve_lang(setting: &str, locale: &str) -> &'static str {
    match setting {
        "en" => "en",
        "ar" => "ar",
        _ => {
            let lower = locale.to_ascii_lowercase();
            if lower == "ar" || lower.starts_with("ar-") || lower.starts_with("ar_") {
                "ar"
            } else {
                "en"
            }
        }
    }
}

pub fn tr(lang: &str, key: &str) -> &'static str {
    if lang == "ar" {
        match key {
            "appName" => "حافة",
            "paused" => "متوقف مؤقتًا",
            "openPanel" => "فتح حافة",
            "pauseCapturing" => "إيقاف الالتقاط مؤقتًا",
            "screenEdge" => "حافة الشاشة",
            "opt.left" => "اليسار",
            "opt.right" => "اليمين",
            "startWithWindows" => "التشغيل مع Windows",
            "quit" => "إنهاء",
            _ => tr("en", key),
        }
    } else {
        match key {
            "appName" => "HafaClip",
            "paused" => "paused",
            "openPanel" => "Open HafaClip",
            "pauseCapturing" => "Pause capturing",
            "screenEdge" => "Screen edge",
            "opt.left" => "Left",
            "opt.right" => "Right",
            "startWithWindows" => "Start with Windows",
            "quit" => "Quit",
            _ => "",
        }
    }
}
