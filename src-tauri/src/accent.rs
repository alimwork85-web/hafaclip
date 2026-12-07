use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AccentShades {
    pub light: String,
    pub dark: String,
}

fn channels(hex: &str) -> Option<[f64; 3]> {
    if !(hex.len() == 6 || hex.len() == 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some([
        u8::from_str_radix(&hex[0..2], 16).ok()? as f64,
        u8::from_str_radix(&hex[2..4], 16).ok()? as f64,
        u8::from_str_radix(&hex[4..6], 16).ok()? as f64,
    ])
}

fn to_hex(rgb: [f64; 3]) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        rgb[0].round().clamp(0.0, 255.0) as u8,
        rgb[1].round().clamp(0.0, 255.0) as u8,
        rgb[2].round().clamp(0.0, 255.0) as u8
    )
}

fn luminance(rgb: [f64; 3]) -> f64 {
    let lin = |c: f64| {
        let s = c / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2])
}

pub fn contrast(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn adjust(rgb: [f64; 3], target: [f64; 3], text: [f64; 3]) -> String {
    let mut step = 0;
    while step <= 50 {
        let t = step as f64 * 0.02;
        let mixed = [
            rgb[0] + (target[0] - rgb[0]) * t,
            rgb[1] + (target[1] - rgb[1]) * t,
            rgb[2] + (target[2] - rgb[2]) * t,
        ];
        if contrast(mixed, text) >= 4.5 {
            return to_hex(mixed);
        }
        step += 1;
    }
    to_hex(target)
}

const WHITE: [f64; 3] = [255.0, 255.0, 255.0];
const BLACK: [f64; 3] = [0.0, 0.0, 0.0];
const DARK_TEXT: [f64; 3] = [0x16 as f64, 0x18 as f64, 0x1f as f64];

/// Adjusts a `RRGGBB` or `RRGGBBAA` Windows accent hex into accessible light/dark theme shades.
pub fn accent_shades(hex: &str) -> Option<AccentShades> {
    let rgb = channels(hex)?;
    Some(AccentShades {
        light: adjust(rgb, BLACK, WHITE),
        dark: adjust(rgb, WHITE, DARK_TEXT),
    })
}

/// Reads the current Windows accent color via WinRT `UISettings` and returns light/dark CSS shades.
pub fn current_windows_accent() -> Option<AccentShades> {
    #[cfg(windows)]
    {
        use windows::UI::ViewManagement::{UIColorType, UISettings};
        let settings = UISettings::new().ok()?;
        let c = settings.GetColorValue(UIColorType::Accent).ok()?;
        let hex = format!("{:02x}{:02x}{:02x}", c.R, c.G, c.B);
        accent_shades(&hex)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_rgb(hex: &str) -> [f64; 3] {
        [
            u8::from_str_radix(&hex[1..3], 16).unwrap() as f64,
            u8::from_str_radix(&hex[3..5], 16).unwrap() as f64,
            u8::from_str_radix(&hex[5..7], 16).unwrap() as f64,
        ]
    }

    #[test]
    fn every_accent_gives_readable_text_in_both_themes() {
        for hex in ["0078d4ff", "ffb900ff", "000000", "ffffff", "e81123", "00cc6a"] {
            let shades = accent_shades(hex).unwrap();
            assert!(contrast(parse_rgb(&shades.light), WHITE) >= 4.5, "{hex} light {}", shades.light);
            assert!(contrast(parse_rgb(&shades.dark), DARK_TEXT) >= 4.5, "{hex} dark {}", shades.dark);
        }
    }

    #[test]
    fn passing_accent_kept_and_bad_input_is_none() {
        assert_eq!(accent_shades("0f766eff").unwrap().light, "#0f766e");
        assert_eq!(accent_shades(""), None);
        assert_eq!(accent_shades("xyz"), None);
    }
}
