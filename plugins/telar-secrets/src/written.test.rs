use super::*;

fn text(bytes: &SecretBytes) -> &str {
    std::str::from_utf8(bytes).unwrap()
}

#[test]
fn a_secret_is_written_beside_its_version_as_a_preference_is() {
    let bytes = write(3, &"hunter2").unwrap();
    assert_eq!(text(&bytes), r#"{"version":3,"value":"hunter2"}"#);
    let read = read::<String>(3, None, &bytes).unwrap();
    assert_eq!(read.value, "hunter2");
    assert!(!read.is_migrated);
}

#[test]
fn one_that_takes_more_than_there_is_room_for_is_refused_with_both_sizes() {
    let around = write(1, &String::new()).unwrap().len();
    let largest = "a".repeat(MAX_SIZE - around);
    assert_eq!(write(1, &largest).unwrap().len(), MAX_SIZE);
    assert_eq!(
        write(1, &format!("{largest}a")).unwrap_err(),
        SecretError::TooLarge {
            size: MAX_SIZE + 1,
            limit: MAX_SIZE,
        }
    );
}

#[test]
fn what_does_not_read_says_its_version_and_not_what_it_was() {
    let of = |bytes: &[u8]| read::<u32>(2, None, bytes).err().unwrap();
    let other_version = of(br#"{"version":1,"value":7}"#);
    assert_eq!(other_version, SecretError::Unreadable { version: Some(1) });
    let other_type = of(br#"{"version":2,"value":"hunter2"}"#);
    assert_eq!(other_type, SecretError::Unreadable { version: Some(2) });
    for foreign in [b"hunter2".as_slice(), b"\xff\xfe", b""] {
        assert_eq!(of(foreign), SecretError::Unreadable { version: None });
    }
    assert!(!format!("{other_type} {other_type:?}").contains("hunter2"));
}

#[test]
fn a_migration_is_handed_the_version_and_the_json_or_the_text_as_it_is() {
    let migrate: Migrate<String> = |version, text| Some(format!("{version:?} {text}"));
    let migrated = |bytes: &[u8]| {
        let read = read(2, Some(migrate), bytes).unwrap();
        assert!(read.is_migrated);
        read.value
    };
    assert_eq!(migrated(br#"{"version":1,"value":[7]}"#), "Some(1) [7]");
    assert_eq!(migrated(b"hunter2"), "None hunter2");
}
