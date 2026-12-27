use semantics_core::{Direction, HeadingLevel, Uri};

use super::*;

fn said(words: &str) -> String {
    let formatted = FormattedText::written(|out| out.say(words));
    formatted.html().to_owned()
}

#[test]
fn words_are_never_read_as_markup() {
    assert_eq!(
        said("<b>\"a\" & 'b'</b>"),
        "&lt;b&gt;&quot;a&quot; &amp; 'b'&lt;/b&gt;"
    );
    let uri = Uri::parse("https://example.com/?a=1&b=\"><i>").unwrap();
    let link = FormattedText::written(|out| {
        out.within(FormattedElement::Link(uri), |out| out.say("a"));
    });
    assert_eq!(
        link.html(),
        "<a href=\"https://example.com/?a=1&amp;b=&quot;&gt;&lt;i&gt;\">a</a>"
    );
}

#[test]
fn a_line_break_breaks_the_line_and_no_space_is_lost() {
    assert_eq!(said("one two"), "one two");
    assert_eq!(said("one\n  two "), "one<br>&nbsp; two&nbsp;");
    assert_eq!(said("a   b"), "a &nbsp; b");
    let stressed = FormattedText::written(|out| {
        out.within(FormattedElement::Paragraph, |out| {
            out.say("one ");
            out.within(FormattedElement::Strong, |out| out.say(" two "));
        });
    });
    assert_eq!(
        stressed.html(),
        "<p>one <strong>&nbsp;two&nbsp;</strong></p>"
    );
}

#[test]
fn code_keeps_its_lines_as_they_are() {
    let code = FormattedText::written(|out| {
        out.within(FormattedElement::Code, |out| {
            out.say("if a < b {\n\t  c\n}")
        });
        out.within(FormattedElement::Paragraph, |out| out.say("  after"));
    });
    assert_eq!(
        code.html(),
        "<pre><code>if a &lt; b {\n\t  c\n}</code></pre><p>&nbsp; after</p>"
    );
}

#[test]
fn a_direction_is_said_where_it_turns() {
    let formatted = FormattedText::written(|out| {
        out.within_reading(Direction::Rtl, FormattedElement::List, |out| {
            out.within(FormattedElement::ListItem, |out| out.say("قائمة"));
            out.within_reading(Direction::Ltr, FormattedElement::ListItem, |out| {
                out.say("list")
            });
        });
        out.within_reading(Direction::Ltr, FormattedElement::Paragraph, |out| {
            out.say("end")
        });
    });
    assert_eq!(
        formatted.html(),
        "<ul dir=\"rtl\"><li>قائمة</li><li dir=\"ltr\">list</li></ul><p>end</p>"
    );
}

#[test]
fn a_numbered_list_says_the_number_it_starts_at_and_a_title_its_level() {
    let formatted = FormattedText::written(|out| {
        out.within(FormattedElement::Heading(HeadingLevel::Three), |out| {
            out.say("Steps")
        });
        for first in [1, 3] {
            out.within(FormattedElement::NumberedList { first }, |out| {
                out.within(FormattedElement::ListItem, |out| out.say("go"))
            });
        }
    });
    assert_eq!(
        formatted.html(),
        "<h3>Steps</h3><ol><li>go</li></ol><ol start=\"3\"><li>go</li></ol>"
    );
}

#[test]
fn runs_beside_each_other_share_the_elements_they_are_all_in() {
    let link = || FormattedElement::Link(Uri::parse("https://example.com").unwrap());
    let run = |words: &str, within: Vec<FormattedElement>| FormattedRun {
        words: words.to_owned(),
        within,
    };
    let formatted = FormattedText::written(|out| {
        out.say_runs(&[
            FormattedRun::plain("read "),
            run("the ", vec![link()]),
            run("guide", vec![link(), FormattedElement::Strong]),
            run(" now", vec![FormattedElement::Strong]),
        ]);
    });
    assert_eq!(
        formatted.html(),
        "read <a href=\"https://example.com\">the <strong>guide</strong></a><strong> now</strong>"
    );
}
