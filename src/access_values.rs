//! What screen readers are told about the controls that hold a value.
//!
//! Each takes the role of its pattern in the ARIA Authoring Practices, or of
//! the nearest one.

use accesskit::{Action, Node, Orientation, Role};

use crate::access::Accessible;
use crate::components::compare_slider::GlassCompareSlider;
use crate::components::contrast_slider::GlassContrastSlider;
use crate::components::dial::GlassDial;
use crate::components::finite_or;
use crate::components::gauge::GlassGauge;
use crate::components::progress::{GlassProgress, ProgressMode};
use crate::components::range_slider::GlassRangeSlider;
use crate::components::rating::GlassRating;
use crate::components::slider::GlassSlider;
use crate::components::split_pane::GlassSplitPane;
use crate::components::stepper::GlassStepper;
use crate::components::timeline::GlassTimeline;
use crate::components::volume_hud::GlassVolumeHud;

/// A node with a number in `min..=max`.
fn number(role: Role, label: &str, value: f64, min: f64, max: f64) -> Node {
    let mut node = Node::new(role);
    node.set_label(label);
    node.set_numeric_value(value);
    node.set_min_numeric_value(min);
    node.set_max_numeric_value(max);
    node
}

/// Adds what the keys of a control do; an arrow moves by `step`.
fn keyed(node: &mut Node, step: f64) {
    node.set_numeric_value_step(step);
    node.add_action(Action::Focus);
    node.add_action(Action::Increment);
    node.add_action(Action::Decrement);
}

/// A slider from 0 to 1 whose arrows move it by `step`.
fn unit_slider(label: &str, value: f32, step: f64) -> Node {
    let mut node = number(Role::Slider, label, f64::from(value), 0.0, 1.0);
    keyed(&mut node, step);
    node.set_numeric_value_jump(0.1);
    node
}

/// A [`unit_slider`] the app can also set.
fn settable_slider(label: &str, value: f32, step: f64) -> Node {
    let mut node = unit_slider(label, value, step);
    node.add_action(Action::SetValue);
    node
}

impl Accessible for GlassSlider {
    fn access_node(&self, label: &str) -> Node {
        settable_slider(label, self.value(), 0.01)
    }
}

impl Accessible for GlassDial {
    fn access_node(&self, label: &str) -> Node {
        settable_slider(label, self.value(), 0.01)
    }
}

impl Accessible for GlassCompareSlider {
    fn access_node(&self, label: &str) -> Node {
        settable_slider(label, self.split(), 0.01)
    }
}

impl Accessible for GlassContrastSlider {
    fn access_node(&self, label: &str) -> Node {
        settable_slider(label, self.value(), 0.01)
    }
}

/// Never hidden: it takes keys while faded out.
impl Accessible for GlassVolumeHud {
    fn access_node(&self, label: &str) -> Node {
        let mut node = settable_slider(label, self.level(), 0.02);
        node.set_orientation(Orientation::Vertical);
        node
    }
}

/// The app has no way to set the playhead.
impl Accessible for GlassTimeline {
    fn access_node(&self, label: &str) -> Node {
        // A track with a NaN edge lets the pointer store a NaN.
        unit_slider(label, finite_or(self.progress(), 0.0), 0.01)
    }
}

impl Accessible for GlassRating {
    fn access_node(&self, label: &str) -> Node {
        let stars = self.max_stars() as f64;
        let mut node = number(Role::Slider, label, self.rating() as f64, 0.0, stars);
        keyed(&mut node, 1.0);
        node.add_action(Action::SetValue);
        node
    }
}

/// The handle that the keys move, limited by where the other one lets it go.
impl Accessible for GlassRangeSlider {
    fn access_node(&self, label: &str) -> Node {
        let ((low, high), gap) = (self.range(), self.min_gap());
        // `max` and `min`: rounding must not put a handle past its own limit.
        let [value, min, max] = if self.active_thumb() == 0 {
            [low, 0.0, (high - gap).max(low)]
        } else {
            [high, (low + gap).min(high), 1.0]
        }
        .map(f64::from);
        let mut node = number(Role::Slider, label, value, min, max);
        keyed(&mut node, 0.01);
        node.set_numeric_value_jump(0.1);
        node
    }
}

impl Accessible for GlassStepper {
    fn access_node(&self, label: &str) -> Node {
        let [value, min, max, step] =
            [self.value(), self.min(), self.max(), self.step_by()].map(f64::from);
        let mut node = number(Role::SpinButton, label, value, min, max);
        keyed(&mut node, step);
        node.set_numeric_value_jump(10.0 * step);
        node
    }
}

/// The handle between the panes stands upright, as the ARIA separator does.
impl Accessible for GlassSplitPane {
    fn access_node(&self, label: &str) -> Node {
        let [value, min, max] = [self.ratio(), self.min_ratio(), self.max_ratio()].map(f64::from);
        let mut node = number(Role::Splitter, label, value, min, max);
        node.set_orientation(Orientation::Vertical);
        let (left, right) = self.panes();
        // A pane without width cannot be split.
        if left.width + right.width > 0.0 {
            keyed(&mut node, 0.01);
            node.set_numeric_value_jump(0.1);
        } else {
            node.set_numeric_value_step(0.01);
            node.set_numeric_value_jump(0.1);
            node.add_action(Action::Focus);
        }
        node
    }
}

impl Accessible for GlassProgress {
    fn access_node(&self, label: &str) -> Node {
        match self.mode() {
            ProgressMode::Determinate(value) => {
                number(Role::ProgressIndicator, label, f64::from(value), 0.0, 1.0)
            }
            ProgressMode::Indeterminate => {
                let mut node = Node::new(Role::ProgressIndicator);
                node.set_label(label);
                node
            }
        }
    }
}

impl Accessible for GlassGauge {
    fn access_node(&self, label: &str) -> Node {
        let [value, min, max] = [self.value(), self.min(), self.max()].map(f64::from);
        number(Role::Meter, label, value, min, max)
    }
}
