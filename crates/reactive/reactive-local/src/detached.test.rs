use super::*;

#[test]
fn a_panic_inside_leaves_the_depth_where_it_found_it() {
    let outcome = std::panic::catch_unwind(|| {
        detached(|| {
            detached(|| panic!("boom"));
        })
    });
    assert!(
        outcome.is_err(),
        "the panic is reported rather than swallowed"
    );
    assert!(
        !is_detached(),
        "an unwind must not leave the thread detached"
    );
}

#[test]
fn attached_suspends_every_detached_around_it_and_only_while_it_runs() {
    detached(|| {
        detached(|| {
            assert!(!attached(is_detached));
            assert!(attached(|| detached(is_detached)));
            let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                attached(|| panic!("boom"))
            }));
            assert!(unwound.is_err());
            assert!(is_detached());
        });
        assert!(is_detached());
    });
    assert!(!is_detached());
}
