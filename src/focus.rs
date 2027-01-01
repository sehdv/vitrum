//! Focus order, arrow movement, focus traps and the focus ring.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::{KeyCode, Modifiers};
use crate::lens::LensSpec;
use crate::spring::{Spring1D, SpringRect};

/// Identifier of a focusable element, chosen by the application.
pub type FocusId = u32;

const RING_GAP: f32 = 3.0;
const RING_OMEGA: f32 = 26.0;
/// Ring opacity at or below which nothing is drawn.
const INVISIBLE: f32 = 0.001;
/// Largest accepted coordinate or size, so that spring arithmetic stays finite.
const LIMIT: f32 = 1.0e7;

#[derive(Debug, Clone, Copy)]
struct Element {
    id: FocusId,
    bounds: UiRect,
    radius: f32,
}

#[derive(Debug, Clone)]
struct Trap {
    members: Vec<FocusId>,
    previous: Option<FocusId>,
}

/// Keeps the Tab order, the focused element and the ring lens around it.
#[derive(Debug, Clone)]
pub struct FocusManager {
    /// In Tab order, which is also the stacking order (last is topmost).
    elements: Vec<Element>,
    focused: Option<FocusId>,
    /// Place of an unregistered focused element, where Tab continues.
    resume: Option<usize>,
    traps: Vec<Trap>,
    /// Set by keyboard movement, cleared by a press.
    ring_shown: bool,
    ring: SpringRect,
    opacity: Spring1D,
}

impl Default for FocusManager {
    fn default() -> Self {
        Self::new()
    }
}

impl FocusManager {
    /// Creates a manager with no elements.
    #[must_use]
    pub fn new() -> Self {
        Self {
            elements: Vec::new(),
            focused: None,
            resume: None,
            traps: Vec::new(),
            ring_shown: false,
            ring: SpringRect::new(0.0, 0.0, 0.0, 0.0, 0.0, RING_OMEGA),
            opacity: Spring1D::new(0.0, RING_OMEGA),
        }
    }

    /// Registers an element or updates its rectangle; the order of first registration is the Tab order.
    pub fn register(&mut self, id: FocusId, bounds: UiRect, corner_radius: f32) {
        let limit = |v: f32| finite_or(v, 0.0).clamp(-LIMIT, LIMIT);
        let element = Element {
            id,
            bounds: UiRect::new(
                limit(bounds.x),
                limit(bounds.y),
                limit(bounds.width),
                limit(bounds.height),
            ),
            radius: limit(corner_radius).max(0.0),
        };
        match self.position(id) {
            Some(i) => self.elements[i] = element,
            None => self.elements.push(element),
        }
        self.update_ring();
    }

    /// Removes an element. If it was focused, the next Tab continues at its place.
    pub fn unregister(&mut self, id: FocusId) {
        let Some(i) = self.position(id) else {
            return;
        };
        self.elements.remove(i);
        if self.focused == Some(id) {
            self.focused = None;
            self.resume = Some(i);
        } else if let Some(place) = self.resume.as_mut().filter(|place| **place > i) {
            *place -= 1;
        }
        self.update_ring();
    }

    /// The focused element.
    #[must_use]
    pub fn focused(&self) -> Option<FocusId> {
        self.focused
    }

    /// Focuses an element by program, keeping the ring's visibility. Returns `false` if
    /// it is not registered or outside the active trap.
    pub fn focus(&mut self, id: FocusId) -> bool {
        let possible = self.position(id).is_some() && self.allowed(id);
        if possible {
            self.set_focus(Some(id));
        }
        possible
    }

    /// Clears the focus.
    pub fn blur(&mut self) {
        self.set_focus(None);
    }

    /// Tab, Shift+Tab. Returns the newly focused element when the key was used.
    pub fn on_key(&mut self, modifiers: Modifiers, key: KeyCode) -> Option<FocusId> {
        if key != KeyCode::Tab || modifiers.ctrl || modifiers.alt || modifiers.meta {
            return None;
        }
        self.tab(modifiers.shift)
    }

    /// Moves to the nearest element in the direction of an arrow key.
    pub fn move_towards(&mut self, key: KeyCode) -> Option<FocusId> {
        let [dx, dy] = match key {
            KeyCode::Up => [0.0, -1.0],
            KeyCode::Down => [0.0, 1.0],
            KeyCode::Left => [-1.0, 0.0],
            KeyCode::Right => [1.0, 0.0],
            _ => return None,
        };
        let Some(current) = self.focused.and_then(|id| self.position(id)) else {
            return self.tab(false);
        };
        let from = self.elements[current].bounds.center();
        let target = self
            .elements
            .iter()
            .filter(|e| self.allowed(e.id))
            .filter_map(|e| {
                let to = e.bounds.center();
                let [x, y] = [to[0] - from[0], to[1] - from[1]];
                let along = x * dx + y * dy;
                let sideways = (x * dy - y * dx).abs();
                (along > 0.0 && sideways <= along).then_some((e.id, along + 2.0 * sideways))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))?
            .0;
        self.ring_shown = true;
        self.set_focus(Some(target));
        Some(target)
    }

    /// A press focuses the topmost (last registered) element under the point and hides the ring.
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<FocusId> {
        let PointerEvent::Down { x, y } = event else {
            return None;
        };
        let hit = self
            .elements
            .iter()
            .rev()
            .find(|e| self.allowed(e.id) && e.bounds.hit_test(x, y, e.radius))
            .map(|e| e.id);
        self.ring_shown = false;
        if hit.is_some() || self.traps.is_empty() {
            self.set_focus(hit);
        } else {
            self.update_ring();
        }
        hit
    }

    /// Restricts the focus to `members` and focuses the first registered one in Tab order.
    pub fn push_trap(&mut self, members: &[FocusId]) {
        self.traps.push(Trap {
            members: members.to_vec(),
            previous: self.focused,
        });
        let first = self.elements.iter().find(|e| self.allowed(e.id));
        self.set_focus(first.map(|e| e.id));
    }

    /// Ends the innermost trap and restores the focus from before it.
    pub fn pop_trap(&mut self) {
        if let Some(trap) = self.traps.pop() {
            let previous = trap.previous.filter(|&id| self.position(id).is_some());
            self.set_focus(previous);
        }
    }

    /// Advances the ring by `dt_secs`. Returns `true` while animating.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let moving = self.ring.step(dt_secs);
        let fading = self.opacity.step(dt_secs);
        moving || fading
    }

    /// The focus ring, or `None` when fully invisible.
    #[must_use]
    pub fn ring_lens(&self) -> Option<LensSpec> {
        (self.opacity.value > INVISIBLE).then(|| LensSpec {
            x: self.ring.x.value,
            y: self.ring.y.value,
            width: self.ring.width.value.max(0.0),
            height: self.ring.height.value.max(0.0),
            corner_radius: self.ring.radius.value.max(0.0),
            opacity: self.opacity.value.min(1.0),
            refraction_boost: 1.6,
            rim_boost: 2.0,
            tint_rgba: [0.0; 4],
        })
    }

    fn position(&self, id: FocusId) -> Option<usize> {
        self.elements.iter().position(|e| e.id == id)
    }

    fn allowed(&self, id: FocusId) -> bool {
        self.traps.last().is_none_or(|t| t.members.contains(&id))
    }

    fn set_focus(&mut self, id: Option<FocusId>) {
        self.focused = id;
        self.resume = None;
        self.update_ring();
    }

    fn tab(&mut self, backwards: bool) -> Option<FocusId> {
        let n = self.elements.len();
        if n == 0 {
            return None;
        }
        let current = self.focused.and_then(|id| self.position(id));
        let start = match (current, self.resume) {
            (Some(i), _) if backwards => i + n - 1,
            (Some(i), _) => i + 1,
            (None, Some(place)) if backwards => place + n - 1,
            (None, Some(place)) => place,
            (None, None) if backwards => n - 1,
            (None, None) => 0,
        };
        let target = (0..n)
            .map(|k| if backwards { start + n - k } else { start + k })
            .map(|i| self.elements[i % n].id)
            .find(|&id| self.allowed(id))?;
        self.ring_shown = true;
        self.set_focus(Some(target));
        Some(target)
    }

    /// Aims the ring at the focused element, or fades it out in place.
    fn update_ring(&mut self) {
        let target = self
            .focused
            .filter(|_| self.ring_shown)
            .and_then(|id| self.position(id));
        let Some(i) = target else {
            self.opacity.set_target(0.0);
            return;
        };
        let Element { bounds, radius, .. } = self.elements[i];
        let [x, y] = [bounds.x - RING_GAP, bounds.y - RING_GAP];
        let width = bounds.width + 2.0 * RING_GAP;
        let height = bounds.height + 2.0 * RING_GAP;
        let radius = radius + RING_GAP;
        if self.opacity.value > INVISIBLE {
            self.ring.set_target(x, y, width, height, radius);
        } else {
            // Appearing: start at the element instead of gliding in from the last one.
            self.ring = SpringRect::new(x, y, width, height, radius, RING_OMEGA);
        }
        self.opacity.set_target(1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coordinates_are_limited_at_registration() {
        let mut m = FocusManager::new();
        let huge = UiRect::new(f32::MAX, -f32::MAX, f32::MAX, -1.0);
        m.register(1, huge, f32::MAX);
        let e = m.elements[0];
        assert_eq!(e.bounds, UiRect::new(LIMIT, -LIMIT, LIMIT, 0.0));
        assert_eq!(e.radius, LIMIT);
    }
}
