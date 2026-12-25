[logic]
use crate::core::contents::{Area, Section};

/// The guide's contents: a search field over every section, grouped by area, the one chosen being the one read.
pub struct Props {
    pub chosen: RwSignal<Option<Section>>,
}

let query = signal(String::new());
let found = memo(move || {
    let query = query.get();
    Section::all()
        .filter(|section| section.matches(&query))
        .collect::<Vec<_>>()
});
let none_found = memo(move || t!("shell.no_results", query = query.get().trim()));

[view]
col role:navigation a11y_label:t!("shell.contents") width:100% height:100% gap:12 pad:12
    text_input label:t!("shell.search") label_hidden value:query placeholder:t!("shell.search") width:100% on_clear:(move || query.set(String::new()))
        icon slot:"leading" name:"lucide:search" icon_size:16 color:$theme.muted
    list selection:props.chosen label:t!("shell.contents") grow:1 min_height:0 width:100%
        for area in Area::ALL
            group label:(Reactive::of(move || area.title()))
                for section in $found.iter().copied().filter(|section| section.area() == area).collect::<Vec<_>>() key *section
                    item label:(Reactive::of(move || section.title()))
        empty_state slot:"empty" title:$none_found

[previews "Sandbox/Navigation" layout:padded viewport:320x640]
The guide's contents: a search field over the sections, grouped by area, the chosen one being the one read.

[preview "Navigation" args(chosen:signal(Some(Section::Gradients))) tags:[stateful] matrix:(mode:[modern midnight])]
navigation chosen:chosen

[play]
let search = telar::preview::by_role(telar::Role::TextInput).named("Search");
canvas.expect(telar::preview::by_role(telar::Role::Option).named("Rows and columns"))?;
canvas.type_text(search, "furigana")?;
canvas.expect(telar::preview::by_role(telar::Role::Option).named("Ruby"))?;
canvas.expect_absent(telar::preview::by_role(telar::Role::Option).named("Rows and columns"))?;
canvas.click(telar::preview::by_role(telar::Role::Option).named("Ruby"))?;
canvas.expect_toggled(
    telar::preview::by_role(telar::Role::Option).named("Ruby"),
    true,
)?;
