use super::*;

#[test]
fn a_field_of_digits_takes_the_decimal_digits_of_every_script_and_nothing_else() {
    for c in ['0', '7', '٣', '۹', '३', '๕'] {
        assert!(Characters::Digits.takes(c), "{c}");
    }
    for c in ['a', '½', 'Ⅻ', '²', ' ', '/'] {
        assert!(!Characters::Digits.takes(c), "{c}");
    }
}

#[test]
fn a_digit_is_worth_the_same_in_every_script() {
    let values: Vec<_> = "0794٠٧٩۴३๕𝟗𝟐".chars().map(decimal_digit).collect();
    assert_eq!(values, [0, 7, 9, 4, 0, 7, 9, 4, 3, 5, 9, 2].map(Some));
    assert_eq!(decimal_digit('x'), None);
}


