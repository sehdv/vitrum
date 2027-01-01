//! Framework-agnostic interactive Liquid Glass UI components.
//!
//! Each component manages spring-driven motion, SDF hit-testing, and pointer/keyboard state,
//! emitting [`crate::LensSpec`] and [`crate::GlassShape`] descriptors directly for `vitrum`'s
//! GPU glass shader.

pub mod accordion;
pub mod action_sheet;
pub mod alert_banner;
pub mod avatar_ring;
pub mod badge;
pub mod bottom_sheet;
pub mod breadcrumb;
pub mod button;
pub mod calendar_pill;
pub mod card;
pub mod carousel;
pub mod chat_bubble;
pub mod checkbox;
pub mod chip;
pub mod code_input;
pub mod color_swatch;
pub mod combobox;
pub mod command_bar;
pub mod compare_slider;
pub mod context_bar;
pub mod contrast_slider;
pub mod dial;
pub mod dock;
pub mod drawer;
pub mod empty_state;
pub mod fab;
pub mod floating_toolbar;
pub mod gauge;
pub mod keycap;
pub mod media_card;
pub mod menu;
pub mod menubar;
pub mod metric_tile;
pub mod mini_player;
pub mod modal;
pub mod navbar;
pub mod notification_stack;
pub mod pagination;
pub mod pill_input;
pub mod popover;
pub mod progress;
pub mod radial_menu;
pub mod radio_group;
pub mod range_slider;
pub mod rating;
pub mod scene;
pub mod scroll_area;
pub mod search_pill;
pub mod select;
pub mod sheet_tabs;
pub mod shimmer;
pub mod sidebar;
pub mod slider;
pub mod spinner;
pub mod split_pane;
pub mod spotlight;
pub mod stat_pill;
pub mod status_bar;
pub mod status_pill;
pub mod stepper;
pub mod style;
pub mod switch;
pub mod tab_strip;
pub mod table;
pub mod tabs;
pub mod tag_input;
pub mod text_area;
pub mod timeline;
pub mod toast;
pub mod toggle_group;
pub mod tooltip;
pub mod tree_row;
pub mod volume_hud;
pub mod waveform;
pub mod window_chrome;

pub use accordion::GlassAccordion;
pub use action_sheet::GlassActionSheet;
pub use alert_banner::{AlertSeverity, GlassAlertBanner};
pub use avatar_ring::{GlassAvatarRing, PresenceState};
pub use badge::GlassBadge;
pub use bottom_sheet::GlassBottomSheet;
pub use breadcrumb::GlassBreadcrumb;
pub use button::GlassButton;
pub use calendar_pill::GlassCalendarPill;
pub use card::{CardElevation, GlassCard};
pub use carousel::GlassCarousel;
pub use chat_bubble::GlassChatBubble;
pub use checkbox::GlassCheckbox;
pub use chip::GlassChipGroup;
pub use code_input::GlassCodeInput;
pub use color_swatch::GlassColorSwatch;
pub use combobox::GlassCombobox;
pub use command_bar::{CommandKey, GlassCommandBar};
pub use compare_slider::GlassCompareSlider;
pub use context_bar::GlassContextBar;
pub use contrast_slider::GlassContrastSlider;
pub use dial::GlassDial;
pub use dock::GlassDock;
pub use drawer::{DrawerEdge, GlassDrawer};
pub use empty_state::GlassEmptyState;
pub use fab::GlassFab;
pub use floating_toolbar::GlassFloatingToolbar;
pub use gauge::GlassGauge;
pub use keycap::GlassKeycap;
pub use media_card::{GlassMediaCard, MediaEvent};
pub use menu::{GlassMenu, MenuEvent, MenuItem, MenuPanel};
pub use menubar::GlassMenuBar;
pub use metric_tile::GlassMetricTile;
pub use mini_player::GlassMiniPlayer;
pub use modal::GlassModal;
pub use navbar::GlassNavbar;
pub use notification_stack::{GlassNotificationStack, NotificationId};
pub use pagination::{GlassPagination, PaginationAxis};
pub use pill_input::GlassPillInput;
pub use popover::GlassPopover;
pub use progress::{GlassProgress, ProgressMode};
pub use radial_menu::GlassRadialMenu;
pub use radio_group::GlassRadioGroup;
pub use range_slider::GlassRangeSlider;
pub use rating::GlassRating;
pub use scene::GlassScene;
pub use scroll_area::GlassScrollArea;
pub use search_pill::GlassSearchPill;
pub use select::GlassSelect;
pub use sheet_tabs::GlassSheetTabs;
pub use shimmer::GlassShimmer;
pub use sidebar::{GlassSidebar, SidebarMode};
pub use slider::GlassSlider;
pub use spinner::GlassSpinner;
pub use split_pane::GlassSplitPane;
pub use spotlight::GlassSpotlight;
pub use stat_pill::GlassStatPill;
pub use status_bar::{GlassStatusBar, StatusSlot};
pub use status_pill::{GlassStatusPill, StatusTone};
pub use stepper::GlassStepper;
pub use style::{GlassSurfaceRole, GlassVisualTokens};
pub use switch::GlassSwitch;
pub use tab_strip::{GlassTabStrip, TabStripEvent};
pub use table::{GlassTable, TableEvent};
pub use tabs::GlassSegmentedTabs;
pub use tag_input::GlassTagInput;
pub use text_area::{GlassTextArea, TextLayout};
pub use timeline::{GlassTimeline, TimelineEvent};
pub use toast::{GlassToast, ToastState};
pub use toggle_group::GlassToggleGroup;
pub use tooltip::GlassTooltip;
pub use tree_row::GlassTreeRow;
pub use volume_hud::GlassVolumeHud;
pub use waveform::GlassWaveform;
pub use window_chrome::{GlassTitleBar, TitleBarEvent};

use crate::shape::sdf_rounded_box;

/// Window-local rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl UiRect {
    /// Creates a sanitized rectangle with finite origin and non-negative dimensions.
    #[must_use]
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x: finite_or(x, 0.0),
            y: finite_or(y, 0.0),
            width: finite_or(width, 0.0).max(0.0),
            height: finite_or(height, 0.0).max(0.0),
        }
    }

    /// Returns the rectangle center `(cx, cy)`.
    #[must_use]
    pub fn center(self) -> [f32; 2] {
        [self.x + 0.5 * self.width, self.y + 0.5 * self.height]
    }

    /// Returns a scaled rectangle anchored at the same center.
    #[must_use]
    pub fn scaled_centered(self, scale: f32) -> Self {
        let s = finite_or(scale, 1.0).clamp(0.1, 3.0);
        let nw = self.width * s;
        let nh = self.height * s;
        Self {
            x: self.x + 0.5 * (self.width - nw),
            y: self.y + 0.5 * (self.height - nh),
            width: nw,
            height: nh,
        }
    }

    /// Returns `true` if point `(px, py)` lies inside this rounded rectangle.
    #[must_use]
    pub fn hit_test(self, px: f32, py: f32, corner_radius: f32) -> bool {
        // The fields are public: NaN passes `<= 0.0`, would panic in `clamp`, and `f32::max`
        // inside the SDF would drop it and answer a hit.
        let finite = [px, py, self.x, self.y, self.width, self.height]
            .iter()
            .all(|v| v.is_finite());
        if !finite || self.width <= 0.0 || self.height <= 0.0 {
            return false;
        }
        let half_w = 0.5 * self.width;
        let half_h = 0.5 * self.height;
        let r = finite_or(corner_radius, 0.0).clamp(0.0, half_w.min(half_h));
        let c = self.center();
        sdf_rounded_box([px - c[0], py - c[1]], [half_w, half_h], r, 2.0) <= 0.0
    }
}

/// Pointer input events consumed by interactive glass components.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerEvent {
    Move { x: f32, y: f32 },
    Down { x: f32, y: f32 },
    Up { x: f32, y: f32 },
    Leave,
}

/// Common hover/press state for interactive controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InteractionState {
    #[default]
    Idle,
    Hovered,
    Pressed,
}

#[inline]
pub(crate) fn finite_or(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_rect_hit_test_respects_rounded_corners_and_rejects_nan() {
        let r = UiRect::new(0.0, 0.0, 100.0, 40.0);
        assert!(r.hit_test(50.0, 20.0, 20.0));
        // Corner (1, 1) is outside a r=20 pill corner
        assert!(!r.hit_test(1.0, 1.0, 20.0));
        assert!(!r.hit_test(f32::NAN, 20.0, 20.0));
    }

    #[test]
    fn ui_rect_scaled_centered_preserves_center() {
        let r = UiRect::new(10.0, 20.0, 100.0, 40.0);
        let s = r.scaled_centered(1.2);
        assert!((s.center()[0] - r.center()[0]).abs() < 1e-4);
        assert!((s.center()[1] - r.center()[1]).abs() < 1e-4);
        assert!((s.width - 120.0).abs() < 1e-4);
    }
}
