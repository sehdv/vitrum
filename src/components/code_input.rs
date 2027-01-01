//! Liquid-glass one-time code input with one lens per box.

use std::f32::consts::TAU;
use std::fmt;

use crate::KeyCode;
use crate::components::{PointerEvent, UiRect};
use crate::lens::LensSpec;

const MAX_DIGITS: usize = 12;
const SHAKE_SECS: f32 = 0.4;
/// Peaks just under this, leaving room in the 8 px limit for the 1 px lens floor.
const SHAKE_PX: f32 = 7.0;

/// A code typed into separate boxes. The code is a secret: `Debug` leaves it out.
#[derive(Clone)]
pub struct GlassCodeInput {
    bounds: UiRect,
    cells: Vec<Option<char>>,
    letters: bool,
    focused: usize,
    /// Seconds of shaking left.
    shake: f32,
}

impl GlassCodeInput {
    /// Creates `digits` empty boxes (1 to 12) sharing `bounds`. With `letters`,
    /// ASCII letters are accepted too.
    #[must_use]
    pub fn new(bounds: UiRect, digits: usize, letters: bool) -> Self {
        Self {
            bounds: UiRect::new(bounds.x, bounds.y, bounds.width, bounds.height),
            cells: vec![None; digits.clamp(1, MAX_DIGITS)],
            letters,
            focused: 0,
            shake: 0.0,
        }
    }

    /// Types a character or edits at the focused box. Returns the code when the
    /// key makes a full code that was not there before.
    ///
    /// Modifiers are not seen here, so do not pass on shortcuts such as Ctrl+V.
    pub fn on_key(&mut self, key: KeyCode) -> Option<String> {
        let last = self.cells.len() - 1;
        match key {
            KeyCode::Char(c) => {
                let c = self.accept(c)?;
                let before = self.full_code();
                self.cells[self.focused] = Some(c);
                self.focused = (self.focused + 1).min(last);
                return self
                    .full_code()
                    .filter(|code| before.as_ref() != Some(code));
            }
            KeyCode::Backspace => {
                if self.cells[self.focused].is_none() {
                    self.focused = self.focused.saturating_sub(1);
                }
                self.cells[self.focused] = None;
            }
            KeyCode::Delete => self.cells[self.focused] = None,
            KeyCode::Left => self.focused = self.focused.saturating_sub(1),
            KeyCode::Right => self.focused = (self.focused + 1).min(last),
            KeyCode::Home => self.focused = 0,
            KeyCode::End => self.focused = last,
            _ => {}
        }
        None
    }

    /// Pastes `text` without its whitespace and hyphens: from the first box if
    /// it can fill them all, otherwise from the focused one. Text with any other
    /// character that is not allowed changes nothing. Returns the code as
    /// [`Self::on_key`] does.
    pub fn paste(&mut self, text: &str) -> Option<String> {
        let chars = text
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .map(|c| self.accept(c))
            .collect::<Option<Vec<_>>>()?;
        let len = self.cells.len();
        let start = if chars.len() >= len { 0 } else { self.focused };
        let before = self.full_code();
        for (cell, &c) in self.cells[start..].iter_mut().zip(&chars) {
            *cell = Some(c);
        }
        self.focused = (start + chars.len()).min(len - 1);
        self.full_code()
            .filter(|code| before.as_ref() != Some(code))
    }

    /// Focuses the box under a press. Returns `true` if a box was pressed.
    pub fn on_pointer(&mut self, event: PointerEvent) -> bool {
        let PointerEvent::Down { x, y } = event else {
            return false;
        };
        let hit = (0..self.cells.len()).find(|&i| {
            let cell = self.cell_bounds(i);
            cell.hit_test(x, y, corner_radius(cell))
        });
        if let Some(i) = hit {
            self.focused = i;
        }
        hit.is_some()
    }

    /// The characters typed so far, in box order, empty boxes left out.
    #[must_use]
    pub fn code(&self) -> String {
        self.cells.iter().flatten().collect()
    }

    /// The character in box `i`.
    #[must_use]
    pub fn cell(&self, i: usize) -> Option<char> {
        self.cells.get(i).copied().flatten()
    }

    /// Where box `i` rests (shaking not included); empty for a box that does
    /// not exist.
    #[must_use]
    pub fn cell_bounds(&self, i: usize) -> UiRect {
        let UiRect {
            x,
            y,
            width,
            height,
        } = self.bounds;
        let count = self.cells.len();
        if i >= count {
            return UiRect::new(x, y, 0.0, 0.0);
        }
        let gap = (width / (8 * count) as f32).min(8.0);
        let cell = (width - gap * (count - 1) as f32) / count as f32;
        UiRect::new(x + i as f32 * (cell + gap), y, cell, height)
    }

    /// Index of the focused box.
    #[must_use]
    pub fn focused(&self) -> usize {
        self.focused
    }

    /// Empties all boxes, focuses the first and stops any shaking.
    pub fn clear(&mut self) {
        self.cells.fill(None);
        self.focused = 0;
        self.shake = 0.0;
    }

    /// Empties the boxes like [`Self::clear`] and shakes them: the code was wrong.
    pub fn reject(&mut self) {
        self.clear();
        self.shake = SHAKE_SECS;
    }

    /// Advances the shake by `dt_secs`. Returns `true` while shaking.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if dt_secs.is_finite() && dt_secs > 0.0 {
            self.shake = (self.shake - dt_secs).max(0.0);
        }
        self.shake > 0.0
    }

    /// One [`LensSpec`] per box; the focused one refracts and shines more.
    #[must_use]
    pub fn lenses(&self) -> Vec<LensSpec> {
        let left = self.shake / SHAKE_SECS;
        // Three swings that die down.
        let offset = SHAKE_PX * left * (3.0 * TAU * (1.0 - left)).sin();
        (0..self.cells.len())
            .map(|i| {
                let cell = self.cell_bounds(i);
                let focused = i == self.focused;
                LensSpec {
                    x: cell.x + offset,
                    y: cell.y,
                    width: cell.width.max(1.0),
                    height: cell.height.max(1.0),
                    corner_radius: corner_radius(cell),
                    opacity: 1.0,
                    refraction_boost: if focused { 1.55 } else { 1.1 },
                    rim_boost: if focused { 1.8 } else { 1.15 },
                    tint_rgba: [0.0, 0.0, 0.0, 0.0],
                }
            })
            .collect()
    }

    fn accept(&self, c: char) -> Option<char> {
        (c.is_ascii_digit() || (self.letters && c.is_ascii_alphabetic()))
            .then(|| c.to_ascii_uppercase())
    }

    fn full_code(&self) -> Option<String> {
        self.cells.iter().copied().collect()
    }
}

impl fmt::Debug for GlassCodeInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GlassCodeInput")
            .field("bounds", &self.bounds)
            .field("digits", &self.cells.len())
            .field("letters", &self.letters)
            .field("focused", &self.focused)
            .finish_non_exhaustive()
    }
}

fn corner_radius(cell: UiRect) -> f32 {
    0.25 * cell.width.min(cell.height)
}
