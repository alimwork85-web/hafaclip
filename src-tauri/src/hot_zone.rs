//! Hot-zone geometry and panel sizing constants matching `src/renderer/src/hotZone.js`.

pub const PREVIEW_SPACE: i32 = 500;
pub const WINDOW_SHADOW_PAD: i32 = 20;

pub fn handle_length_fraction(length: &str) -> f64 {
    match length {
        "short" => 0.2,
        "long" => 0.7,
        _ => 0.4,
    }
}

pub fn handle_thickness_px(thickness: &str) -> f64 {
    match thickness {
        "thin" => 3.0,
        "thick" => 9.0,
        _ => 5.0,
    }
}

pub fn panel_width_px(width: &str) -> i32 {
    match width {
        "narrow" => 320,
        "wide" => 420,
        _ => 360,
    }
}

/// Space kept between a top or bottom handle and the corner, so it stays clear of the corner's own buttons.
const HANDLE_MARGIN: f64 = 0.05;

/// The handle's top and bottom as fractions of the screen height.
fn handle_span(length: &str, position: &str) -> (f64, f64) {
    let len = handle_length_fraction(length);
    let top = match position {
        "top" => HANDLE_MARGIN,
        "bottom" => 1.0 - HANDLE_MARGIN - len,
        _ => (1.0 - len) / 2.0,
    };
    (top, top + len)
}

/// True when logical `(x, y)` inside `(width, height)` falls inside the edge handle hot zone.
#[allow(clippy::too_many_arguments)]
pub fn is_in_hot_zone(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    edge: &str,
    length: &str,
    thickness: &str,
    position: &str,
) -> bool {
    if x < 0.0 || x >= width || y < 0.0 || y >= height {
        return false;
    }
    let from_edge = if edge == "right" { width - 1.0 - x } else { x };
    let (top, bottom) = handle_span(length, position);
    from_edge <= handle_thickness_px(thickness).max(4.0) && y >= height * top && y <= height * bottom
}

/// True when logical `(x, y)` is within 40px of the handle edge and level with it vertically.
pub fn is_near_hot_zone(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    edge: &str,
    length: &str,
    position: &str,
) -> bool {
    if x < 0.0 || x >= width || y < 0.0 || y >= height {
        return false;
    }
    let from_edge = if edge == "right" { width - 1.0 - x } else { x };
    let (top, bottom) = handle_span(length, position);
    from_edge <= 40.0 && y >= height * top && y <= height * bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hot_zone_left_right_and_dimensions() {
        assert!(is_in_hot_zone(0.0, 500.0, 380.0, 1000.0, "left", "medium", "medium", "middle"));
        assert!(!is_in_hot_zone(10.0, 500.0, 380.0, 1000.0, "left", "medium", "medium", "middle"));
        assert!(!is_in_hot_zone(0.0, 50.0, 380.0, 1000.0, "left", "medium", "medium", "middle"));
        assert!(!is_in_hot_zone(0.0, 950.0, 380.0, 1000.0, "left", "medium", "medium", "middle"));

        assert!(is_in_hot_zone(379.0, 500.0, 380.0, 1000.0, "right", "medium", "medium", "middle"));
        assert!(!is_in_hot_zone(0.0, 500.0, 380.0, 1000.0, "right", "medium", "medium", "middle"));

        assert!(is_in_hot_zone(0.0, 200.0, 380.0, 1000.0, "left", "long", "medium", "middle"));
        assert!(!is_in_hot_zone(0.0, 350.0, 380.0, 1000.0, "left", "short", "medium", "middle"));
        assert!(is_in_hot_zone(8.0, 500.0, 380.0, 1000.0, "left", "medium", "thick", "middle"));
        assert!(!is_in_hot_zone(8.0, 500.0, 380.0, 1000.0, "left", "medium", "thin", "middle"));
    }

    #[test]
    fn hot_zone_follows_the_handle_position() {
        let at = |y, position| is_in_hot_zone(0.0, y, 380.0, 1000.0, "left", "short", "medium", position);
        assert!(at(100.0, "top") && !at(500.0, "top") && !at(900.0, "top"));
        assert!(at(900.0, "bottom") && !at(500.0, "bottom") && !at(100.0, "bottom"));
        assert!(at(500.0, "middle") && !at(100.0, "middle"));
        // The corners themselves stay free.
        assert!(!at(20.0, "top") && !at(980.0, "bottom"));
        assert!(is_near_hot_zone(30.0, 100.0, 380.0, 1000.0, "left", "short", "top"));
        assert!(!is_near_hot_zone(30.0, 500.0, 380.0, 1000.0, "left", "short", "top"));
    }
}
