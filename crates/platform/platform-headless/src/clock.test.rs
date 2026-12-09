use super::*;

#[test]
fn time_passes_only_as_the_run_lets_it() {
    let clock = HeadlessClock::new();
    let start = clock.now();

    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(
        clock.now(),
        start,
        "the wall moved and the run's time did not"
    );

    clock.clone().advance(Duration::from_millis(16));
    assert_eq!(
        clock.now() - start,
        Duration::from_millis(16),
        "every handle reads what one let pass"
    );
}
