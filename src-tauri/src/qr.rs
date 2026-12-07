use qrcode::{Color, QrCode};
use std::fmt::Write;

const MAX_QR_BYTES: usize = 2000;

/// Encodes `text` as a crisp, deterministic, offline SVG QR code with a 2-module quiet zone.
pub fn text_to_qr_svg(text: &str) -> Result<String, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("Nothing to add".into());
    }
    if trimmed.len() > MAX_QR_BYTES {
        return Err("Text is too long for a QR code".into());
    }
    let code = QrCode::new(trimmed.as_bytes())
        .map_err(|_| "Text is too long for a QR code".to_string())?;
    let w = code.width();
    let quiet = 2usize;
    let size = w + quiet * 2;

    let mut path = String::with_capacity(w * w * 8);
    for y in 0..w {
        for x in 0..w {
            if code[(x, y)] == Color::Dark {
                let _ = write!(path, "M{} {}h1v1h-1z", x + quiet, y + quiet);
            }
        }
    }

    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {size} {size}\" shape-rendering=\"crispEdges\"><rect width=\"{size}\" height=\"{size}\" fill=\"#ffffff\"/><path fill=\"#000000\" d=\"{path}\"/></svg>"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_svg_for_ascii_and_arabic() {
        let url_svg = text_to_qr_svg("https://example.com/path?a=1").unwrap();
        assert!(url_svg.starts_with("<svg "));
        assert!(url_svg.ends_with("</svg>"));
        assert!(url_svg.contains("<path fill=\"#000000\" d=\"M"));

        let ar_svg = text_to_qr_svg("رقم الآيبان SA1234567890").unwrap();
        assert!(ar_svg.starts_with("<svg "));
        assert!(ar_svg.ends_with("</svg>"));
        assert!(ar_svg.contains("<path "));
    }

    #[test]
    fn rejects_empty_and_oversized_text() {
        assert_eq!(text_to_qr_svg("   \n\t ").unwrap_err(), "Nothing to add");
        let huge = "a".repeat(MAX_QR_BYTES + 1);
        assert_eq!(
            text_to_qr_svg(&huge).unwrap_err(),
            "Text is too long for a QR code"
        );
    }
}
