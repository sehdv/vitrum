//! Stacked dismissible liquid-glass notification queue with spring reflow.

use crate::components::{PointerEvent, UiRect, finite_or};
use crate::keybind::KeyCode;
use crate::lens::LensSpec;
use crate::spring::Spring1D;

/// Unique handle identifying an active notification in [`GlassNotificationStack`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NotificationId(pub u64);

#[derive(Debug, Clone)]
struct NotificationItem {
    id: NotificationId,
    ttl_secs: f32,
    y_spring: Spring1D,
    alpha_spring: Spring1D,
    dismissing: bool,
}

/// Vertical stack of spring-animated glass notifications with auto-expiry and click-to-dismiss.
#[derive(Debug, Clone)]
pub struct GlassNotificationStack {
    anchor: [f32; 2],
    card_width: f32,
    card_height: f32,
    gap: f32,
    max_visible: usize,
    next_id: u64,
    items: Vec<NotificationItem>,
    highlight: Option<NotificationId>,
}

impl GlassNotificationStack {
    /// Creates a notification stack anchored at top-left `anchor`.
    #[must_use]
    pub fn new(anchor: [f32; 2], card_width: f32, card_height: f32, max_visible: usize) -> Self {
        Self {
            anchor: [finite_or(anchor[0], 0.0), finite_or(anchor[1], 0.0)],
            card_width: finite_or(card_width, 320.0).clamp(120.0, 800.0),
            card_height: finite_or(card_height, 64.0).clamp(32.0, 240.0),
            gap: 10.0,
            max_visible: max_visible.clamp(1, 8),
            next_id: 1,
            items: Vec::new(),
            highlight: None,
        }
    }

    /// Pushes a new notification with `ttl_secs` lifetime and returns its [`NotificationId`].
    pub fn push(&mut self, ttl_secs: f32) -> NotificationId {
        let id = NotificationId(self.next_id);
        self.next_id += 1;
        let ttl = finite_or(ttl_secs, 4.0).clamp(0.2, 60.0);
        let mut alpha = Spring1D::new(0.0, 22.0);
        alpha.set_target(1.0);
        self.items.insert(
            0,
            NotificationItem {
                id,
                ttl_secs: ttl,
                y_spring: Spring1D::new(self.anchor[1] - self.card_height, 24.0),
                alpha_spring: alpha,
                dismissing: false,
            },
        );
        if self.items.len() > self.max_visible {
            self.items.truncate(self.max_visible);
        }
        self.retarget_y();
        id
    }

    /// Marks `id` for smooth dismissal.
    pub fn dismiss(&mut self, id: NotificationId) -> bool {
        let Some(item) = self.items.iter_mut().find(|i| i.id == id) else {
            return false;
        };
        item.dismissing = true;
        item.alpha_spring.set_target(0.0);
        true
    }

    /// Clicking a notification dismisses it and returns its [`NotificationId`].
    pub fn on_pointer(&mut self, event: PointerEvent) -> Option<NotificationId> {
        let PointerEvent::Down { x, y } = event else {
            return None;
        };
        let hit_id = self
            .items
            .iter()
            .find(|i| {
                !i.dismissing
                    && UiRect::new(
                        self.anchor[0],
                        i.y_spring.value,
                        self.card_width,
                        self.card_height,
                    )
                    .hit_test(x, y, 14.0)
            })
            .map(|i| i.id)?;
        self.dismiss(hit_id);
        Some(hit_id)
    }

    /// The notification the keyboard is on, unless it has since been dismissed.
    #[must_use]
    pub fn highlighted(&self) -> Option<NotificationId> {
        let id = self.highlight?;
        self.items
            .iter()
            .any(|i| i.id == id && !i.dismissing)
            .then_some(id)
    }

    /// Ids of the live cards, top first, without those that are fading out.
    #[must_use = "iterators are lazy"]
    pub fn ids(&self) -> impl Iterator<Item = NotificationId> + '_ {
        self.items.iter().filter(|i| !i.dismissing).map(|i| i.id)
    }

    /// Up, Down, Home and End move the highlight; Delete and Escape dismiss the
    /// highlighted notification and return its [`NotificationId`].
    pub fn on_key(&mut self, key: KeyCode) -> Option<NotificationId> {
        let live: Vec<_> = self
            .items
            .iter()
            .filter(|i| !i.dismissing)
            .map(|i| i.id)
            .collect();
        let last = live.len().checked_sub(1)?;
        let at = live.iter().position(|&id| Some(id) == self.highlight);
        let next = at.map_or(0, |i| if i == last { 0 } else { i + 1 });
        match key {
            KeyCode::Down => self.highlight = Some(live[next]),
            KeyCode::Up => {
                let prev = at.and_then(|i| i.checked_sub(1)).unwrap_or(last);
                self.highlight = Some(live[prev]);
            }
            KeyCode::Home => self.highlight = Some(live[0]),
            KeyCode::End => self.highlight = Some(live[last]),
            KeyCode::Delete | KeyCode::Escape => {
                let id = live[at?];
                self.dismiss(id);
                self.highlight = (last > 0).then_some(live[next]);
                return Some(id);
            }
            _ => {}
        }
        None
    }

    /// Advances lifetimes and springs by `dt_secs`. Returns `true` while any item is active.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let dt = finite_or(dt_secs, 0.0).clamp(0.0, 0.25);
        for item in &mut self.items {
            if !item.dismissing {
                item.ttl_secs -= dt;
                if item.ttl_secs <= 0.0 {
                    item.dismissing = true;
                    item.alpha_spring.set_target(0.0);
                }
            }
            item.y_spring.step(dt);
            item.alpha_spring.step(dt);
        }
        let before = self.items.len();
        self.items
            .retain(|i| !(i.dismissing && i.alpha_spring.value <= 0.02));
        if self.items.len() != before {
            self.retarget_y();
        }
        !self.items.is_empty()
    }

    /// Number of currently live notifications.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Returns `true` if the stack has no active notifications.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Emits GPU [`LensSpec`]s for all visible notifications.
    #[must_use]
    pub fn lenses(&self) -> Vec<LensSpec> {
        self.items
            .iter()
            .map(|i| LensSpec {
                x: self.anchor[0],
                y: i.y_spring.value,
                width: self.card_width,
                height: self.card_height,
                corner_radius: 14.0,
                opacity: i.alpha_spring.value.clamp(0.0, 1.0),
                refraction_boost: 1.25,
                rim_boost: 1.35,
                tint_rgba: [0.0, 0.0, 0.0, 0.0],
            })
            .collect()
    }

    fn retarget_y(&mut self) {
        for (idx, item) in self.items.iter_mut().enumerate() {
            let y = self.anchor[1] + idx as f32 * (self.card_height + self.gap);
            item.y_spring.set_target(y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_stack_pushes_expires_and_dismisses() {
        let mut stack = GlassNotificationStack::new([20.0, 20.0], 300.0, 60.0, 3);
        let a = stack.push(0.5);
        let b = stack.push(5.0);
        assert_eq!(stack.len(), 2);
        assert_ne!(a, b);

        // Advance past a's TTL + fade-out
        for _ in 0..10 {
            stack.step(0.1);
        }
        assert_eq!(stack.len(), 1);
        assert_eq!(stack.lenses().len(), 1);
    }
}
