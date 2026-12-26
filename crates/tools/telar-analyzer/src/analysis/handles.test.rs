use super::*;

#[test]
fn a_binding_is_asked_for_and_answered_in_utf16_columns() {
    let src = "[logic]\nlet open = signal(false);\n[view]\ndialog title:\"🙂\" open:open\n";
    let expected = [(1, 4, 8), (3, 23, 27)];
    let binding = binding_at(src, 3, 24).expect("a binding under the cursor");
    let ranges: Vec<_> = binding_ranges(src, &binding)
        .iter()
        .map(|range| (range.start.line, range.start.character, range.end.character))
        .collect();
    assert_eq!(ranges, expected);
    let named = name_range_at(src, 3, 27).expect("a name that ends at the cursor");
    assert_eq!((named.start.character, named.end.character), (23, 27));
}
