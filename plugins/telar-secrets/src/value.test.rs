use super::*;

#[test]
fn a_value_reads_as_what_it_holds_and_does_not_print_it() {
    let token = SecretValue::from("hunter2".to_owned());
    assert_eq!(token.as_str(), "hunter2");
    assert!(!format!("{token:?} {:#?}", Some(&token)).contains("hunter2"));
    assert_eq!(token.into_inner(), "hunter2");
}

#[test]
fn what_a_store_is_handed_does_not_print_it_either() {
    let bytes = SecretBytes::from(b"hunter2".to_vec());
    assert_eq!(&*bytes, b"hunter2");
    let printed = format!("{bytes:?}");
    assert!(!printed.contains("hunter2") && !printed.contains("104"));
}
