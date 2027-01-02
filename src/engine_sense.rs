//! What the engine keeps of a window's watches, calm and grid, for every renderer it gets.

use std::collections::BTreeMap;
use std::sync::RwLock;

use super::SharedSnapshot;
use crate::calm::CalmParams;
use crate::renderer::GlassRenderer;
use crate::sensor::{MAX_WATCHES, Watch, WatchId};
use crate::types::Hwnd;

/// What an app wants to know and change behind one window, kept for every renderer it gets.
#[derive(Default)]
pub(super) struct Sense {
    pub(super) watches: BTreeMap<WatchId, Watch>,
    pub(super) calm: CalmParams,
    pub(super) grid: bool,
    /// The renderer was told that the window is not looked at.
    pub(super) paused: bool,
    /// The calm values last handed to a renderer: it has no getters.
    #[cfg(test)]
    pub(super) sent_calm: Option<CalmParams>,
    #[cfg(test)]
    pub(super) pauses: u32,
}

impl Sense {
    /// With the limit of a renderer, so that every renderer gets the same watches.
    /// `false` for one too many, which no renderer may get.
    pub(super) fn keep_watch(&mut self, id: WatchId, watch: Option<Watch>) -> bool {
        let Some(watch) = watch else {
            self.watches.remove(&id);
            return true;
        };
        let fits = self.watches.len() < MAX_WATCHES || self.watches.contains_key(&id);
        if fits {
            self.watches.insert(id, watch);
        }
        fits
    }

    /// Hands everything wanted to a renderer about to draw; what it has already does
    /// nothing. Turning a value off reaches it with the command.
    pub(super) fn give(&mut self, renderer: &mut GlassRenderer) {
        self.paused = false;
        if self.calm.is_on() {
            #[cfg(test)]
            {
                self.sent_calm = Some(self.calm);
            }
            renderer.set_calm(self.calm);
        }
        if self.grid {
            renderer.set_grid(true);
        }
        for (&id, &watch) in &self.watches {
            renderer.set_watch(id, Some(watch));
        }
    }

    /// Tells the renderer once that its window is not drawn.
    pub(super) fn pause(&mut self, renderer: Option<&mut GlassRenderer>) {
        if !self.paused
            && !self.watches.is_empty()
            && let Some(renderer) = renderer
        {
            #[cfg(test)]
            {
                self.pauses += 1;
            }
            renderer.pause_watches();
            self.paused = true;
        }
    }

    /// Moves what the renderer has found behind its window to where the app reads it.
    pub(super) fn collect(
        &self,
        hwnd: Hwnd,
        renderer: &mut GlassRenderer,
        shared: &RwLock<SharedSnapshot>,
    ) {
        let events = if self.watches.is_empty() {
            Vec::new()
        } else {
            renderer.take_backdrop_events()
        };
        let grid = self.grid.then(|| renderer.take_grid()).flatten();
        if (!events.is_empty() || grid.is_some())
            && let Ok(mut snap) = shared.write()
        {
            snap.keep_backdrop(hwnd, events, grid);
        }
    }
}
