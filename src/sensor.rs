//! Watches: when what lies behind a rectangle of a window changes or comes to rest.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

const DEFAULT_MIN_CHANGE_PX: u32 = 16;
const STILL_AFTER_MIN: Duration = Duration::from_millis(16);
const STILL_AFTER_MAX: Duration = Duration::from_secs(3600);
pub(crate) const MAX_WATCHES: usize = 64;

/// The app's name for one watch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WatchId(pub u32);

/// A rectangle in window pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WatchRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl WatchRect {
    /// The whole window at any size.
    pub const ALL: Self = Self {
        x: 0.0,
        y: 0.0,
        width: f32::MAX,
        height: f32::MAX,
    };

    /// `[left, top, right, bottom]`, or `None` for an empty or non-finite rect.
    pub(crate) fn edges(self) -> Option<[f64; 4]> {
        let finite = [self.x, self.y, self.width, self.height]
            .iter()
            .all(|v| v.is_finite());
        let [x, y] = [f64::from(self.x), f64::from(self.y)];
        (finite && self.width > 0.0 && self.height > 0.0)
            .then(|| [x, y, x + f64::from(self.width), y + f64::from(self.height)])
    }
}

/// What to watch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Watch {
    pub rect: WatchRect,
    /// How long the area has to rest before `Still`; limited to 16 ms ..= 1 hour.
    pub still_after: Duration,
    /// How many pixels inside `rect` have to change at once to count.
    pub min_change_px: u32,
}

impl Watch {
    /// A watch that counts changes of at least 16 pixels.
    #[must_use]
    pub const fn new(rect: WatchRect, still_after: Duration) -> Self {
        Self {
            rect,
            still_after,
            min_change_px: DEFAULT_MIN_CHANGE_PX,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropEventKind {
    Changed,
    Still,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackdropEvent {
    pub id: WatchId,
    pub kind: BackdropEventKind,
}

/// The parts of a window's backdrop that changed, in window pixels.
#[derive(Debug, Clone, Copy)]
pub enum Changed<'a> {
    Everything,
    Areas(&'a [WatchRect]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// The app takes the area to be changing; `Still` is owed.
    Busy,
    /// The app has heard `Still`.
    Resting,
    /// Changed since that `Still`; `Changed` is owed.
    Woke,
}

#[derive(Debug)]
struct Entry {
    watch: Watch,
    last_change: Instant,
    phase: Phase,
}

/// The watches of one window.
#[derive(Debug, Default)]
pub struct WatchState {
    watches: BTreeMap<WatchId, Entry>,
    latest: Option<Instant>,
}

impl WatchState {
    /// Adds, replaces or (with `None`) removes a watch. Returns `false` if it is one too many.
    pub fn set(&mut self, id: WatchId, watch: Option<Watch>, now: Instant) -> bool {
        let now = self.latest.map_or(now, |latest| latest.max(now));
        self.latest = Some(now);
        let Some(mut watch) = watch else {
            self.watches.remove(&id);
            return true;
        };
        watch.still_after = watch.still_after.clamp(STILL_AFTER_MIN, STILL_AFTER_MAX);
        if let Some(old) = self.watches.get_mut(&id) {
            if old.watch.rect == watch.rect && old.watch.still_after == watch.still_after {
                old.watch = watch;
                return true;
            }
        } else if self.watches.len() >= MAX_WATCHES {
            return false;
        }
        let entry = Entry {
            watch,
            last_change: now,
            phase: Phase::Busy,
        };
        self.watches.insert(id, entry);
        true
    }

    /// Records what changed behind a window of the given size.
    pub fn note(&mut self, now: Instant, window: (u32, u32), changed: Changed<'_>) {
        self.note_by(now, window, |_, _, seen| changed_px(changed, seen));
    }

    /// Like [`Self::note`], with `changed_px` giving the changed pixels of each watch's part of
    /// the window, `[left, top, right, bottom]`, from its id and `min_change_px`.
    pub(crate) fn note_by(
        &mut self,
        now: Instant,
        window: (u32, u32),
        mut changed_px: impl FnMut(WatchId, u32, [f64; 4]) -> f64,
    ) {
        if !self.advance(now) {
            return;
        }
        for (&id, entry) in &mut self.watches {
            let Some(rect) = entry.watch.rect.edges() else {
                continue;
            };
            let size = [f64::from(window.0), f64::from(window.1)];
            let Some(seen) = intersect(rect, [0.0, 0.0, size[0], size[1]]) else {
                continue;
            };
            let px = changed_px(id, entry.watch.min_change_px, seen);
            if px >= f64::from(entry.watch.min_change_px.max(1)) {
                entry.last_change = now;
                if entry.phase == Phase::Resting {
                    entry.phase = Phase::Woke;
                }
            }
        }
    }

    /// The events that are due, in the order of their ids, at most one per watch.
    pub fn poll(&mut self, now: Instant) -> Vec<BackdropEvent> {
        self.poll_unless(now, |_, _, _| false)
    }

    /// Like [`Self::poll`], but a watch for which `unsure` holds is not `Still` yet. It gets the
    /// watch's id and rect and the end of its time of rest.
    pub(crate) fn poll_unless(
        &mut self,
        now: Instant,
        unsure: impl Fn(WatchId, WatchRect, Instant) -> bool,
    ) -> Vec<BackdropEvent> {
        let mut events = Vec::new();
        if !self.advance(now) {
            return events;
        }
        for (&id, entry) in &mut self.watches {
            if entry.watch.rect.edges().is_none() {
                continue;
            }
            let (phase, kind) = match entry.phase {
                Phase::Woke => (Phase::Busy, BackdropEventKind::Changed),
                Phase::Busy
                    if now >= entry.last_change + entry.watch.still_after
                        && !unsure(
                            id,
                            entry.watch.rect,
                            entry.last_change + entry.watch.still_after,
                        ) =>
                {
                    (Phase::Resting, BackdropEventKind::Still)
                }
                _ => continue,
            };
            entry.phase = phase;
            events.push(BackdropEvent { id, kind });
        }
        events
    }

    /// When `poll` next has something to say, if nothing changes until then.
    #[must_use]
    pub fn next_due(&self) -> Option<Instant> {
        // `poll` ignores a time before the latest one, so nothing is due earlier.
        let latest = self.latest?;
        self.watches
            .values()
            .filter(|entry| entry.watch.rect.edges().is_some())
            .filter_map(|entry| match entry.phase {
                Phase::Busy => Some(latest.max(entry.last_change + entry.watch.still_after)),
                Phase::Woke => Some(latest),
                Phase::Resting => None,
            })
            .min()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.watches.is_empty()
    }

    /// Moves the clock on; `false` for a time before the latest one seen.
    fn advance(&mut self, now: Instant) -> bool {
        let forward = self.latest.is_none_or(|latest| now >= latest);
        if forward {
            self.latest = Some(now);
        }
        forward
    }
}

/// The changed pixels of `seen`, a part of the window as `[left, top, right, bottom]`.
pub(crate) fn changed_px(changed: Changed<'_>, seen: [f64; 4]) -> f64 {
    match changed {
        Changed::Everything => (seen[2] - seen[0]) * (seen[3] - seen[1]),
        Changed::Areas(areas) => union_area(
            areas
                .iter()
                .filter_map(|area| intersect(area.edges()?, seen))
                .collect(),
        ),
    }
}

fn intersect(a: [f64; 4], b: [f64; 4]) -> Option<[f64; 4]> {
    let [left, top] = [a[0].max(b[0]), a[1].max(b[1])];
    let [right, bottom] = [a[2].min(b[2]), a[3].min(b[3])];
    (left < right && top < bottom).then_some([left, top, right, bottom])
}

/// Area covered by the boxes, overlaps counted once.
fn union_area(mut boxes: Vec<[f64; 4]>) -> f64 {
    boxes.sort_by(|a, b| a[1].total_cmp(&b[1]));
    let mut xs: Vec<f64> = boxes.iter().flat_map(|b| [b[0], b[2]]).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    // Column by column between neighbouring x edges, summing the covered height.
    xs.windows(2)
        .map(|column| {
            let (mut height, mut covered) = (0.0, f64::NEG_INFINITY);
            for b in boxes
                .iter()
                .filter(|b| b[0] <= column[0] && b[2] >= column[1])
            {
                height += (b[3] - b[1].max(covered)).max(0.0);
                covered = covered.max(b[3]);
            }
            height * (column[1] - column[0])
        })
        .sum()
}
