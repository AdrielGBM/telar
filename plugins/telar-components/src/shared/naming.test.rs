use super::*;

#[test]
fn a_stem_is_the_name_up_to_its_last_dot_and_the_whole_of_a_name_with_no_extension() {
    let stem = |name: &str| {
        let part = NamePart::Stem.of(name);
        name.chars().take(part.end).collect::<String>()
    };
    assert_eq!(stem("report.pdf"), "report");
    assert_eq!(stem("backup.tar.gz"), "backup.tar");
    assert_eq!(stem("Makefile"), "Makefile");
    assert_eq!(stem(".gitignore"), ".gitignore");
    assert_eq!(stem("día.txt"), "día");
    assert_eq!(NamePart::Whole.of("día.txt"), 0..7);
}

#[test]
fn a_name_whose_answer_panicked_can_be_given_again() {
    let fails = signal(true);
    let naming = Naming::<(), ()>::new(
        move |_| {
            assert!(!fails.peek(), "the application fails to answer");
            Ok(())
        },
        |_, _| {},
    );
    naming.open((), "draft".into(), NamePart::Whole, true);
    let asked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| naming.enter()));
    assert!(asked.is_err());

    fails.set(false);
    assert!(naming.enter());
    assert_eq!(naming.take_named(), Some(()));
}
