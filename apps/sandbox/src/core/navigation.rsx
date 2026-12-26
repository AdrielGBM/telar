[logic]
use crate::core::contents::{Area, Section};

/// The guide's contents: a link to each section `query` finds, grouped by area, the one read marked.
pub struct Props {
    pub guide: Navigator<Section>,
    #[props(into)]
    pub query: Reactive<String>,
}

let guide = props.guide;
let query = props.query;
let found = memo(move || {
    let query = query.get();
    Section::all()
        .filter(|section| section.matches(&query))
        .collect::<Vec<_>>()
});
let areas = memo(move || {
    found.with(|found| {
        Area::ALL
            .into_iter()
            .filter(|area| found.iter().any(|section| section.area() == *area))
            .collect::<Vec<_>>()
    })
});
let none_found = memo(move || t!("shell.no_results", query = query.get().trim()));

[view]
col gap:12 width:100%
    for area in $areas key *area
        sidebar_group label:($area.title())
            for section in $found.iter().copied().filter(|section| section.area() == $area).collect::<Vec<_>>() key *section
                sidebar_item label:($section.title()) to:(section.peek()) current:(guide.current() == $section)
    if $areas.is_empty()
        empty_state title:$none_found

[previews "Sandbox/Navigation" layout:padded viewport:320x640]
The guide's contents: a link to every section, grouped by area, the one being read marked, narrowed by a search.

[preview "Navigation" signals(query:String::new()) args(guide:Navigator::new(Section::Gradients)) tags:[stateful] matrix:(mode:[modern midnight])]
col gap:12 width:100%
    text_input label:"Search" value:query
    navigation guide:guide query:query

[play]
let search = telar::preview::by_role(telar::Role::TextInput).named("Search");
let link =
    |name: &str| telar::preview::by_role(telar::Role::Link(telar::Link::default())).named(name);
let gradients = link("Gradients");
let ruby = link("Ruby");
canvas.expect(link("Rows and columns"))?;
canvas.expect_current(gradients, true)?;
canvas.type_text(search, "furigana")?;
canvas.expect(ruby.clone())?;
canvas.expect_absent(link("Rows and columns"))?;
canvas.click(ruby)?;
canvas.expect_followed(Section::Ruby)?;
