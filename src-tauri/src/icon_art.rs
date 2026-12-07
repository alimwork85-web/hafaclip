//! Draws the HafaClip tray icon at `size`x`size` RGBA pixels (4x4 supersampled), matching `iconArt.mjs`.

fn in_round_rect(x: f64, y: f64, x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> bool {
    if x < x0 || x > x1 || y < y0 || y > y1 {
        return false;
    }
    let cx = x.clamp(x0 + r, x1 - r);
    let cy = y.clamp(y0 + r, y1 - r);
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r
}

fn in_box(x: f64, y: f64, b: [f64; 5]) -> bool {
    in_round_rect(x, y, b[0], b[1], b[0] + b[2], b[1] + b[3], b[4])
}

fn color_at(x: f64, y: f64, paused: bool, lines: bool) -> Option<[u8; 3]> {
    if !in_box(x, y, [0.0, 0.0, 256.0, 256.0, 56.0]) {
        return None;
    }
    let white = [255, 255, 255];
    let bg = if paused { [120, 124, 138] } else { [0x0f, 0x76, 0x6e] };
    if in_box(x, y, [44.0, 56.0, 28.0, 144.0, 14.0]) {
        return Some(white);
    }
    if in_box(x, y, [92.0, 68.0, 120.0, 120.0, 22.0]) {
        if lines
            && (in_box(x, y, [114.0, 100.0, 76.0, 14.0, 7.0])
                || in_box(x, y, [114.0, 126.0, 52.0, 14.0, 7.0]))
        {
            return Some(bg);
        }
        return Some(white);
    }
    Some(bg)
}

/// Straight RGBA pixels for `tauri::image::Image`.
pub fn draw_icon_rgba(size: u32, paused: bool) -> Vec<u8> {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let step = 256.0 / size as f64;
    let lines = size > 16;
    for py in 0..size {
        for px in 0..size {
            let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
            for sy in 0..4 {
                for sx in 0..4 {
                    let x = (px as f64 + (sx as f64 + 0.5) / 4.0) * step;
                    let y = (py as f64 + (sy as f64 + 0.5) / 4.0) * step;
                    if let Some(c) = color_at(x, y, paused, lines) {
                        r += c[0] as u32;
                        g += c[1] as u32;
                        b += c[2] as u32;
                        a += 1;
                    }
                }
            }
            if a == 0 {
                continue;
            }
            let o = ((py * size + px) * 4) as usize;
            rgba[o] = (r as f64 / a as f64).round() as u8;
            rgba[o + 1] = (g as f64 / a as f64).round() as u8;
            rgba[o + 2] = (b as f64 / a as f64).round() as u8;
            rgba[o + 3] = ((a as f64 / 16.0) * 255.0).round() as u8;
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_dimensions_and_colors() {
        let on = draw_icon_rgba(32, false);
        assert_eq!(on.len(), 32 * 32 * 4);
        // Center-ish pixel should be opaque, top-left corner outside rounded rect transparent.
        assert_eq!(on[3], 0);
        let paused = draw_icon_rgba(32, true);
        assert_ne!(on, paused);
    }
}
