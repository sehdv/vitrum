//! Liquid-glass multi-line text area: editing, caret movement, selection and scrolling.

use crate::components::{GlassScrollArea, PaginationAxis, PointerEvent, UiRect, finite_or};
use crate::keybind::{KeyCode, Modifiers};
use crate::lens::LensSpec;
use crate::spring::Spring1D;
use crate::text_edit::{TextEdit, TextEvent};

const RADIUS: f32 = 12.0;
/// The scroll bar's strip, as [`GlassScrollArea`] places it: this wide, this far inside.
const BAR_WIDTH: f32 = 10.0;
const BAR_INSET: f32 = 2.0;
/// An x past the end of any line.
const FAR: f32 = 1e9;
const MULTI_CLICK_SECS: f32 = 0.5;
const MULTI_CLICK_PX: f32 = 4.0;

/// Where the app draws the characters of a [`GlassTextArea`]; only it has the font.
///
/// Points and rectangles are in content coordinates: from the area's left edge and the
/// top of the first line.
pub trait TextLayout {
    /// The caret before byte `offset`. Its height is the line height.
    fn caret(&self, offset: usize) -> UiRect;
    /// The offset nearest to `point`. For an x past the end of a line this is the last
    /// offset whose caret is drawn on that line. At a wrap, where one offset could be at
    /// the end of a line or the start of the next, `caret` shows it on one of them only.
    fn offset_at(&self, point: [f32; 2]) -> usize;
    /// The height of all lines.
    fn height(&self) -> f32;
}

/// What the held pointer is doing.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Grab {
    None,
    Text,
    Bar,
}

#[derive(Debug, Clone, Copy)]
struct Click {
    at: [f32; 2],
    offset: usize,
    count: u8,
    age: f32,
}

/// Multi-line glass text field. Characters go to [`TextEdit::type_char`] through
/// [`Self::edit_mut`], and every edit is followed by [`Self::text_changed`].
#[derive(Debug, Clone)]
pub struct GlassTextArea {
    bounds: UiRect,
    edit: TextEdit,
    scroll: GlassScrollArea,
    focused: bool,
    focus_spring: Spring1D,
    blink_clock: f32,
    /// The x that Up and Down keep, and the caret they left it at.
    goal: Option<(f32, usize)>,
    grab: Grab,
    hovers_bar: bool,
    click: Option<Click>,
}

impl GlassTextArea {
    /// An empty, unfocused area at `bounds` for at most `max_chars` characters.
    #[must_use]
    pub fn new(bounds: UiRect, max_chars: usize) -> Self {
        let bounds = UiRect::new(bounds.x, bounds.y, bounds.width, bounds.height);
        Self {
            bounds,
            edit: TextEdit::new("", max_chars, true),
            scroll: GlassScrollArea::new(bounds, [bounds.width, 0.0]),
            focused: false,
            focus_spring: Spring1D::new(0.0, 28.0),
            blink_clock: 0.0,
            goal: None,
            grab: Grab::None,
            hovers_bar: false,
            click: None,
        }
    }

    /// The text with its caret and selection, for drawing.
    #[must_use]
    pub fn edit(&self) -> &TextEdit {
        &self.edit
    }

    /// For typing, paste and cut. Call [`Self::text_changed`] afterwards.
    pub fn edit_mut(&mut self) -> &mut TextEdit {
        &mut self.edit
    }

    /// Follows the caret after an edit. `layout` must be of the new text.
    pub fn text_changed(&mut self, layout: &dyn TextLayout) {
        self.goal = None;
        self.click = None;
        self.reveal(layout);
    }

    /// Up, Down, PageUp, PageDown, Home and End move by visible lines, extending with
    /// Shift. Other keys are [`TextEdit::on_key`]; after [`TextEvent::Edited`] the app
    /// lays the text out and calls [`Self::text_changed`].
    pub fn on_key(&mut self, mods: Modifiers, key: KeyCode, layout: &dyn TextLayout) -> TextEvent {
        use KeyCode::{Down, End, Home, PageDown, PageUp, Up};
        if !self.focused {
            return TextEvent::Unchanged;
        }
        let plain = !(mods.ctrl || mods.alt || mods.meta);
        let vertical = matches!(key, Up | Down | PageUp | PageDown);
        if !vertical {
            self.goal = None;
        }
        let event = match key {
            _ if vertical && plain => self.move_lines(mods.shift, key, layout),
            _ if vertical => TextEvent::Unchanged,
            Home | End if plain => {
                let line = layout.caret(self.edit.caret());
                let x = if key == Home { 0.0 } else { FAR };
                let to = layout.offset_at([x, line.y + 0.5 * line.height]);
                self.move_caret(to, mods.shift)
            }
            _ => self.edit.on_key(mods, key),
        };
        match event {
            // The layout is still of the old text.
            TextEvent::Edited => {
                self.blink_clock = 0.0;
                self.click = None;
            }
            TextEvent::Moved => self.reveal(layout),
            TextEvent::Unchanged if plain && (vertical || matches!(key, Home | End)) => {
                self.reveal(layout);
            }
            TextEvent::Unchanged => {}
        }
        event
    }

    /// A press sets the caret (with `extend`, the end of the selection), a second one
    /// selects the word and a third the line; moving while pressed selects. A press
    /// outside takes the focus away. The scroll bar gets the events that are on it.
    pub fn on_pointer(
        &mut self,
        event: PointerEvent,
        extend: bool,
        layout: &dyn TextLayout,
    ) -> TextEvent {
        self.sync(layout);
        match event {
            PointerEvent::Down { x, y } => {
                if !self.bounds.hit_test(x, y, RADIUS) {
                    self.set_focused(false);
                    self.click = None;
                    self.grab = Grab::None;
                } else if self.on_bar(x, y) && !self.scroll.lenses().is_empty() {
                    // A faded bar leaves the press to the text.
                    self.set_focused(true);
                    self.click = None;
                    self.grab = Grab::Bar;
                    self.hovers_bar = true;
                    self.scroll.on_pointer(event);
                } else {
                    self.set_focused(true);
                    self.grab = Grab::Text;
                    return self.press([x, y], extend, layout);
                }
            }
            PointerEvent::Move { x, y } => match self.grab {
                Grab::Bar => {
                    self.scroll.on_pointer(event);
                }
                // A word or line stays selected while the hand shakes.
                Grab::Text if self.click.is_none_or(|c| c.count == 1) => {
                    if x.is_finite() && y.is_finite() {
                        let to = layout.offset_at(self.content_point([x, y]));
                        let moved = self.move_caret(to, true);
                        if moved == TextEvent::Moved {
                            self.goal = None;
                            self.reveal(layout);
                        }
                        return moved;
                    }
                }
                Grab::Text => {}
                // The event that leaves the bar is passed on too, to end the hover.
                Grab::None => {
                    let on = self.on_bar(x, y);
                    if on || self.hovers_bar {
                        self.scroll.on_pointer(event);
                    }
                    self.hovers_bar = on;
                }
            },
            PointerEvent::Up { x, y } => {
                if self.grab == Grab::Bar {
                    self.scroll.on_pointer(event);
                    self.hovers_bar = self.on_bar(x, y);
                }
                self.grab = Grab::None;
            }
            PointerEvent::Leave => {
                if self.hovers_bar || self.grab == Grab::Bar {
                    self.scroll.on_pointer(event);
                }
                self.hovers_bar = false;
                self.grab = Grab::None;
            }
        }
        TextEvent::Unchanged
    }

    /// Scrolls by the wheel; `false` when it cannot move that way.
    pub fn on_wheel(&mut self, delta: [f32; 2]) -> bool {
        self.scroll.on_wheel(delta)
    }

    /// How far the text is scrolled down.
    #[must_use]
    pub fn offset(&self) -> f32 {
        self.scroll.offset()[1]
    }

    /// Sets focus and restarts the caret blink on focus gain.
    pub fn set_focused(&mut self, focused: bool) {
        if focused && !self.focused {
            self.blink_clock = 0.0;
        }
        self.focused = focused;
        self.focus_spring
            .set_target(if focused { 1.0 } else { 0.0 });
    }

    /// Whether the caret is in the visible half of its blink.
    #[must_use]
    pub fn caret_visible(&self) -> bool {
        self.focused && self.blink_clock < 0.5
    }

    /// Advances the blink, focus and scrolling. Returns `true` while animating or focused.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let dt = finite_or(dt_secs, 0.0).max(0.0);
        if let Some(click) = &mut self.click {
            click.age += dt;
        }
        if self.focused {
            self.blink_clock = (self.blink_clock + dt.min(0.25)) % 1.0;
        }
        let scrolling = self.scroll.step(dt_secs);
        let focusing = self.focus_spring.step(dt.min(0.25));
        scrolling || focusing || self.focused
    }

    /// The area's lens and, when there is one, the scroll bar's.
    #[must_use]
    pub fn lenses(&self) -> Vec<LensSpec> {
        let f = self.focus_spring.value.clamp(0.0, 1.0);
        let UiRect {
            x,
            y,
            width,
            height,
        } = self.bounds;
        let mut lenses = vec![LensSpec {
            x,
            y,
            width: width.max(1.0),
            height: height.max(1.0),
            corner_radius: RADIUS.min(0.5 * width.min(height)),
            opacity: 1.0,
            refraction_boost: 1.1 + 0.45 * f,
            rim_boost: 1.15 + 0.65 * f,
            tint_rgba: [0.0, 0.0, 0.0, 0.0],
        }];
        lenses.extend(self.scroll.lenses());
        lenses
    }

    fn press(&mut self, at: [f32; 2], extend: bool, layout: &dyn TextLayout) -> TextEvent {
        let again = self.click.filter(|c| {
            !extend
                && c.count < 3
                && c.age <= MULTI_CLICK_SECS
                && (at[0] - c.at[0]).abs() <= MULTI_CLICK_PX
                && (at[1] - c.at[1]).abs() <= MULTI_CLICK_PX
        });
        let count = again.map_or(1, |c| c.count + 1);
        // A later press means the first one's place, even if the view has scrolled since.
        let offset = again.map_or_else(|| layout.offset_at(self.content_point(at)), |c| c.offset);
        self.click = (!extend).then_some(Click {
            at,
            offset,
            count,
            age: 0.0,
        });
        self.goal = None;
        let before = self.marks();
        self.edit.set_caret(offset, extend);
        if count == 2 {
            self.edit.select_word_at(offset);
        } else if count == 3 {
            let line = layout.caret(self.edit.caret());
            let y = line.y + 0.5 * line.height;
            self.edit.set_caret(layout.offset_at([0.0, y]), false);
            self.edit.set_caret(layout.offset_at([FAR, y]), true);
        }
        self.reveal(layout);
        self.moved_from(before)
    }

    /// Up, Down, PageUp or PageDown.
    fn move_lines(&mut self, extend: bool, key: KeyCode, layout: &dyn TextLayout) -> TextEvent {
        let at = self.edit.caret();
        let line = layout.caret(at);
        let x = match self.goal {
            Some((x, left)) if left == at => x,
            _ => finite_or(line.x, 0.0),
        };
        let up = matches!(key, KeyCode::Up | KeyCode::PageUp);
        let side = if up { -1.0 } else { 1.0 };
        let paged = matches!(key, KeyCode::PageUp | KeyCode::PageDown);
        let y = if paged && self.bounds.height >= line.height {
            line.y + 0.5 * line.height + side * self.bounds.height
        } else {
            // Just past the line's edge: the neighbour may be much lower than this line, and
            // the floor outlasts the rounding of a layout that works in larger numbers.
            let edge = if up { line.y } else { line.y + line.height };
            edge + side * (2.0 * f32::EPSILON * edge.abs()).max(1.0 / 256.0)
        };
        let before = self.marks();
        self.edit.set_caret(layout.offset_at([x, y]), extend);
        let reached = layout.caret(self.edit.caret()).y;
        let beyond = if up {
            reached < line.y
        } else {
            reached > line.y
        };
        if !beyond {
            // There is no line that way.
            let end = if up { 0 } else { self.edit.text().len() };
            self.edit.set_caret(end, extend);
        }
        self.goal = Some((x, self.edit.caret()));
        self.moved_from(before)
    }

    fn move_caret(&mut self, offset: usize, extend: bool) -> TextEvent {
        let before = self.marks();
        self.edit.set_caret(offset, extend);
        self.moved_from(before)
    }

    fn marks(&self) -> (usize, usize, usize) {
        let selection = self.edit.selection();
        (self.edit.caret(), selection.start, selection.end)
    }

    fn moved_from(&self, before: (usize, usize, usize)) -> TextEvent {
        if self.marks() == before {
            TextEvent::Unchanged
        } else {
            TextEvent::Moved
        }
    }

    fn content_point(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [x - self.bounds.x, y - self.bounds.y + self.offset()]
    }

    /// Tells the scroll area how long the text is now.
    fn sync(&mut self, layout: &dyn TextLayout) {
        self.scroll
            .set_content([self.bounds.width, layout.height()]);
    }

    /// Scrolls the caret line into view and restarts the blink.
    fn reveal(&mut self, layout: &dyn TextLayout) {
        self.blink_clock = 0.0;
        self.sync(layout);
        let line = layout.caret(self.edit.caret());
        if line.y.is_finite() && line.height.is_finite() {
            self.scroll
                .reveal(UiRect::new(0.0, line.y, 0.0, line.height));
        }
    }

    fn on_bar(&self, x: f32, y: f32) -> bool {
        let Some(thumb) = self.scroll.thumb(PaginationAxis::Vertical) else {
            return false;
        };
        let right = thumb.x + thumb.width;
        let UiRect { y: top, height, .. } = self.bounds;
        (right - BAR_WIDTH..=right).contains(&x)
            && (top + BAR_INSET..=top + height - BAR_INSET).contains(&y)
    }
}
