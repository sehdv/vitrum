//! Lightweight flex-style `GlassStack` (`HStack`/`VStack`) layout helper for glass UI chrome.

use crate::components::UiRect;

/// Primary layout axis for [`GlassStack`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackAxis {
    Horizontal,
    Vertical,
}

/// Cross-axis alignment inside a [`GlassStack`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CrossAlign {
    Start,
    #[default]
    Center,
    End,
    Stretch,
}

/// Computes packed child [`UiRect`]s along `axis` inside `container` with `padding`, `gap`, and `align`.
#[must_use]
pub fn layout_stack(
    container: UiRect,
    axis: StackAxis,
    align: CrossAlign,
    padding: f32,
    gap: f32,
    child_sizes: &[(f32, f32)],
) -> Vec<UiRect> {
    let pad = finite_pos(padding);
    let gap = finite_pos(gap);
    let inner_x = container.x + pad;
    let inner_y = container.y + pad;
    let inner_w = (container.width - 2.0 * pad).max(0.0);
    let inner_h = (container.height - 2.0 * pad).max(0.0);

    let mut out = Vec::with_capacity(child_sizes.len());
    let mut cursor = match axis {
        StackAxis::Horizontal => inner_x,
        StackAxis::Vertical => inner_y,
    };

    for &(rw, rh) in child_sizes {
        let w = finite_pos(rw);
        let h = finite_pos(rh);
        let rect = match axis {
            StackAxis::Horizontal => {
                let (cy, ch) = align_cross(inner_y, inner_h, h, align);
                let r = UiRect::new(cursor, cy, w, ch);
                cursor += w + gap;
                r
            }
            StackAxis::Vertical => {
                let (cx, cw) = align_cross(inner_x, inner_w, w, align);
                let r = UiRect::new(cx, cursor, cw, h);
                cursor += h + gap;
                r
            }
        };
        out.push(rect);
    }
    out
}

fn align_cross(origin: f32, avail: f32, size: f32, align: CrossAlign) -> (f32, f32) {
    match align {
        CrossAlign::Start => (origin, size),
        CrossAlign::Center => (origin + 0.5 * (avail - size), size),
        CrossAlign::End => (origin + (avail - size), size),
        CrossAlign::Stretch => (origin, avail),
    }
}

#[inline]
fn finite_pos(v: f32) -> f32 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_stack_packs_horizontal_and_vertical_with_cross_alignment() {
        let container = UiRect::new(10.0, 20.0, 300.0, 60.0);
        let rects = layout_stack(
            container,
            StackAxis::Horizontal,
            CrossAlign::Center,
            8.0,
            6.0,
            &[(40.0, 24.0), (80.0, 32.0)],
        );
        assert_eq!(rects.len(), 2);
        assert!((rects[0].x - 18.0).abs() < 1e-4);
        assert!((rects[0].y - 38.0).abs() < 1e-4);
        assert!((rects[1].x - 64.0).abs() < 1e-4);

        let stretched = layout_stack(
            container,
            StackAxis::Vertical,
            CrossAlign::Stretch,
            10.0,
            4.0,
            &[(0.0, 20.0)],
        );
        assert!((stretched[0].width - 280.0).abs() < 1e-4);
    }
}
