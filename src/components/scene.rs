//! Composes multiple interactive Liquid Glass components and syncs their active lenses
//! directly into a [`crate::GlassEngine`] window's [`crate::MAX_LENSES`] GPU slots.

use crate::engine::GlassEngine;
use crate::lens::{LensSpec, MAX_LENSES};
use crate::types::Hwnd;

/// Collects up to [`MAX_LENSES`] component [`LensSpec`]s and syncs only diffs to [`GlassEngine`].
#[derive(Debug, Default)]
pub struct GlassScene {
    slots: [Option<LensSpec>; MAX_LENSES],
    last_synced: [Option<LensSpec>; MAX_LENSES],
}

impl GlassScene {
    /// Creates an empty component lens scene.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: [None; MAX_LENSES],
            last_synced: [None; MAX_LENSES],
        }
    }

    /// Clears all staged lens slots for the current frame.
    pub fn clear(&mut self) {
        self.slots = [None; MAX_LENSES];
    }

    /// Pushes a component's [`LensSpec`] into the next available GPU lens slot.
    /// Returns the assigned slot index, or `None` if all [`MAX_LENSES`] slots are full.
    pub fn push_lens(&mut self, spec: LensSpec) -> Option<usize> {
        let idx = self.slots.iter().position(Option::is_none)?;
        self.slots[idx] = Some(spec);
        Some(idx)
    }

    /// Assigns a specific lens `slot` (`0..MAX_LENSES`).
    pub fn set_slot(&mut self, slot: usize, spec: Option<LensSpec>) {
        if slot < MAX_LENSES {
            self.slots[slot] = spec;
        }
    }

    /// Pushes only changed lens slots to `engine` for `hwnd` (zero redundant messages when idle).
    /// Returns the number of slot updates sent.
    pub fn sync_to_engine(&mut self, engine: &GlassEngine, hwnd: Hwnd) -> usize {
        let mut sent = 0;
        for i in 0..MAX_LENSES {
            if self.slots[i] != self.last_synced[i] {
                engine.set_lens(hwnd, i, self.slots[i]);
                self.last_synced[i] = self.slots[i];
                sent += 1;
            }
        }
        sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_scene_packs_up_to_max_lenses_and_tracks_changes() {
        let mut scene = GlassScene::new();
        for i in 0..MAX_LENSES {
            let slot = scene.push_lens(LensSpec::capsule(i as f32 * 10.0, 0.0, 20.0, 20.0));
            assert_eq!(slot, Some(i));
        }
        assert_eq!(
            scene.push_lens(LensSpec::capsule(0.0, 0.0, 20.0, 20.0)),
            None
        );

        let engine = GlassEngine::default();
        let dummy = Hwnd::new(0x7FFF_0010).expect("non-zero");
        assert_eq!(scene.sync_to_engine(&engine, dummy), MAX_LENSES);
        // Second sync with identical slots sends zero updates!
        assert_eq!(scene.sync_to_engine(&engine, dummy), 0);
    }
}
