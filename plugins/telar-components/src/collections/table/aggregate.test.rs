use super::*;

fn mixed() -> Vec<CellValue> {
    vec![
        CellValue::Empty,
        4.0.into(),
        CellValue::from("ten"),
        1.0.into(),
        f64::NAN.into(),
        CellValue::from("  "),
        10.0.into(),
        2.0.into(),
    ]
}

/// Cells holding nothing, a number that is none and blank words among them, are left out of every aggregate, and words out of those that add.
#[test]
fn an_aggregate_leaves_out_the_cells_that_hold_nothing() {
    for (aggregate, comes_to) in [
        (Aggregate::Count, 5.0.into()),
        (Aggregate::Sum, 17.0.into()),
        (Aggregate::Mean, 4.25.into()),
        (Aggregate::Median, 3.0.into()),
        (Aggregate::Min, 1.0.into()),
        (Aggregate::Max, CellValue::from("ten")),
        (Aggregate::custom(|held| held[0].clone()), 4.0.into()),
    ] {
        assert_eq!(aggregate.of(mixed()), comes_to);
    }
}

#[test]
fn an_aggregate_of_cells_that_all_hold_nothing_holds_nothing_and_counts_none() {
    let nothing = || vec![CellValue::Empty, f64::NAN.into()];
    for aggregate in [
        Aggregate::Sum,
        Aggregate::Mean,
        Aggregate::Median,
        Aggregate::Min,
        Aggregate::Max,
    ] {
        assert_eq!(aggregate.of(nothing()), CellValue::Empty);
    }
    assert_eq!(Aggregate::Count.of(nothing()), 0.0.into());
}

#[test]
fn the_median_of_an_odd_count_is_the_one_in_the_middle() {
    let held = [9.0, 1.0, 5.0].map(CellValue::from);
    assert_eq!(Aggregate::Median.of(held), 5.0.into());
}
