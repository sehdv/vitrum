use vitrum::CaptureMode;

#[test]
fn still_is_a_copy_mode_of_its_own() {
    let still = CaptureMode::Still;
    let copy = still;
    assert_eq!(still, copy);
    for other in [CaptureMode::Session, CaptureMode::Affinity] {
        assert_ne!(still, other);
    }
    assert_eq!(format!("{still:?}"), "Still");
}
