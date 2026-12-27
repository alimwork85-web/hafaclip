use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HistoryItem {
    pub id: String,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
    #[serde(default)]
    pub pinned: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(flatten)]
    pub data: ItemData,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ItemData {
    Text {
        text: String,
        /// The copy's formatting as Windows' "HTML Format" (CF_HTML, header included), when the app gave one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        html: Option<String>,
        /// The copy's formatting as "Rich Text Format", when the app gave one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rtf: Option<String>,
    },
    Image {
        image: String,
        width: u32,
        height: u32,
        hash: String,
        #[serde(rename = "ocrText", skip_serializing_if = "Option::is_none")]
        ocr_text: Option<String>,
    },
    Files {
        files: Vec<String>,
    },
    Group {
        parts: Vec<HistoryItem>,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub edge: String,
    pub language: String,
    pub launch_at_login: bool,
    pub handle_length: String,
    pub handle_thickness: String,
    pub handle_position: String,
    pub handle_hidden: bool,
    pub handle_color: String,
    pub handle_ends_color: String,
    pub handle_sweep: bool,
    pub history_limit: usize,
    pub auto_delete_days: u64,
    pub capture_text: bool,
    pub capture_images: bool,
    pub capture_files: bool,
    pub search_image_text: bool,
    pub check_updates: bool,
    pub ignored_apps: Vec<String>,
    pub shortcut: String,
    pub win_v: bool,
    pub open_delay: u64,
    pub paste_on_click: bool,
    pub theme: String,
    pub font: String,
    pub text_font: String,
    pub custom_font: String,
    pub text_size: String,
    pub density: String,
    pub panel_width: String,
    pub panel_height: String,
    pub groups: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            edge: "left".into(),
            language: "system".into(),
            launch_at_login: true,
            handle_length: "medium".into(),
            handle_thickness: "medium".into(),
            handle_position: "middle".into(),
            handle_hidden: false,
            handle_color: "theme".into(),
            handle_ends_color: "same".into(),
            handle_sweep: true,
            history_limit: 1000,
            auto_delete_days: 0,
            capture_text: true,
            capture_images: true,
            capture_files: true,
            search_image_text: true,
            check_updates: true,
            ignored_apps: Vec::new(),
            shortcut: "Control+Alt+E".into(),
            win_v: false,
            open_delay: 0,
            paste_on_click: false,
            theme: "dark".into(),
            font: "system".into(),
            text_font: "interface".into(),
            custom_font: String::new(),
            text_size: "medium".into(),
            density: "comfortable".into(),
            panel_width: "medium".into(),
            panel_height: "match".into(),
            groups: true,
        }
    }
}

pub const VALID_THEMES: &[&str] = &[
    "light", "dark", "oled", "slate", "paper", "ocean", "forest", "sand", "rose", "iris", "ember",
];
const VALID_COLORS: &[&str] = &[
    "theme", "purple", "blue", "green", "yellow", "orange", "red", "pink", "black", "white",
    "teal", "cyan", "gold", "crimson",
];

/// Validates a global shortcut string matching `SHORTCUT_RE` from the Electron app.
pub fn is_valid_shortcut(s: &str) -> bool {
    let parts: Vec<&str> = s.split('+').collect();
    if parts.len() < 2 {
        return false;
    }
    let (mods, key) = (&parts[..parts.len() - 1], parts[parts.len() - 1]);
    let mut has_primary_mod = false;
    for &m in mods {
        match m {
            "Control" | "Alt" | "Super" => has_primary_mod = true,
            "Shift" => {}
            _ => return false,
        }
    }
    if !has_primary_mod {
        return false;
    }
    if key == "Space" {
        return true;
    }
    if key.len() == 1 {
        let b = key.as_bytes()[0];
        return b.is_ascii_uppercase() || b.is_ascii_digit();
    }
    if let Some(rest) = key.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u8>() {
            return (1..=24).contains(&n) && rest == n.to_string();
        }
    }
    false
}

/// Applies a partial JSON settings update, validating each key against allowed values.
pub fn apply_settings_patch(settings: &mut Settings, patch: &serde_json::Map<String, Value>) -> SettingsPatchFlags {
    let mut flags = SettingsPatchFlags::default();

    if let Some(edge) = patch.get("edge").and_then(|v| v.as_str()) {
        if (edge == "left" || edge == "right") && settings.edge != edge {
            settings.edge = edge.to_string();
            flags.edge_changed = true;
            flags.changed = true;
        }
    }

    let check_str = |v: &Value, allowed: &[&str]| -> Option<String> {
        v.as_str()
            .filter(|s| allowed.contains(s))
            .map(ToString::to_string)
    };

    macro_rules! str_opt {
        ($key:expr, $field:ident, $allowed:expr) => {
            if let Some(val) = patch.get($key).and_then(|v| check_str(v, $allowed)) {
                settings.$field = val;
                flags.changed = true;
            }
        };
    }
    macro_rules! bool_opt {
        ($key:expr, $field:ident) => {
            if let Some(val) = patch.get($key).and_then(|v| v.as_bool()) {
                settings.$field = val;
                flags.changed = true;
            }
        };
    }

    str_opt!("handleLength", handle_length, &["short", "medium", "long"]);
    str_opt!("handleThickness", handle_thickness, &["thin", "medium", "thick"]);
    str_opt!("handlePosition", handle_position, &["top", "middle", "bottom"]);
    bool_opt!("handleHidden", handle_hidden);
    str_opt!("handleColor", handle_color, VALID_COLORS);
    if let Some(val) = patch.get("handleEndsColor").and_then(|v| v.as_str()) {
        if val == "same" || VALID_COLORS.contains(&val) {
            settings.handle_ends_color = val.to_string();
            flags.changed = true;
        }
    }
    bool_opt!("handleSweep", handle_sweep);
    if let Some(val) = patch.get("language").and_then(|v| check_str(v, &["system", "en", "ar"])) {
        settings.language = val;
        flags.language_changed = true;
        flags.changed = true;
    }
    if let Some(val) = patch.get("historyLimit").and_then(|v| v.as_u64()) {
        if [250, 500, 750, 1000].contains(&val) {
            settings.history_limit = val as usize;
            flags.prune_needed = true;
            flags.changed = true;
        }
    }
    if let Some(val) = patch.get("autoDeleteDays").and_then(|v| v.as_u64()) {
        if [0, 30, 40].contains(&val) {
            settings.auto_delete_days = val;
            flags.prune_needed = true;
            flags.changed = true;
        }
    }
    bool_opt!("captureText", capture_text);
    bool_opt!("captureImages", capture_images);
    bool_opt!("captureFiles", capture_files);
    bool_opt!("searchImageText", search_image_text);
    if let Some(val) = patch.get("checkUpdates").and_then(|v| v.as_bool()) {
        settings.check_updates = val;
        if val {
            flags.check_updates_now = true;
        }
        flags.changed = true;
    }
    if let Some(val) = patch.get("openDelay").and_then(|v| v.as_u64()) {
        if [0, 300, 600].contains(&val) {
            settings.open_delay = val;
            flags.changed = true;
        }
    }
    str_opt!("theme", theme, VALID_THEMES);
    str_opt!("font", font, &["system", "plex", "cairo", "tajawal"]);
    str_opt!("textFont", text_font, &["interface", "naskh", "mono"]);
    if let Some(val) = patch.get("customFont").and_then(|v| v.as_str()) {
        let trimmed = val.trim();
        let safe = trimmed.chars().count() <= 80
            && !trimmed
                .chars()
                .any(|c| matches!(c, ';' | '{' | '}' | '"' | '\'' | '\\' | '<' | '>' | '\r' | '\n'));
        if safe && settings.custom_font != trimmed {
            settings.custom_font = trimmed.to_string();
            flags.changed = true;
        }
    }
    str_opt!("textSize", text_size, &["small", "medium", "large"]);
    str_opt!("density", density, &["compact", "comfortable"]);
    if let Some(val) = patch.get("panelWidth").and_then(|v| check_str(v, &["narrow", "medium", "wide"])) {
        settings.panel_width = val;
        flags.panel_width_changed = true;
        flags.changed = true;
    }
    str_opt!("panelHeight", panel_height, &["match", "large", "medium", "small"]);
    bool_opt!("groups", groups);
    bool_opt!("pasteOnClick", paste_on_click);
    bool_opt!("winV", win_v);

    if let Some(arr) = patch.get("ignoredApps").and_then(|v| v.as_array()) {
        if arr.len() <= 100 && arr.iter().all(|a| a.as_str().is_some_and(is_valid_exe_name)) {
            let mut seen = HashSet::new();
            let mut deduped = Vec::with_capacity(arr.len());
            for a in arr {
                let lower = a.as_str().unwrap().to_lowercase();
                if seen.insert(lower.clone()) {
                    deduped.push(lower);
                }
            }
            settings.ignored_apps = deduped;
            flags.changed = true;
        }
    }

    flags
}

fn is_valid_exe_name(s: &str) -> bool {
    let chars_len = s.chars().count();
    if !s.to_ascii_lowercase().ends_with(".exe") || chars_len <= 4 || chars_len > 104 {
        return false;
    }
    let stem = &s[..s.len() - 4];
    !stem.is_empty()
        && stem.chars().count() <= 100
        && !stem.chars().any(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

#[derive(Default)]
pub struct SettingsPatchFlags {
    pub changed: bool,
    pub edge_changed: bool,
    pub language_changed: bool,
    pub panel_width_changed: bool,
    pub prune_needed: bool,
    pub check_updates_now: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActionResult {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl ActionResult {
    pub fn ok() -> Self {
        Self { ok: true, error: None }
    }
    pub fn err(msg: impl Into<String>) -> Self {
        Self { ok: false, error: Some(msg.into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_shortcuts_matching_electron_regex() {
        assert!(is_valid_shortcut("Control+Alt+E"));
        assert!(is_valid_shortcut("Super+Shift+1"));
        assert!(is_valid_shortcut("Alt+F12"));
        assert!(is_valid_shortcut("Control+Space"));
        assert!(!is_valid_shortcut("Shift+E"));
        assert!(!is_valid_shortcut("E"));
        assert!(!is_valid_shortcut("Control+F25"));
        assert!(!is_valid_shortcut("Control+Alt+e"));
    }

    #[test]
    fn validates_ignored_apps_patch() {
        let mut s = Settings::default();
        let patch: serde_json::Map<String, Value> = serde_json::from_str(
            r#"{"ignoredApps": ["Chrome.exe", "chrome.exe", "notepad.exe"]}"#,
        )
        .unwrap();
        apply_settings_patch(&mut s, &patch);
        assert_eq!(s.ignored_apps, vec!["chrome.exe", "notepad.exe"]);

        let bad: serde_json::Map<String, Value> =
            serde_json::from_str(r#"{"ignoredApps": ["C:\\bad.exe"]}"#).unwrap();
        apply_settings_patch(&mut s, &bad);
        assert_eq!(s.ignored_apps, vec!["chrome.exe", "notepad.exe"]);
    }

    #[test]
    fn handle_position_and_hiding_default_off_and_patch() {
        // Settings saved by an older version have neither key.
        let mut s: Settings = serde_json::from_str(r#"{"edge": "right"}"#).unwrap();
        assert_eq!((s.handle_position.as_str(), s.handle_hidden), ("middle", false));
        let patch: serde_json::Map<String, Value> =
            serde_json::from_str(r#"{"handlePosition": "top", "handleHidden": true}"#).unwrap();
        assert!(apply_settings_patch(&mut s, &patch).changed);
        assert_eq!((s.handle_position.as_str(), s.handle_hidden), ("top", true));
        let bad: serde_json::Map<String, Value> =
            serde_json::from_str(r#"{"handlePosition": "corner"}"#).unwrap();
        apply_settings_patch(&mut s, &bad);
        assert_eq!(s.handle_position, "top");
    }

    #[test]
    fn paste_on_click_defaults_false_and_patches() {
        let mut s = Settings::default();
        assert!(!s.paste_on_click);
        let patch: serde_json::Map<String, Value> =
            serde_json::from_str(r#"{"pasteOnClick": true}"#).unwrap();
        let flags = apply_settings_patch(&mut s, &patch);
        assert!(flags.changed);
        assert!(s.paste_on_click);
    }

    #[test]
    fn win_v_defaults_off_and_patches() {
        // Settings saved by an older version do not have the key.
        let mut s: Settings = serde_json::from_str(r#"{"edge": "right"}"#).unwrap();
        assert!(!s.win_v);
        let patch: serde_json::Map<String, Value> = serde_json::from_str(r#"{"winV": true}"#).unwrap();
        assert!(apply_settings_patch(&mut s, &patch).changed);
        assert!(s.win_v);
    }

    #[test]
    fn validates_new_themes_text_font_and_custom_font() {
        let mut s = Settings::default();
        for theme in ["oled", "slate", "paper", "rose", "iris", "ember"] {
            let patch: serde_json::Map<String, Value> =
                serde_json::from_str(&format!(r#"{{"theme":"{theme}"}}"#)).unwrap();
            apply_settings_patch(&mut s, &patch);
            assert_eq!(s.theme, theme);
        }

        let mono: serde_json::Map<String, Value> =
            serde_json::from_str(r#"{"textFont":"mono","customFont":"  Cascadia Code  "}"#)
                .unwrap();
        apply_settings_patch(&mut s, &mono);
        assert_eq!(s.text_font, "mono");
        assert_eq!(s.custom_font, "Cascadia Code");

        let bad: serde_json::Map<String, Value> =
            serde_json::from_str(r#"{"customFont":"Arial; color:red"}"#).unwrap();
        apply_settings_patch(&mut s, &bad);
        assert_eq!(s.custom_font, "Cascadia Code");

        let clear: serde_json::Map<String, Value> =
            serde_json::from_str(r#"{"customFont":""}"#).unwrap();
        apply_settings_patch(&mut s, &clear);
        assert!(s.custom_font.is_empty());
    }
}
