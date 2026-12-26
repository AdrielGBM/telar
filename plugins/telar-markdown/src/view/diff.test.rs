use super::*;

#[test]
fn a_change_is_told_by_its_lines_alone() {
    let change = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@\n same\n-old\r\n+new\n";
    let tokens = Tokens::of(&Diff, change);
    let told: Vec<(&str, TokenKind)> = tokens
        .spans()
        .iter()
        .map(|span| (&change[span.range.clone()], span.kind))
        .collect();
    assert_eq!(
        told,
        [
            ("diff --git a/x b/x", TokenKind::Comment),
            ("--- a/x", TokenKind::Comment),
            ("+++ b/x", TokenKind::Comment),
            ("@@ -1,2 +1,2 @@", TokenKind::Section),
            ("-old", TokenKind::Deleted),
            ("+new", TokenKind::Inserted),
        ]
    );
}
