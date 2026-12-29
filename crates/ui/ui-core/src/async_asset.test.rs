use super::*;

#[test]
fn a_key_carries_the_kind_alongside_the_id_so_two_formats_cannot_collide() {
    let svg = AssetKey::new("svg", "logo");
    let image = AssetKey::new("image", "logo");
    assert_ne!(svg, image);
}

#[test]
fn a_failure_says_whether_and_when_to_ask_again() {
    let time = Duration::from_secs(7);
    assert_eq!(AssetError::permanent("gone").retry(), Retry::Never);
    assert_eq!(AssetError::transient("busy").retry(), Retry::Backoff);
    assert_eq!(
        AssetError::transient_for("busy", time).retry(),
        Retry::After(time)
    );
}
