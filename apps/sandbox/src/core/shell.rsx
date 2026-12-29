[logic]
use crate::core::contents::Section;
use crate::core::navigation::{NavigationProps, navigation};
use crate::core::section_page::{SectionPageProps, section_page};
use crate::core::top_bar::{TopBarProps, top_bar};
use telar::Stored;

/// Whether the contents are open beside the section being read. Kept as a bare word before it had a version.
const CONTENTS_OPEN: Stored<bool> =
    Stored::new("sandbox.contents.open", 1).migrate(|_, text| text.parse().ok());

/// How wide the contents are, in px. Kept as a bare number likewise.
const CONTENTS_WIDTH: Stored<f32> =
    Stored::new("sandbox.contents.width", 1).migrate(|_, text| text.parse().ok());

/// The guide's frame: the top bar over the contents and the section being read, kept clear of what the system draws over the surface.
pub struct Props {
    /// The sections read, the one shown last: the guide's own history, which its address follows.
    pub guide: Navigator<Section>,
}

let guide = props.guide;
let contents = SidebarContext::new();
let contents_open = CONTENTS_OPEN.signal(true);
let contents_width =
    CONTENTS_WIDTH.signal(SidebarTokens::current().width(ControlSize::default()));
let query = signal(String::new());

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
    top_bar contents:contents
    sidebar label:t!("shell.contents") context:contents open:contents_open panel_width:contents_width
        text_input slot:"header" label:t!("shell.search") label_hidden value:query placeholder:t!("shell.search") width:100% on_clear:(move || query.set(String::new()))
            icon slot:"leading" name:"lucide:search" icon_size:16 color:$theme.muted
        navigation guide:guide query:query
        nav_host slot:"page" navigator:guide transition:NavTransition::Fade
            section_page slot:"page" with:page section:(page.route())

[previews "Sandbox/Shell" layout:fullscreen]
The guide as a whole: the contents in a sidebar on a wide surface, in a drawer the top bar opens on a narrow one.

[preview "Wide" args(guide:Navigator::new(Section::Shadows)) viewport:1200x800 matrix:(mode:[modern midnight])]
shell guide:guide

[preview "Narrow" args(guide:Navigator::new(Section::Shadows)) viewport:390x844 matrix:(mode:[modern midnight])]
shell guide:guide

[preview "Narrow, with the contents open" args(guide:Navigator::new(Section::Shadows)) viewport:390x844]
shell guide:guide

[play]
canvas.click(telar::preview::by_role(telar::Role::Button).named("Contents"))?;
canvas.expect(
    telar::preview::by_role(telar::Role::Link(telar::Link::default())).named("Shadows"),
)?;
