//! The renderer's calls for calm glass, the brightness grid and the watches.

use std::time::Instant;

use super::GlassRenderer;
use crate::backdrop_grid::BackdropGrid;
use crate::calm::CalmParams;
use crate::sensor::{BackdropEvent, Watch, WatchId};

impl GlassRenderer {
    /// Lets the glass follow its backdrop slowly, or hold it.
    pub fn set_calm(&mut self, calm: CalmParams) {
        if self.calm.set(calm) {
            if !calm.is_on() {
                self.calm_gpu = None;
            }
            self.dirty = true;
        }
    }

    /// Turns the brightness grid of what lies behind the window on or off; off by
    /// default. [`Self::render_frame`] reads it after a change or a move, at most every
    /// 100 ms. After a failed read it stays off.
    pub fn set_grid(&mut self, on: bool) {
        self.grid.set(on);
    }

    /// The newest grid not taken yet; never waits.
    pub fn take_grid(&mut self) -> Option<BackdropGrid> {
        self.grid.poll(self.capture.context());
        self.grid.take()
    }

    /// Adds, replaces or (with `None`) removes a watch on what lies behind the
    /// window. Returns `false` if it is one too many.
    pub fn set_watch(&mut self, id: WatchId, watch: Option<Watch>) -> bool {
        self.watches.state.set(id, watch, Instant::now())
    }

    /// The watch events due now; `Still` needs no new frame.
    pub fn take_backdrop_events(&mut self) -> Vec<BackdropEvent> {
        self.watches.poll(Instant::now())
    }

    /// To call when the window stops being drawn: the watches report nothing until
    /// the next [`Self::render_frame`], which counts as a change everywhere.
    pub fn pause_watches(&mut self) {
        self.watches.pause();
    }
}
