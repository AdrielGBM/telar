[logic]
use crate::core::contents::Section;
use crate::core::navigation::{NavigationProps, navigation};
use crate::core::section_page::{SectionPageProps, section_page};
use crate::core::top_bar::{TopBarProps, top_bar};

/// From this surface width on, the contents stand in a sidebar beside the section; below it they move into a drawer.
const WIDE: f32 = 900.0;
const SIDEBAR_WIDTH: f32 = 280.0;

/// The guide's frame: the top bar over the contents and the section being read, kept clear of what the system draws over the surface.
pub struct Props {
    pub chosen: RwSignal<Option<Section>>,
}

let chosen = props.chosen;
let wide = breakpoint(false).at(WIDE, true).follow();
let drawer_open = signal(false);

// Every section is a tab with a page of its own, built on its first visit and kept, so a section left keeps its scroll and its examples' state.
let first = chosen.peek().unwrap_or(Section::Flex);
let sections: Vec<Section> = Section::all().collect();
let stacks = TabStacks::new(signal(first), &sections, |_| Navigator::new(()));
let following = stacks.clone();
effect(move || {
    if let Some(section) = chosen.get()
        && following.peek_active() != section
    {
        following.select(section);
    }
});

let insets = memo(use_safe_area_insets);
// The system's insets are physical, and the layout's edges follow the reading direction.
let inset_start = memo(move || {
    if use_direction().is_rtl() {
        insets.get().right
    } else {
        insets.get().left
    }
});
let inset_end = memo(move || {
    if use_direction().is_rtl() {
        insets.get().left
    } else {
        insets.get().right
    }
});

[view]
col width:100% height:100% fill:$theme.background pad_top:($insets.top) pad_bottom:($insets.bottom) pad_start:$inset_start pad_end:$inset_end
    top_bar wide:wide drawer_open:drawer_open chosen:chosen
    row grow:1 min_height:0 width:100%
        if $wide
            col width:SIDEBAR_WIDTH shrink:0 height:100% fill:$theme.surface stroke:$theme.border stroke_width_end:1
                navigation chosen:chosen
        col grow:1 min_width:0 height:100%
            tab_host stacks:stacks tab_transition:NavTransition::Fade policy:PagePolicy::Transient on_navigate:(move || drawer_open.set(false))
                section_page slot:"page" with:(section, _route) section:section

[previews "Sandbox/Shell" layout:fullscreen]
The guide as a whole: the contents in a sidebar on a wide surface, in a drawer the top bar opens on a narrow one.

[preview "Wide" values(chosen:signal(Some(Section::Shadows))) viewport:1200x800 matrix:(mode:[modern midnight])]
shell chosen:chosen

[preview "Narrow" values(chosen:signal(Some(Section::Shadows))) viewport:390x844 matrix:(mode:[modern midnight])]
shell chosen:chosen

[preview "Narrow, with the contents open" values(chosen:signal(Some(Section::Shadows))) viewport:390x844]
shell chosen:chosen

[play]
canvas.click(telar::preview::by_role(telar::Role::Button).named("Menu"))?;
canvas.expect(telar::preview::by_role(telar::Role::Option).named("Shadows"))?;
