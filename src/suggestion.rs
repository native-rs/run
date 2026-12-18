use native_ui::{Control, Interaction, Paint, Theme};

/// Deliberately use the height of a launcher suggestion rather than
/// double-click file rows (two-line 54 / 44). The help line remains visible.
pub(crate) fn height(theme: Theme, visible: usize) -> f32 {
    let m = theme.metrics;
    crate::layout::height(
        visible,
        m.toolbar_height,
        m.compact_height,
        m.gap_sm,
        m.roomy_row_height,
    )
}

/// Use the same state-aware paint as SDK List; selection must not affect layout.
pub(crate) fn suggestion_paint(theme: Theme, selected: bool, hover: bool, keyboard: bool) -> Paint {
    theme.paint(
        Control::Row,
        Interaction {
            selected,
            hovered: hover,
            keyboard_focus: keyboard,
            ..Default::default()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sdk_metrics_preserve_verified_default_window_geometry() {
        assert_eq!(crate::layout::WIDTH, 560.);
        for t in [Theme::LIGHT, Theme::DARK] {
            assert_eq!(t.metrics.button_height, 32);
            assert_eq!(t.metrics.window_radius, 8);
            assert_eq!(
                (t.typography.body_size, t.typography.secondary_size),
                (13, 12)
            );
            assert_eq!(
                [0, 1, 2, 3, 4, 5, 50].map(|n| height(t, n)),
                [124., 124., 164., 204., 244., 284., 284.]
            );
        }
    }

    #[test]
    fn inactive_hover_selected_and_keyboard_use_shared_paint() {
        for t in [Theme::LIGHT, Theme::DARK] {
            let paint = |s, h, k| suggestion_paint(t, s, h, k);
            assert_ne!(
                paint(false, false, false).fill,
                paint(false, true, false).fill
            );
            assert_ne!(
                paint(false, false, false).fill,
                paint(true, false, false).fill
            );
            assert_eq!(paint(true, false, true).focus, Some(t.colors.focus));
            assert_eq!(paint(true, false, false).focus, None);
            assert_eq!(paint(false, false, false).text, t.colors.ink);
            assert_eq!(paint(false, false, false).muted, t.colors.muted);
        }
    }
}
