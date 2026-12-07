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

/// True when logical `(x, y)` inside `(width, height)` falls inside the edge handle hot zone.
pub fn is_in_hot_zone(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    edge: &str,
    length: &str,
    thickness: &str,
) -> bool {
    if x < 0.0 || x >= width || y < 0.0 || y >= height {
        return false;
    }
    let from_edge = if edge == "right" { width - 1.0 - x } else { x };
    let top = (height * (1.0 - handle_length_fraction(length))) / 2.0;
    from_edge <= handle_thickness_px(thickness).max(4.0) && y >= top && y <= height - top
}

/// True when logical `(x, y)` is within 40px of the handle edge and level with it vertically.
pub fn is_near_hot_zone(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    edge: &str,
    length: &str,
) -> bool {
    if x < 0.0 || x >= width || y < 0.0 || y >= height {
        return false;
    }
    let from_edge = if edge == "right" { width - 1.0 - x } else { x };
    let top = (height * (1.0 - handle_length_fraction(length))) / 2.0;
    from_edge <= 40.0 && y >= top && y <= height - top
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hot_zone_left_right_and_dimensions() {
        assert!(is_in_hot_zone(0.0, 500.0, 380.0, 1000.0, "left", "medium", "medium"));
        assert!(!is_in_hot_zone(10.0, 500.0, 380.0, 1000.0, "left", "medium", "medium"));
        assert!(!is_in_hot_zone(0.0, 50.0, 380.0, 1000.0, "left", "medium", "medium"));
        assert!(!is_in_hot_zone(0.0, 950.0, 380.0, 1000.0, "left", "medium", "medium"));

        assert!(is_in_hot_zone(379.0, 500.0, 380.0, 1000.0, "right", "medium", "medium"));
        assert!(!is_in_hot_zone(0.0, 500.0, 380.0, 1000.0, "right", "medium", "medium"));

        assert!(is_in_hot_zone(0.0, 200.0, 380.0, 1000.0, "left", "long", "medium"));
        assert!(!is_in_hot_zone(0.0, 350.0, 380.0, 1000.0, "left", "short", "medium"));
        assert!(is_in_hot_zone(8.0, 500.0, 380.0, 1000.0, "left", "medium", "thick"));
        assert!(!is_in_hot_zone(8.0, 500.0, 380.0, 1000.0, "left", "medium", "thin"));
    }
}
