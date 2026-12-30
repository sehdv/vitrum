//! Liquid-glass menu with submenus, check marks, separators and disabled items.

use crate::KeyCode;
use crate::components::{PointerEvent, UiRect, finite_or};
use crate::lens::LensSpec;
use crate::spring::SpringRect;

/// Open panels at most, the first one included.
const MAX_DEPTH: usize = 4;
/// Seconds on an item before its submenu opens.
const REST_SECS: f32 = 0.2;
/// Longest time a move towards a submenu keeps it open.
const AIM_SECS: f32 = 0.3;
const HIGHLIGHT_RADIUS: f32 = 8.0;

/// One row of a [`GlassMenu`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuItem {
    Action {
        id: u32,
        label: String,
        enabled: bool,
    },
    Check {
        id: u32,
        label: String,
        on: bool,
        enabled: bool,
    },
    Separator,
    Submenu {
        label: String,
        items: Vec<MenuItem>,
        enabled: bool,
    },
}

impl MenuItem {
    fn enabled(&self) -> bool {
        match self {
            Self::Action { enabled, .. }
            | Self::Check { enabled, .. }
            | Self::Submenu { enabled, .. } => *enabled,
            Self::Separator => false,
        }
    }

    fn label(&self) -> &str {
        match self {
            Self::Action { label, .. }
            | Self::Check { label, .. }
            | Self::Submenu { label, .. } => label,
            Self::Separator => "",
        }
    }
}

/// What an input did to a [`GlassMenu`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEvent {
    Nothing,
    /// The item with this id was chosen; all levels are closed.
    Activated(u32),
    /// The menu was dismissed without a choice.
    Closed,
}

/// One open level, for drawing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuPanel<'a> {
    pub bounds: UiRect,
    pub items: &'a [MenuItem],
    pub highlighted: Option<usize>,
    item_height: f32,
}

impl MenuPanel<'_> {
    /// Rectangle of item `index`.
    #[must_use]
    pub fn item_rect(&self, index: usize) -> Option<UiRect> {
        row_rect(self.bounds, self.items, self.item_height, index)
    }
}

#[derive(Debug, Clone, Copy)]
struct Level {
    bounds: UiRect,
    /// In every level but the last this is the submenu that is open.
    highlighted: Option<usize>,
}

/// A menu that opens at a point. Keys follow the WAI-ARIA menu pattern.
#[derive(Debug, Clone)]
pub struct GlassMenu {
    items: Vec<MenuItem>,
    item_height: f32,
    width: f32,
    within: UiRect,
    /// Open levels, empty while the menu is closed.
    levels: Vec<Level>,
    /// Last pointer position since opening.
    pointer: Option<[f32; 2]>,
    /// A move or press arrived since opening, so a release may activate.
    armed: bool,
    /// Seconds rested on a submenu item that is not open yet.
    rest: Option<f32>,
    /// Seconds the pointer has been on its way to an open submenu.
    aim: Option<f32>,
    highlight: Option<SpringRect>,
}

impl GlassMenu {
    /// Creates a closed menu. Panels are `width` wide, rows `item_height` high
    /// and separators a third of that. Submenus below the fourth level are
    /// disabled.
    #[must_use]
    pub fn new(mut items: Vec<MenuItem>, item_height: f32, width: f32) -> Self {
        limit_depth(&mut items, 1);
        Self {
            items,
            item_height: finite_or(item_height, 28.0).max(1.0),
            width: finite_or(width, 200.0).max(1.0),
            within: UiRect::new(0.0, 0.0, 0.0, 0.0),
            levels: Vec::new(),
            pointer: None,
            armed: false,
            rest: None,
            aim: None,
            highlight: None,
        }
    }

    /// Opens at `at` with nothing highlighted. An app that opens the menu from
    /// the keyboard sends [`KeyCode::Home`] next.
    ///
    /// Panels stay inside `within`: one that does not fit to the right opens to
    /// the left, one that does not fit below moves up. A panel higher than
    /// `within` starts at its top and runs past its bottom.
    pub fn open_at(&mut self, at: [f32; 2], within: UiRect) {
        self.close();
        self.within = within;
        let x = finite_or(at[0], within.x);
        let y = finite_or(at[1], within.y);
        let bounds = self.place(&self.items, x, x - self.width, y);
        self.levels.push(Level {
            bounds,
            highlighted: None,
        });
    }

    /// Closes all levels.
    pub fn close(&mut self) {
        self.levels.clear();
        self.pointer = None;
        self.armed = false;
        self.rest = None;
        self.aim = None;
        self.highlight = None;
    }

    #[must_use]
    pub fn is_open(&self) -> bool {
        !self.levels.is_empty()
    }

    /// Moving highlights, releasing activates and a press outside every panel
    /// closes. A release does nothing before the first move or press since
    /// [`Self::open_at`].
    pub fn on_pointer(&mut self, event: PointerEvent) -> MenuEvent {
        if !self.is_open() {
            return MenuEvent::Nothing;
        }
        let (x, y) = match event {
            PointerEvent::Move { x, y }
            | PointerEvent::Down { x, y }
            | PointerEvent::Up { x, y } => (x, y),
            PointerEvent::Leave => {
                let depth = self.levels.len() - 1;
                self.set_highlight(depth, None);
                self.pointer = None;
                self.rest = None;
                self.aim = None;
                self.sync();
                return MenuEvent::Nothing;
            }
        };
        if !x.is_finite() || !y.is_finite() {
            return MenuEvent::Nothing;
        }
        let out = match event {
            PointerEvent::Move { .. } => {
                self.armed = true;
                self.moved([x, y]);
                MenuEvent::Nothing
            }
            PointerEvent::Down { .. } => {
                self.armed = true;
                if self.hit([x, y]).is_some() {
                    MenuEvent::Nothing
                } else {
                    self.close();
                    MenuEvent::Closed
                }
            }
            _ => match self.hit([x, y]) {
                Some((depth, Some(index)))
                    if self.armed && self.items_at(depth)[index].enabled() =>
                {
                    self.rest = None;
                    self.aim = None;
                    self.set_highlight(depth, Some(index));
                    self.activate(depth, index, false)
                }
                _ => MenuEvent::Nothing,
            },
        };
        self.sync();
        out
    }

    /// Up and Down move and wrap, Home and End go to the ends, a character
    /// goes to the next item starting with it. Right opens a submenu, Left and
    /// Escape close one level (Escape also the menu), Enter and Space activate
    /// or open.
    pub fn on_key(&mut self, key: KeyCode) -> MenuEvent {
        if !self.is_open() {
            return MenuEvent::Nothing;
        }
        self.rest = None;
        self.aim = None;
        let depth = self.levels.len() - 1;
        let current = self.levels[depth].highlighted;
        let enabled: Vec<usize> = (0..self.items_at(depth).len())
            .filter(|&i| self.items_at(depth)[i].enabled())
            .collect();
        let after = enabled
            .iter()
            .copied()
            .find(|&i| current.is_none_or(|c| i > c));
        let out = match key {
            KeyCode::Down => {
                self.go(depth, after.or_else(|| enabled.first().copied()));
                MenuEvent::Nothing
            }
            KeyCode::Up => {
                let before = enabled
                    .iter()
                    .rev()
                    .copied()
                    .find(|&i| current.is_none_or(|c| i < c));
                self.go(depth, before.or_else(|| enabled.last().copied()));
                MenuEvent::Nothing
            }
            KeyCode::Home => {
                self.go(depth, enabled.first().copied());
                MenuEvent::Nothing
            }
            KeyCode::End => {
                self.go(depth, enabled.last().copied());
                MenuEvent::Nothing
            }
            KeyCode::Char(c) => {
                let items = self.items_at(depth);
                let split = after.map_or(0, |a| enabled.partition_point(|&i| i < a));
                let found = enabled[split..]
                    .iter()
                    .chain(&enabled[..split])
                    .copied()
                    .find(|&i| {
                        items[i]
                            .label()
                            .chars()
                            .next()
                            .is_some_and(|first| first.to_lowercase().eq(c.to_lowercase()))
                    });
                self.go(depth, found);
                MenuEvent::Nothing
            }
            // A submenu opened by the pointer has nothing highlighted yet.
            KeyCode::Right | KeyCode::Enter | KeyCode::Space if current.is_none() && depth > 0 => {
                self.go(depth, enabled.first().copied());
                MenuEvent::Nothing
            }
            KeyCode::Right => {
                if let Some(index) = current
                    && matches!(self.items_at(depth)[index], MenuItem::Submenu { .. })
                {
                    self.activate(depth, index, true);
                }
                MenuEvent::Nothing
            }
            KeyCode::Enter | KeyCode::Space => match current {
                Some(index) => self.activate(depth, index, true),
                None => MenuEvent::Nothing,
            },
            KeyCode::Left | KeyCode::Escape if depth > 0 => {
                self.levels.pop();
                MenuEvent::Nothing
            }
            KeyCode::Escape => {
                self.close();
                MenuEvent::Closed
            }
            _ => MenuEvent::Nothing,
        };
        self.sync();
        out
    }

    /// The open levels, the first one first. Empty while closed.
    #[must_use]
    pub fn panels(&self) -> Vec<MenuPanel<'_>> {
        self.levels
            .iter()
            .enumerate()
            .map(|(depth, level)| MenuPanel {
                bounds: level.bounds,
                items: self.items_at(depth),
                highlighted: level.highlighted,
                item_height: self.item_height,
            })
            .collect()
    }

    /// Advances the submenu delays and the highlight by `dt_secs`. Returns
    /// `true` while either still needs frames.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let dt = finite_or(dt_secs, 0.0).max(0.0);
        if let Some(aim) = self.aim.map(|t| t + dt) {
            self.aim = Some(aim);
            if aim >= AIM_SECS {
                self.aim = None;
                if let Some(p) = self.pointer {
                    self.hover(p);
                }
            }
        } else if let Some(rest) = self.rest.map(|t| t + dt) {
            self.rest = Some(rest);
            // The margin absorbs rounding in the sum of frame times.
            if rest >= REST_SECS - 1e-4 {
                self.rest = None;
                let depth = self.levels.len() - 1;
                if let Some(index) = self.levels[depth].highlighted {
                    self.open_submenu(depth, index);
                }
            }
        }
        self.sync();
        let sliding = self.highlight.as_mut().is_some_and(|h| h.step(dt_secs));
        sliding || self.rest.is_some() || self.aim.is_some()
    }

    /// One lens per open panel, then one for the highlighted row.
    #[must_use]
    pub fn lenses(&self) -> Vec<LensSpec> {
        let panel = |level: &Level| {
            let b = level.bounds;
            let mut lens = LensSpec::capsule(b.x, b.y, b.width, b.height);
            lens.corner_radius = lens.corner_radius.min(12.0);
            lens
        };
        let highlight = self.highlight.map(|h| {
            let mut lens = LensSpec::capsule(h.x.value, h.y.value, h.width.value, h.height.value);
            lens.corner_radius = lens.corner_radius.min(h.radius.value);
            lens
        });
        self.levels.iter().map(panel).chain(highlight).collect()
    }

    fn items_at(&self, depth: usize) -> &[MenuItem] {
        self.levels[..depth]
            .iter()
            .fold(&self.items, |items, level| {
                match level.highlighted.map(|i| &items[i]) {
                    Some(MenuItem::Submenu { items, .. }) => items,
                    _ => unreachable!("an open level hangs on a highlighted submenu"),
                }
            })
    }

    fn item_mut(&mut self, depth: usize, index: usize) -> &mut MenuItem {
        let mut items = &mut self.items;
        for level in &self.levels[..depth] {
            items = match level.highlighted.map(|i| &mut items[i]) {
                Some(MenuItem::Submenu { items, .. }) => items,
                _ => unreachable!("an open level hangs on a highlighted submenu"),
            };
        }
        &mut items[index]
    }

    fn place(&self, items: &[MenuItem], x: f32, flipped_x: f32, y: f32) -> UiRect {
        let w = self.within;
        let height = items.iter().map(|i| row_height(i, self.item_height)).sum();
        let x = if x + self.width <= w.x + w.width {
            x
        } else {
            flipped_x
        };
        UiRect::new(
            x.min(w.x + w.width - self.width).max(w.x),
            y.min(w.y + w.height - height).max(w.y),
            self.width,
            height,
        )
    }

    /// The deepest panel under `p` and the item there, if any.
    fn hit(&self, p: [f32; 2]) -> Option<(usize, Option<usize>)> {
        let depth = self.levels.iter().rposition(|l| contains(l.bounds, p))?;
        let items = self.items_at(depth);
        let bounds = self.levels[depth].bounds;
        let index = (0..items.len()).find(|&i| {
            row_rect(bounds, items, self.item_height, i).is_some_and(|r| contains(r, p))
        });
        Some((depth, index))
    }

    fn moved(&mut self, to: [f32; 2]) {
        let from = self.pointer.replace(to);
        if from == Some(to) {
            return;
        }
        let aiming = from.is_some_and(|from| {
            let Some((depth, index)) = self.hit(to) else {
                return false;
            };
            let parent = self.levels[depth];
            let Some(child) = self.levels.get(depth + 1).map(|l| l.bounds) else {
                return false;
            };
            let near = if child.x >= parent.bounds.x {
                child.x
            } else {
                child.x + child.width
            };
            // A start on the edge itself would make the triangle a line.
            index != parent.highlighted
                && from[0] != near
                && in_triangle(to, from, [near, child.y], [near, child.y + child.height])
        });
        if aiming {
            self.aim.get_or_insert(0.0);
        } else {
            self.aim = None;
            self.hover(to);
        }
    }

    /// Highlights what is under `p` and starts or keeps the submenu delay.
    fn hover(&mut self, p: [f32; 2]) {
        let Some((depth, index)) = self.hit(p) else {
            let last = self.levels.len() - 1;
            self.set_highlight(last, None);
            self.rest = None;
            return;
        };
        let index = index.filter(|&i| self.items_at(depth)[i].enabled());
        let same = self.levels[depth].highlighted == index && self.levels.len() == depth + 1;
        self.set_highlight(depth, index);
        let closed_submenu = self.levels.len() == depth + 1
            && index.is_some_and(|i| matches!(self.items_at(depth)[i], MenuItem::Submenu { .. }));
        self.rest = closed_submenu.then(|| self.rest.filter(|_| same).unwrap_or(0.0));
    }

    /// Highlights `index` at `depth`. Only the submenu that row opened stays
    /// open, with nothing highlighted in it.
    fn set_highlight(&mut self, depth: usize, index: Option<usize>) {
        let kept = usize::from(self.levels[depth].highlighted == index);
        self.levels.truncate(depth + 1 + kept);
        self.levels[depth].highlighted = index;
        if let Some(child) = self.levels.get_mut(depth + 1) {
            child.highlighted = None;
        }
    }

    /// Keyboard movement; `None` leaves the highlight where it is.
    fn go(&mut self, depth: usize, index: Option<usize>) {
        if index.is_some() {
            self.set_highlight(depth, index);
        }
    }

    fn activate(&mut self, depth: usize, index: usize, by_key: bool) -> MenuEvent {
        let id = match self.item_mut(depth, index) {
            MenuItem::Action {
                id, enabled: true, ..
            } => *id,
            MenuItem::Check {
                id,
                on,
                enabled: true,
                ..
            } => {
                *on = !*on;
                *id
            }
            _ => {
                self.open_submenu(depth, index);
                if by_key && let Some(child) = self.levels.get(depth + 1) {
                    let first = self.items_at(depth + 1).iter().position(MenuItem::enabled);
                    if child.highlighted.is_none() {
                        self.go(depth + 1, first);
                    }
                }
                return MenuEvent::Nothing;
            }
        };
        self.close();
        MenuEvent::Activated(id)
    }

    /// Opens the submenu at `index` of level `depth`, if it is one that is
    /// enabled and not open already.
    fn open_submenu(&mut self, depth: usize, index: usize) {
        if self.levels.len() > depth + 1 {
            return;
        }
        let parent = self.levels[depth].bounds;
        let siblings = self.items_at(depth);
        let MenuItem::Submenu {
            items,
            enabled: true,
            ..
        } = &siblings[index]
        else {
            return;
        };
        let Some(row) = row_rect(parent, siblings, self.item_height, index) else {
            return;
        };
        let bounds = self.place(items, parent.x + parent.width, parent.x - self.width, row.y);
        self.levels.push(Level {
            bounds,
            highlighted: None,
        });
    }

    /// Points the highlight lens at the deepest highlighted row.
    fn sync(&mut self) {
        let row = (0..self.levels.len()).rev().find_map(|depth| {
            let level = self.levels[depth];
            row_rect(
                level.bounds,
                self.items_at(depth),
                self.item_height,
                level.highlighted?,
            )
        });
        match (row, &mut self.highlight) {
            (Some(r), Some(h)) => h.set_target(r.x, r.y, r.width, r.height, HIGHLIGHT_RADIUS),
            (row, highlight) => {
                *highlight = row
                    .map(|r| SpringRect::new(r.x, r.y, r.width, r.height, HIGHLIGHT_RADIUS, 26.0));
            }
        }
    }
}

fn limit_depth(items: &mut [MenuItem], level: usize) {
    for item in items {
        if let MenuItem::Submenu { items, enabled, .. } = item {
            if level == MAX_DEPTH {
                *enabled = false;
                items.clear();
            } else {
                limit_depth(items, level + 1);
            }
        }
    }
}

fn row_height(item: &MenuItem, item_height: f32) -> f32 {
    if *item == MenuItem::Separator {
        item_height / 3.0
    } else {
        item_height
    }
}

fn row_rect(bounds: UiRect, items: &[MenuItem], item_height: f32, index: usize) -> Option<UiRect> {
    let item = items.get(index)?;
    let above: f32 = items[..index]
        .iter()
        .map(|i| row_height(i, item_height))
        .sum();
    Some(UiRect::new(
        bounds.x,
        bounds.y + above,
        bounds.width,
        row_height(item, item_height),
    ))
}

/// Left and top edges belong to the rectangle, so neighbouring rows never both do.
fn contains(r: UiRect, p: [f32; 2]) -> bool {
    p[0] >= r.x && p[0] < r.x + r.width && p[1] >= r.y && p[1] < r.y + r.height
}

fn in_triangle(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let side =
        |u: [f32; 2], v: [f32; 2]| (v[0] - u[0]) * (p[1] - u[1]) - (v[1] - u[1]) * (p[0] - u[0]);
    let d = [side(a, b), side(b, c), side(c, a)];
    d.iter().all(|&s| s >= 0.0) || d.iter().all(|&s| s <= 0.0)
}
