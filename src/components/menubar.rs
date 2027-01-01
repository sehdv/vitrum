//! Liquid-glass menu bar: a row of titles that each open a [`GlassMenu`].

use crate::KeyCode;
use crate::components::{
    GlassMenu, MenuEvent, MenuItem, MenuPanel, PointerEvent, UiRect, finite_or,
};
use crate::lens::LensSpec;
use crate::spring::SpringRect;

const HIGHLIGHT_RADIUS: f32 = 8.0;

/// A menu bar. Keys follow the WAI-ARIA menubar pattern.
#[derive(Debug, Clone)]
pub struct GlassMenuBar {
    bounds: UiRect,
    /// Title, its width and its menu.
    menus: Vec<(String, f32, GlassMenu)>,
    /// Title the bar is on, `None` while the bar is left.
    current: Option<usize>,
    /// The menu of `current` is open.
    open: bool,
    /// A press opened the menu and the pointer has not left its title.
    click: bool,
    /// Last pointer position seen.
    pointer: Option<[f32; 2]>,
    highlight: Option<SpringRect>,
}

impl GlassMenuBar {
    /// Creates a bar at `bounds` from each menu's title, title width in pixels
    /// and items. Panels are `width` wide with rows `item_height` high.
    #[must_use]
    pub fn new(
        bounds: UiRect,
        menus: Vec<(String, f32, Vec<MenuItem>)>,
        item_height: f32,
        width: f32,
    ) -> Self {
        Self {
            bounds: UiRect::new(bounds.x, bounds.y, bounds.width, bounds.height),
            menus: menus
                .into_iter()
                .map(|(title, title_width, items)| {
                    let menu = GlassMenu::new(items, item_height, width);
                    (title, finite_or(title_width, 0.0).max(0.0), menu)
                })
                .collect(),
            current: None,
            open: false,
            click: false,
            pointer: None,
            highlight: None,
        }
    }

    /// A press on a title opens or closes its menu, moving over another title
    /// while one is open switches to it, and a press elsewhere closes and
    /// leaves the bar. `within` is where panels may go.
    pub fn on_pointer(&mut self, event: PointerEvent, within: UiRect) -> MenuEvent {
        let p = match event {
            PointerEvent::Move { x, y }
            | PointerEvent::Down { x, y }
            | PointerEvent::Up { x, y } => [x, y],
            PointerEvent::Leave => {
                self.pointer = None;
                if let Some(menu) = self.open_menu_mut() {
                    menu.on_pointer(event);
                }
                return MenuEvent::Nothing;
            }
        };
        if !p[0].is_finite() || !p[1].is_finite() {
            return MenuEvent::Nothing;
        }
        let title = (0..self.menus.len()).find(|&i| contains(self.title_bounds(i), p));
        let out = match event {
            PointerEvent::Down { .. } => {
                self.pointer = Some(p);
                // A release that never arrived must not swallow this one.
                self.click = false;
                // A menu answers `Closed` to a press outside all its panels.
                let outside = self.open_menu_mut().map(|menu| menu.on_pointer(event));
                match title {
                    _ if outside == Some(MenuEvent::Nothing) => MenuEvent::Nothing,
                    Some(i) if outside.is_none() || self.current != Some(i) => {
                        self.open(i, within);
                        self.click = true;
                        MenuEvent::Nothing
                    }
                    _ => {
                        self.leave();
                        outside.map_or(MenuEvent::Nothing, |_| MenuEvent::Closed)
                    }
                }
            }
            PointerEvent::Move { .. } => {
                // Windows repeats moves, which must not undo what keys did.
                if self.pointer.replace(p) == Some(p) {
                    return MenuEvent::Nothing;
                }
                self.click &= title == self.current;
                // A panel moved up over the bar hides the titles below it.
                let covered = self.panels().iter().any(|panel| contains(panel.bounds, p));
                match title {
                    Some(i) if self.open && !covered && self.current != Some(i) => {
                        self.open(i, within);
                    }
                    _ => {
                        if let Some(menu) = self.open_menu_mut() {
                            menu.on_pointer(event);
                        }
                    }
                }
                MenuEvent::Nothing
            }
            _ => {
                if std::mem::take(&mut self.click) && title == self.current {
                    MenuEvent::Nothing
                } else {
                    self.open_menu_mut()
                        .map_or(MenuEvent::Nothing, |menu| menu.on_pointer(event))
                }
            }
        };
        if matches!(out, MenuEvent::Activated(_)) {
            self.leave();
        }
        self.sync();
        out
    }

    /// Does nothing until the bar is entered with [`Self::activate`] or the
    /// pointer. An open menu gets the key first; Left on its first level and
    /// Right on anything but a submenu open the neighbouring menu. Without an
    /// open menu Left, Right, Home, End and characters move between titles,
    /// Down, Enter, Space and Up open and Escape leaves the bar.
    pub fn on_key(&mut self, key: KeyCode, within: UiRect) -> MenuEvent {
        let Some(current) = self.current else {
            return MenuEvent::Nothing;
        };
        let count = self.menus.len();
        let previous = (current + count - 1) % count;
        let next = (current + 1) % count;
        let mut out = MenuEvent::Nothing;
        if self.open {
            let panels = self.panels();
            let depth = panels.len() - 1;
            let item = panels[depth].highlighted.map(|i| &panels[depth].items[i]);
            let neighbour = match key {
                KeyCode::Left if depth == 0 => Some(previous),
                // In a submenu with nothing highlighted, Right enters it.
                KeyCode::Right
                    if !matches!(item, Some(MenuItem::Submenu { .. }))
                        && (depth == 0 || item.is_some()) =>
                {
                    Some(next)
                }
                _ => None,
            };
            if let Some(i) = neighbour {
                self.open_on(i, KeyCode::Home, within);
            } else if let Some(menu) = self.open_menu_mut() {
                out = menu.on_key(key);
                match out {
                    MenuEvent::Activated(_) => self.leave(),
                    MenuEvent::Closed => self.open = false,
                    MenuEvent::Nothing => {}
                }
            }
        } else {
            match key {
                KeyCode::Left => self.current = Some(previous),
                KeyCode::Right => self.current = Some(next),
                KeyCode::Home => self.current = Some(0),
                KeyCode::End => self.current = Some(count - 1),
                KeyCode::Char(c) => {
                    let starts = |i: &usize| {
                        let first = self.menus[*i].0.chars().next();
                        first.is_some_and(|first| first.to_lowercase().eq(c.to_lowercase()))
                    };
                    let found = (current + 1..=current + count)
                        .map(|i| i % count)
                        .find(starts);
                    self.current = found.or(self.current);
                }
                KeyCode::Down | KeyCode::Enter | KeyCode::Space => {
                    self.open_on(current, KeyCode::Home, within);
                }
                KeyCode::Up => self.open_on(current, KeyCode::End, within),
                KeyCode::Escape => {
                    self.leave();
                    out = MenuEvent::Closed;
                }
                _ => {}
            }
        }
        self.sync();
        out
    }

    /// For F10 or Alt: enters the bar on the first title without opening it,
    /// or closes everything and leaves the bar.
    pub fn activate(&mut self) {
        if self.current.is_some() {
            self.leave();
        } else if !self.menus.is_empty() {
            self.current = Some(0);
        }
        self.sync();
    }

    /// Index of the open menu.
    #[must_use]
    pub fn open_index(&self) -> Option<usize> {
        self.current.filter(|_| self.open)
    }

    /// Number of titles.
    #[must_use]
    pub fn count(&self) -> usize {
        self.menus.len()
    }

    /// Menu of the open title; `None` while closed.
    #[must_use]
    pub fn open_menu(&self) -> Option<&GlassMenu> {
        self.open_index().map(|i| &self.menus[i].2)
    }

    /// Index of the title the bar is on; `None` while the bar is left. Items
    /// are highlighted in [`Self::panels`].
    #[must_use]
    pub fn highlighted(&self) -> Option<usize> {
        self.current
    }

    /// Rectangle of title `index`, cut off at the bar's right edge. It has no
    /// width when nothing of it fits or there is no such title.
    #[must_use]
    pub fn title_bounds(&self, index: usize) -> UiRect {
        let b = self.bounds;
        let right = b.x + b.width;
        let before: f32 = self.menus.iter().take(index).map(|m| m.1).sum();
        let x = (b.x + before).min(right);
        let width = self.menus.get(index).map_or(0.0, |m| m.1);
        UiRect::new(x, b.y, width.min(right - x), b.height)
    }

    /// The open levels of the open menu, the first one first.
    #[must_use]
    pub fn panels(&self) -> Vec<MenuPanel<'_>> {
        self.open_index()
            .map_or_else(Vec::new, |i| self.menus[i].2.panels())
    }

    /// Advances the highlights and submenu delays by `dt_secs`. Returns `true`
    /// while either still needs frames.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let menu = self.open_menu_mut().is_some_and(|menu| menu.step(dt_secs));
        let sliding = self.highlight.as_mut().is_some_and(|h| h.step(dt_secs));
        menu || sliding
    }

    /// One lens for the bar, one under the current title if it shows, then
    /// those of the open menu.
    #[must_use]
    pub fn lenses(&self) -> Vec<LensSpec> {
        let b = self.bounds;
        let mut bar = LensSpec::capsule(b.x, b.y, b.width, b.height);
        bar.corner_radius = bar.corner_radius.min(12.0);
        let highlight = self.highlight.map(|h| {
            let mut lens = LensSpec::capsule(h.x.value, h.y.value, h.width.value, h.height.value);
            lens.corner_radius = lens.corner_radius.min(h.radius.value);
            lens
        });
        let menu = self.open_index().map(|i| self.menus[i].2.lenses());
        std::iter::once(bar)
            .chain(highlight)
            .chain(menu.into_iter().flatten())
            .collect()
    }

    fn open_menu_mut(&mut self) -> Option<&mut GlassMenu> {
        let i = self.open_index()?;
        Some(&mut self.menus[i].2)
    }

    /// Opens the menu of title `index` with nothing highlighted.
    fn open(&mut self, index: usize, within: UiRect) {
        self.leave();
        let at = [
            self.title_bounds(index).x,
            self.bounds.y + self.bounds.height,
        ];
        self.current = Some(index);
        self.open = true;
        self.menus[index].2.open_at(at, within);
    }

    /// Opens from the keyboard: `end` highlights the first or last item.
    fn open_on(&mut self, index: usize, end: KeyCode, within: UiRect) {
        self.open(index, within);
        self.menus[index].2.on_key(end);
    }

    /// Closes the open menu and leaves the bar.
    fn leave(&mut self) {
        if let Some(menu) = self.open_menu_mut() {
            menu.close();
        }
        self.current = None;
        self.open = false;
        self.click = false;
    }

    /// Points the highlight lens at the current title.
    fn sync(&mut self) {
        let title = self
            .current
            .map(|i| self.title_bounds(i))
            .filter(|r| r.width > 0.0);
        match (title, &mut self.highlight) {
            (Some(r), Some(h)) => h.set_target(r.x, r.y, r.width, r.height, HIGHLIGHT_RADIUS),
            (title, highlight) => {
                *highlight = title
                    .map(|r| SpringRect::new(r.x, r.y, r.width, r.height, HIGHLIGHT_RADIUS, 26.0));
            }
        }
    }
}

/// Left and top edges belong to the rectangle, as in [`GlassMenu`].
fn contains(r: UiRect, p: [f32; 2]) -> bool {
    p[0] >= r.x && p[0] < r.x + r.width && p[1] >= r.y && p[1] < r.y + r.height
}
