use super::*;
use crate::route_parts::{read_field, write_field};

fn written<T: RouteField>(value: T, default: T) -> Vec<String> {
    let mut params = Vec::new();
    write_field(&mut params, "k", &value, &default);
    params.into_iter().map(|(_, text)| text).collect()
}

fn read<T: RouteField>(texts: &[&str]) -> Option<T> {
    let params: Vec<(String, String)> = texts
        .iter()
        .map(|text| ("k".to_owned(), (*text).to_owned()))
        .collect();
    read_field(&params, "k")
}

#[test]
fn a_field_at_its_default_is_not_written() {
    assert!(written(1u32, 1).is_empty());
    assert_eq!(written(2u32, 1), ["2"]);
    assert!(written(Some(3u32), Some(3)).is_empty());
    assert!(written(vec!["a".to_owned()], vec!["a".to_owned()]).is_empty());
}

#[test]
fn nothing_is_written_as_an_empty_text_where_the_default_is_something() {
    assert_eq!(written(None, Some(3u32)), [""]);
    assert_eq!(written(Vec::new(), vec![3u32]), [""]);
    assert_eq!(read::<Option<u32>>(&[""]), Some(None));
    assert_eq!(read::<Vec<u32>>(&[""]), Some(Vec::new()));
}

#[test]
fn a_list_writes_its_key_for_each_element() {
    assert_eq!(written(vec![1u32, 2], Vec::new()), ["1", "2"]);
    assert_eq!(read(&["1", "2"]), Some(vec![1u32, 2]));
}

#[test]
fn a_text_that_cannot_be_read_leaves_its_field_unread() {
    assert_eq!(read::<u32>(&["many"]), None);
    assert_eq!(read::<Option<u32>>(&["many"]), None);
    assert_eq!(read::<Vec<u32>>(&["many"]), None);
    assert_eq!(read::<u32>(&[]), None);
}

#[test]
fn a_list_keeps_the_elements_that_can_be_read() {
    assert_eq!(read(&["1", "many", "", "2"]), Some(vec![1u32, 2]));
}

#[test]
fn the_first_of_a_repeated_key_is_the_one_read() {
    assert_eq!(read(&["1", "2"]), Some(1u32));
}
