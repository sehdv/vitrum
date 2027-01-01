//! Content that scrolls in two directions, with bars on the liquid-glass lenses.

use crate::KeyCode;
use crate::components::pagination::PaginationAxis;
use crate::components::{PointerEvent, UiRect, finite_or};
use crate::lens::LensSpec;
use crate::scroll::Scroller;

/// Gap between a bar and the edge of the view.
const INSET: f32 = 2.0;
const THIN: f32 = 6.0;
/// Width under the pointer, and of the strip that reacts to it.
const WIDE: f32 = 10.0;
const MIN_THUMB: f32 = 24.0;
const LINE: f32 = 40.0;
/// Seconds after the last movement until the bars start to fade, and the length of the fade.
const SHOWN: f32 = 1.0;
const FADE: f32 = 0.2;
const MAX_CONTENT: f32 = 1e9;

#[derive(Debug, Clone, Copy)]
enum Drag {
    Content,
    /// `grab` is the distance from the start of the thumb to the pointer.
    Thumb {
        axis: usize,
        grab: f32,
    },
}

/// The place of a bar along its axis, in window coordinates.
struct Bar {
    track: f32,
    track_len: f32,
    thumb: f32,
    thumb_len: f32,
}

/// Scroll area with a bar on each axis whose content is longer than the view. Axis 0 of every
/// pair is horizontal, axis 1 vertical.
#[derive(Debug, Clone)]
pub struct GlassScrollArea {
    bounds: UiRect,
    content: [f32; 2],
    scroll: [Scroller; 2],
    hover: [bool; 2],
    drag: Option<Drag>,
    /// Seconds since the offset last moved.
    idle: f32,
}

impl GlassScrollArea {
    /// A scroll area showing `bounds` of content that is `content` wide and high.
    #[must_use]
    pub fn new(bounds: UiRect, content: [f32; 2]) -> Self {
        let mut area = Self {
            bounds: UiRect::new(0.0, 0.0, 0.0, 0.0),
            content: [0.0; 2],
            scroll: [Scroller::new(0.0, 0.0), Scroller::new(0.0, 0.0)],
            hover: [false; 2],
            drag: None,
            idle: SHOWN + FADE,
        };
        area.set_bounds(bounds);
        area.set_content(content);
        area
    }

    /// Changes the size of the content.
    pub fn set_content(&mut self, content: [f32; 2]) {
        for (old, new) in self.content.iter_mut().zip(content) {
            *old = finite_or(new, *old).clamp(0.0, MAX_CONTENT);
        }
        self.resize();
    }

    /// Moves or resizes the view.
    pub fn set_bounds(&mut self, bounds: UiRect) {
        self.bounds = UiRect::new(bounds.x, bounds.y, bounds.width, bounds.height);
        self.resize();
    }

    /// How far the content is scrolled; past a limit while dragged or bouncing.
    #[must_use]
    pub fn offset(&self) -> [f32; 2] {
        [self.scroll[0].offset(), self.scroll[1].offset()]
    }

    /// The part of the content that shows, in content coordinates.
    #[must_use]
    pub fn visible(&self) -> UiRect {
        let [x, y] = self.offset();
        UiRect::new(x, y, self.bounds.width, self.bounds.height)
    }

    /// Glides to `offset`, kept within the limits.
    pub fn scroll_to(&mut self, offset: [f32; 2]) {
        for (scroll, to) in self.scroll.iter_mut().zip(offset) {
            scroll.scroll_to(to);
        }
    }

    /// Glides as little as needed to show `rect` of the content. A rectangle larger than the
    /// view is filled by it.
    pub fn reveal(&mut self, rect: UiRect) {
        let view = self.view();
        let spans = [(rect.x, rect.width), (rect.y, rect.height)];
        for (axis, (start, len)) in spans.into_iter().enumerate() {
            let end = start + len - view[axis];
            if start.is_finite() && end.is_finite() {
                let scroll = &mut self.scroll[axis];
                scroll.scroll_to(scroll.offset().clamp(start.min(end), start.max(end)));
            }
        }
    }

    /// Drags a thumb or the content, or pages on a press on the track. Returns `true` when
    /// the event was used or a bar changed.
    pub fn on_pointer(&mut self, event: PointerEvent) -> bool {
        let before = self.offset();
        let used = match event {
            PointerEvent::Down { x, y } => self.press([x, y]),
            PointerEvent::Move { x, y } => match self.drag {
                None => self.set_hover([x, y]),
                Some(drag) => {
                    self.drag_to(drag, [x, y]);
                    true
                }
            },
            PointerEvent::Up { x, y } => {
                let ended = self.release();
                if ended {
                    self.set_hover([x, y]);
                }
                ended
            }
            PointerEvent::Leave => {
                let ended = self.release();
                let hovered = self.hover != [false; 2];
                self.hover = [false; 2];
                ended || hovered
            }
        };
        if self.offset() != before {
            self.idle = 0.0;
        }
        used
    }

    /// Glides `delta` px further. Returns `false` when nothing can move that way.
    pub fn on_wheel(&mut self, delta: [f32; 2]) -> bool {
        let mut moved = false;
        for (scroll, delta) in self.scroll.iter_mut().zip(delta) {
            let room = if delta > 0.0 {
                scroll.target() < scroll.max_offset()
            } else {
                delta < 0.0 && scroll.target() > 0.0
            };
            if delta.is_finite() && room && !scroll.is_dragging() {
                scroll.wheel(delta);
                moved = true;
            }
        }
        moved
    }

    /// Arrows move a line, PageUp and PageDown a page, Home and End go to the top and bottom.
    /// Returns `false` when nothing can move that way.
    pub fn on_key(&mut self, key: KeyCode) -> bool {
        let page = self.page(1);
        self.on_wheel(match key {
            KeyCode::Left => [-LINE, 0.0],
            KeyCode::Right => [LINE, 0.0],
            KeyCode::Up => [0.0, -LINE],
            KeyCode::Down => [0.0, LINE],
            KeyCode::PageUp => [0.0, -page],
            KeyCode::PageDown => [0.0, page],
            KeyCode::Home => [0.0, -f32::MAX],
            KeyCode::End => [0.0, f32::MAX],
            _ => return false,
        })
    }

    /// Advances by `dt_secs` seconds. Returns `false` when nothing moves or fades.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let before = self.offset();
        let [x, y] = &mut self.scroll;
        let moving = x.step(dt_secs) | y.step(dt_secs);
        if self.offset() != before {
            self.idle = 0.0;
        } else if dt_secs > 0.0 {
            self.idle = (self.idle + dt_secs).min(SHOWN + FADE);
        }
        moving || (self.idle < SHOWN + FADE && (self.overflows(0) || self.overflows(1)))
    }

    /// The thumb of the bar on `axis`, if that axis has one, also while it is faded out.
    #[must_use]
    pub fn thumb(&self, axis: PaginationAxis) -> Option<UiRect> {
        self.thumb_rect(match axis {
            PaginationAxis::Horizontal => 0,
            PaginationAxis::Vertical => 1,
        })
    }

    /// The thumbs that show, at most two.
    #[must_use]
    pub fn lenses(&self) -> Vec<LensSpec> {
        (0..2)
            .filter_map(|axis| {
                let opacity = self.opacity(axis);
                let r = self.thumb_rect(axis).filter(|_| opacity > 0.0)?;
                Some(LensSpec {
                    opacity,
                    ..LensSpec::capsule(r.x, r.y, r.width, r.height)
                })
            })
            .collect()
    }

    /// Whether a press at this point goes to a bar and not to the content.
    pub(crate) fn bar_at(&self, x: f32, y: f32) -> bool {
        // A faded bar leaves the press to the content, so that a touch cannot hit it unseen.
        self.bounds.hit_test(x, y, 0.0)
            && self
                .strip_at([x, y])
                .is_some_and(|axis| self.opacity(axis) > 0.0)
    }

    fn view(&self) -> [f32; 2] {
        [self.bounds.width, self.bounds.height]
    }

    fn overflows(&self, axis: usize) -> bool {
        self.scroll[axis].max_offset() > 0.0
    }

    fn page(&self, axis: usize) -> f32 {
        (self.view()[axis] - LINE).max(LINE)
    }

    fn resize(&mut self) {
        let view = self.view();
        for (axis, view) in view.into_iter().enumerate() {
            let content = self.content[axis];
            if content > view {
                self.scroll[axis].set_extent(content, view);
            } else {
                // Nothing to scroll: back to 0 at once, with no spring and no drag.
                self.scroll[axis] = Scroller::new(content, view);
                self.hover[axis] = false;
            }
        }
        let over = match self.drag {
            Some(Drag::Content) => !self.overflows(0) && !self.overflows(1),
            Some(Drag::Thumb { axis, .. }) => !self.overflows(axis),
            None => false,
        };
        if over {
            self.drag = None;
        }
    }

    fn bar(&self, axis: usize) -> Option<Bar> {
        let view = self.view();
        let start = [self.bounds.x, self.bounds.y][axis] + INSET;
        // With two bars, each stops short of the corner.
        let far = if self.overflows(1 - axis) {
            INSET + WIDE
        } else {
            INSET
        };
        let track_len = view[axis] - INSET - far;
        if !self.overflows(axis) || track_len <= 0.0 {
            return None;
        }
        let thumb_len = (track_len * view[axis] / self.content[axis])
            .max(MIN_THUMB)
            .min(track_len);
        let scroll = &self.scroll[axis];
        let done = (scroll.offset() / scroll.max_offset()).clamp(0.0, 1.0);
        Some(Bar {
            track: start,
            track_len,
            thumb: start + done * (track_len - thumb_len),
            thumb_len,
        })
    }

    /// A rectangle of the bar on `axis`, `width` thick, from `from` and `len` long.
    fn across(&self, axis: usize, from: f32, len: f32, width: f32) -> UiRect {
        let b = self.bounds;
        if axis == 0 {
            UiRect::new(from, b.y + b.height - INSET - width, len, width)
        } else {
            UiRect::new(b.x + b.width - INSET - width, from, width, len)
        }
    }

    fn thumb_rect(&self, axis: usize) -> Option<UiRect> {
        let bar = self.bar(axis)?;
        let width = if self.held(axis) { WIDE } else { THIN };
        Some(self.across(axis, bar.thumb, bar.thumb_len, width))
    }

    /// The axis whose bar strip is under `point`.
    fn strip_at(&self, [x, y]: [f32; 2]) -> Option<usize> {
        (0..2).find(|&axis| {
            self.bar(axis).is_some_and(|bar| {
                self.across(axis, bar.track, bar.track_len, WIDE)
                    .hit_test(x, y, 0.0)
            })
        })
    }

    /// Whether the pointer is on the bar or drags its thumb.
    fn held(&self, axis: usize) -> bool {
        self.hover[axis] || matches!(self.drag, Some(Drag::Thumb { axis: a, .. }) if a == axis)
    }

    fn opacity(&self, axis: usize) -> f32 {
        if self.held(axis) {
            1.0
        } else {
            ((SHOWN + FADE - self.idle) / FADE).clamp(0.0, 1.0)
        }
    }

    fn set_hover(&mut self, point: [f32; 2]) -> bool {
        let strip = self.strip_at(point);
        let hover = [strip == Some(0), strip == Some(1)];
        let changed = hover != self.hover;
        self.hover = hover;
        changed
    }

    fn press(&mut self, point: [f32; 2]) -> bool {
        self.release();
        if !(self.overflows(0) || self.overflows(1))
            || !self.bounds.hit_test(point[0], point[1], 0.0)
        {
            return false;
        }
        let strip = if self.bar_at(point[0], point[1]) {
            self.strip_at(point)
        } else {
            None
        };
        if let Some((axis, bar)) = strip.and_then(|axis| Some((axis, self.bar(axis)?))) {
            self.hover[axis] = true;
            let at = point[axis];
            if at < bar.thumb {
                self.scroll[axis].wheel(-self.page(axis));
            } else if at > bar.thumb + bar.thumb_len {
                self.scroll[axis].wheel(self.page(axis));
            } else {
                // Stops a glide, so the thumb does not run away before the first move.
                self.jump(axis, self.scroll[axis].offset());
                self.drag = Some(Drag::Thumb {
                    axis,
                    grab: at - bar.thumb,
                });
            }
        } else {
            for (axis, at) in point.into_iter().enumerate() {
                if self.overflows(axis) {
                    self.scroll[axis].begin_drag(at);
                }
            }
            self.drag = Some(Drag::Content);
        }
        true
    }

    fn drag_to(&mut self, drag: Drag, point: [f32; 2]) {
        match drag {
            Drag::Content => {
                for (scroll, at) in self.scroll.iter_mut().zip(point) {
                    scroll.drag_to(at);
                }
            }
            Drag::Thumb { axis, grab } => {
                if let Some(bar) = self.bar(axis) {
                    let travel = bar.track_len - bar.thumb_len;
                    let done = (point[axis] - grab - bar.track) / travel;
                    if travel > 0.0 && done.is_finite() {
                        let max = self.scroll[axis].max_offset();
                        self.jump(axis, done.clamp(0.0, 1.0) * max);
                    }
                }
            }
        }
    }

    /// Puts the offset on `axis` at `to` at once. `Scroller` only glides or follows a drag, so
    /// this drags a fresh one from 0, which also leaves it at rest with no velocity.
    fn jump(&mut self, axis: usize, to: f32) {
        let mut scroll = Scroller::new(self.content[axis], self.view()[axis]);
        scroll.begin_drag(0.0);
        // Past a limit, as in a bounce, the drag would rubber band.
        scroll.drag_to(-to.clamp(0.0, scroll.max_offset()));
        scroll.end_drag();
        self.scroll[axis] = scroll;
    }

    fn release(&mut self) -> bool {
        for scroll in &mut self.scroll {
            scroll.end_drag();
        }
        self.drag.take().is_some()
    }
}
