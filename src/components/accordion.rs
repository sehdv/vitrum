//! Stacked expandable liquid-glass accordion sections with spring height transitions.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::spring::Spring1D;

/// Single section inside a [`GlassAccordion`].
#[derive(Debug, Clone)]
struct AccordionSection {
    header_height: f32,
    content_height: f32,
    expanded: bool,
    open_amount: Spring1D,
}

/// Multi-section expandable glass accordion with single- or multi-open behavior.
#[derive(Debug, Clone)]
pub struct GlassAccordion {
    origin_x: f32,
    origin_y: f32,
    width: f32,
    gap: f32,
    allow_multiple: bool,
    sections: Vec<AccordionSection>,
    highlighted: usize,
}

impl GlassAccordion {
    /// Creates an accordion at `(x, y)` with `width` and `section_specs = [(header_h, content_h)]`.
    #[must_use]
    pub fn new(
        x: f32,
        y: f32,
        width: f32,
        gap: f32,
        allow_multiple: bool,
        section_specs: &[(f32, f32)],
    ) -> Self {
        let sections = section_specs
            .iter()
            .map(|&(hh, ch)| AccordionSection {
                header_height: finite_or(hh, 36.0).max(20.0),
                content_height: finite_or(ch, 80.0).max(0.0),
                expanded: false,
                open_amount: Spring1D::new(0.0, 22.0),
            })
            .collect();
        Self {
            origin_x: finite_or(x, 0.0),
            origin_y: finite_or(y, 0.0),
            width: finite_or(width, 280.0).max(40.0),
            gap: finite_or(gap, 8.0).max(0.0),
            allow_multiple,
            sections,
            highlighted: 0,
        }
    }

    /// Toggles section `index`. Returns the new expanded state if `index` is valid.
    pub fn toggle(&mut self, index: usize) -> Option<bool> {
        if index >= self.sections.len() {
            return None;
        }
        let next = !self.sections[index].expanded;
        if !self.allow_multiple && next {
            for (i, sec) in self.sections.iter_mut().enumerate() {
                if i != index {
                    sec.expanded = false;
                    sec.open_amount.set_target(0.0);
                }
            }
        }
        self.highlighted = index;
        self.sections[index].expanded = next;
        self.sections[index]
            .open_amount
            .set_target(if next { 1.0 } else { 0.0 });
        Some(next)
    }

    /// Whether section `index` is expanded, not how far it has animated; `None` past the end.
    #[must_use]
    pub fn is_expanded(&self, index: usize) -> Option<bool> {
        self.sections.get(index).map(|sec| sec.expanded)
    }

    /// Handles clicks on section headers, returning `Some(toggled_index)` if a header was clicked.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<usize> {
        let PointerEvent::Down { x, y } = event else {
            return None;
        };
        let rects = self.section_rects();
        for (i, (_, header_rect)) in rects.iter().enumerate() {
            if header_rect.hit_test(x, y, 8.0) {
                self.toggle(i);
                return Some(i);
            }
        }
        None
    }

    /// The row Space and Enter toggle: the one last toggled or moved to, else the first.
    #[must_use]
    pub fn highlighted(&self) -> usize {
        self.highlighted
    }

    /// Up, Down, Home and End move the highlight; Space and Enter toggle it and
    /// return `Some(toggled_index)` like [`Self::on_pointer`].
    pub fn on_key(&mut self, key: KeyCode) -> Option<usize> {
        let last = self.sections.len().checked_sub(1)?;
        let row = self.highlighted;
        match key {
            KeyCode::Up => self.highlighted = row.checked_sub(1).unwrap_or(last),
            KeyCode::Down => self.highlighted = if row < last { row + 1 } else { 0 },
            KeyCode::Home => self.highlighted = 0,
            KeyCode::End => self.highlighted = last,
            KeyCode::Space | KeyCode::Enter => return self.toggle(row).map(|_| row),
            _ => {}
        }
        None
    }

    /// Advances all section springs by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let mut moving = false;
        for sec in &mut self.sections {
            if sec.open_amount.step(dt_secs) {
                moving = true;
            }
        }
        moving
    }

    /// Returns `(full_section_rect, header_rect)` for every section in layout order.
    #[must_use]
    pub fn section_rects(&self) -> Vec<(UiRect, UiRect)> {
        let mut out = Vec::with_capacity(self.sections.len());
        let mut y = self.origin_y;
        for sec in &self.sections {
            let h = sec.header_height + sec.content_height * sec.open_amount.value.clamp(0.0, 1.0);
            let full = UiRect::new(self.origin_x, y, self.width, h);
            let header = UiRect::new(self.origin_x, y, self.width, sec.header_height);
            out.push((full, header));
            y += h + self.gap;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accordion_single_mode_collapses_previous_section_on_toggle() {
        let mut acc =
            GlassAccordion::new(0.0, 0.0, 260.0, 6.0, false, &[(36.0, 100.0), (36.0, 80.0)]);
        assert_eq!(acc.toggle(0), Some(true));
        for _ in 0..90 {
            acc.step(1.0 / 60.0);
        }
        assert!(acc.section_rects()[0].0.height > 130.0);

        assert_eq!(acc.toggle(1), Some(true));
        for _ in 0..90 {
            acc.step(1.0 / 60.0);
        }
        assert!(acc.section_rects()[0].0.height < 40.0);
        assert!(acc.section_rects()[1].0.height > 110.0);
    }
}
