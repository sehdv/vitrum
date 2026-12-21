//! Z-ordered spatial hit-testing map for overlapping Liquid Glass UI regions.

use crate::components::UiRect;

/// Tagged interactive glass region participating in Z-ordered hit-testing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitRegion<Id> {
    pub id: Id,
    pub rect: UiRect,
    pub corner_radius: f32,
    pub z_index: i32,
}

/// Resolves pointer coordinates against overlapping rounded glass regions in front-to-back order.
#[derive(Debug, Clone)]
pub struct HitRegionMap<Id> {
    regions: Vec<HitRegion<Id>>,
}

impl<Id> Default for HitRegionMap<Id> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Id> HitRegionMap<Id> {
    /// Creates an empty hit-test map.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            regions: Vec::new(),
        }
    }

    /// Clears all regions for the next layout frame.
    pub fn clear(&mut self) {
        self.regions.clear();
    }

    /// Inserts a region with its `z_index` (higher `z_index` wins; ties favor later inserts).
    pub fn push(&mut self, id: Id, rect: UiRect, corner_radius: f32, z_index: i32) {
        self.regions.push(HitRegion {
            id,
            rect,
            corner_radius,
            z_index,
        });
    }

    /// Returns the topmost region containing `(x, y)`, if any.
    #[must_use]
    pub fn hit_test(&self, x: f32, y: f32) -> Option<&Id> {
        let mut best: Option<(i32, usize, &Id)> = None;
        for (order, r) in self.regions.iter().enumerate() {
            if !r.rect.hit_test(x, y, r.corner_radius) {
                continue;
            }
            let replace = match best {
                None => true,
                Some((bz, bo, _)) => r.z_index > bz || (r.z_index == bz && order > bo),
            };
            if replace {
                best = Some((r.z_index, order, &r.id));
            }
        }
        best.map(|(_, _, id)| id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_region_map_prefers_higher_z_index_and_later_insert_on_tie() {
        let mut map = HitRegionMap::new();
        map.push("card", UiRect::new(0.0, 0.0, 300.0, 200.0), 16.0, 0);
        map.push("popover", UiRect::new(50.0, 50.0, 120.0, 100.0), 12.0, 10);
        map.push("tooltip", UiRect::new(60.0, 60.0, 80.0, 30.0), 12.0, 10);

        assert_eq!(map.hit_test(80.0, 75.0), Some(&"tooltip"));
        assert_eq!(map.hit_test(100.0, 120.0), Some(&"popover"));
        assert_eq!(map.hit_test(250.0, 150.0), Some(&"card"));
        assert_eq!(map.hit_test(400.0, 400.0), None);
    }
}
