[logic]
use crate::metrics;
use telar::preview::by_role;
use telar::{
    ControlSize, Declared, Destination, FontStyle, HeadingLevel, Location, Role, Span,
};

fn a_word_in_italic_and_a_link() -> Vec<Span> {
    let guide = Destination::Route(Location::root().segment("guide"));
    vec![
        Span::new(0..4, Declared::default().with_font_style(FontStyle::Italic)),
        Span::new(9..14, Declared::default()).linking_to(guide),
    ]
}

[previews "Layout/Heading" layout:centered]

[preview "Default" matrix:(mode (dir locale):[(ltr en) (rtl ar)])]
heading text:"Heading" level:HeadingLevel::Two

[preview "Levels"]
col gap:(metrics::gap_md(ControlSize::Regular))
    for level in HeadingLevel::ALL
        heading text:"Heading {level.get()}" level:level

[play]
for level in HeadingLevel::ALL {
    canvas.expect(by_role(Role::Heading(level)).named(format!("Heading {}", level.get())))?;
}

[preview "Words set apart"]
heading text:"Read the guide" spans:(a_word_in_italic_and_a_link())

[play]
canvas.expect(by_role(Role::Heading(HeadingLevel::Two)).named("Read the guide"))?;
