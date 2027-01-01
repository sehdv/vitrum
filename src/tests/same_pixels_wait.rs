use super::APP_WAIT;
use std::time::Duration;

#[test]
fn an_app_never_waits_longer_than_a_quarter_of_a_frame_at_60_hz() {
    assert!(APP_WAIT <= Duration::from_micros(16_667 / 4));
}
