//! Logical client geometry for Run. Result height follows the native Design rows.
pub const WIDTH: f32 = 560.0;
pub const INITIAL_HEIGHT: f32 = 124.0;
pub const MAX_VISIBLE: usize = 5;

/// The search field is always in the same position. An empty notice uses one
/// row, and results below the cap are left to the existing scrolling pane.
pub fn height(result_count: usize, toolbar: u16, footer: u16, padding: u16, row: u16) -> f32 {
    let count = result_count.clamp(1, MAX_VISIBLE) as u16;
    f32::from(toolbar + footer + padding * 2 + count * row)
}

/// Preserve the top edge (and therefore the search field), even near the
/// taskbar. The list scrolls if not all desired rows fit in the work area.
pub fn outer_height(
    desired: f32,
    scale: f32,
    frame: i32,
    work_below: i32,
    current: i32,
) -> Option<i32> {
    if !scale.is_finite() || scale <= 0.0 || current <= 0 {
        return None;
    }
    let full = (desired * scale).ceil() as i32 + frame.max(0);
    // Don't shrink a window already dragged past the work area just because the
    // filter changed. Disallow further expansion beyond its current bottom.
    let target = full.min(work_below.max(current));
    (target > 0 && target != current).then_some(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn native(n: usize) -> f32 {
        height(n, 40, 28, 8, 40)
    }

    #[test]
    fn height_reserves_no_blank_desktop_panel() {
        assert_eq!(native(0), INITIAL_HEIGHT);
        assert_eq!(native(1), INITIAL_HEIGHT);
        assert_eq!(native(2), 164.0);
        assert_eq!(native(4), 244.0);
        assert_eq!(native(5), 284.0);
        assert_eq!(native(100), 284.0);
    }

    #[test]
    fn anchors_top_and_avoids_redundant_resizes() {
        assert_eq!(outer_height(native(0), 1.0, 30, 600, 154), None);
        assert_eq!(outer_height(native(2), 1.5, 40, 600, 226), Some(286));
        assert_eq!(outer_height(native(5), 1.5, 40, 250, 226), Some(250));
        assert_eq!(outer_height(native(4), 1.5, 40, 150, 226), None);
        assert_eq!(outer_height(native(1), 1.5, 40, 250, 466), Some(226));
        assert_eq!(outer_height(native(1), 0.0, 40, 250, 466), None);
    }
}
