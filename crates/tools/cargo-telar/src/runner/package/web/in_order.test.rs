use std::sync::Barrier;

use super::*;

fn threads(count: usize) -> NonZeroUsize {
    NonZeroUsize::new(count).unwrap()
}

#[test]
fn results_come_in_the_order_asked_for_whichever_ends_first() {
    let both_started = Barrier::new(2);
    let second_ended = Barrier::new(2);
    let results = in_order(&["first", "second"], threads(2), |item| {
        both_started.wait();
        if *item == "first" {
            second_ended.wait();
        }
        let result = item.to_uppercase();
        if *item == "second" {
            second_ended.wait();
        }
        Ok::<_, String>(result)
    });
    assert_eq!(results.unwrap(), ["FIRST", "SECOND"]);
}

#[test]
fn the_first_error_in_order_is_the_one_told() {
    let last_failed = Barrier::new(2);
    let results: Result<Vec<()>, String> = in_order(&[0, 1], threads(2), |item| {
        last_failed.wait();
        Err(format!("item {item}"))
    });
    assert_eq!(results.unwrap_err(), "item 0");
}

#[test]
fn nothing_is_started_after_an_error() {
    let started = AtomicUsize::new(0);
    let items: Vec<usize> = (0..10).collect();
    let results: Result<Vec<()>, usize> = in_order(&items, threads(1), |item| {
        started.fetch_add(1, Ordering::Relaxed);
        if *item == 2 { Err(*item) } else { Ok(()) }
    });
    assert_eq!(results.unwrap_err(), 2);
    assert_eq!(started.into_inner(), 3);
}

#[test]
fn nothing_to_do_is_done() {
    assert_eq!(
        in_order(&[] as &[u8], threads(4), |_| Ok::<u8, String>(1)),
        Ok(Vec::new())
    );
}
