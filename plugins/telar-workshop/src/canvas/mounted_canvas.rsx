[logic]
use telar::preview::Layout;
use telar::{Clip, OwnerCell, Rect, ScrollDelta, Template, modifiers};
use telar_components::{
    ButtonProps, ContextMenuProps, GroupProps, ItemProps, ItemToggle, MenuProps,
    SeparatorProps, SubmenuProps, ToolbarProps, button, context_menu, group, item, menu,
    separator, submenu, toolbar,
};
use telar_devtools::{WORKBENCH_GRID, use_workbench_tokens};

use crate::canvas::HEADER_HEIGHT;
use crate::canvas::framed_stage::{FramedStageProps, framed_stage};
use crate::canvas::fullscreen_stage::{FullscreenStageProps, fullscreen_stage};
use crate::canvas::guides::GridCanvas;
use crate::canvas::mount::Mount;
use crate::canvas::size_label::{SizeLabelProps, size_label};
use crate::canvas::states::Failure;
use crate::canvas_toolbar::{Choice, HeaderTools, Offer};
use crate::strings::{self, CANVAS_TOOLS, MORE_TOOLS};

const HEADER_PAD: f32 = WORKBENCH_GRID * 1.5;
/// The least the preview's name keeps beside the tools before they fold into one menu.
const TITLE_ROOM: f32 = WORKBENCH_GRID * 12.0;

/// A preview on its canvas, under a header naming it with what acts on it: the canvas's size, the marks and the canvas's own actions as a toolbar, then the size and zoom of a framed preview and the theme mode behind a menu, which takes in the toolbar too where the header has no room for it.
///
/// The stage takes what its preview leaves of the pointer: a secondary press or a long press opens every tool as a menu, and the wheel with Ctrl or ⌘ held zooms the canvas.
pub(crate) struct Props {
    pub mount: Mount,
    /// Leaves out the header and everything else that acts on the preview.
    #[props(default)]
    pub bare: bool,
    /// What the canvas's page draws under the preview.
    pub grid: Template<GridCanvas>,
    /// What stands in place of a preview that failed.
    pub failure: Template<Failure>,
}

let (mount, bare) = (props.mount, props.bare);
let (custom_room, scale) = (signal(None), signal(1.0_f32));
let canvas = mount.canvas(custom_room, props.grid, props.failure)?;
let (state, entry, globals) = (mount.state, mount.entry, mount.ctx.globals());
let settings = state.canvas_settings();
let framed = entry.layout != Layout::Fullscreen;
let name = format!("{} / {}", entry.title, entry.name);
let tools = HeaderTools::new(&state, &entry, framed);

let (header, spread) = (signal(Rect::default()), signal(Rect::default()));
// Against the width the tools took the last time they were spread out, so folding them cannot change the answer that folded them.
let folded = memo(move || {
    let header = header.get().width;
    let room = header - 2.0 * HEADER_PAD - WORKBENCH_GRID - TITLE_ROOM;
    header > 0.0 && spread.get().width > room
});

let turned = OwnerCell::new(0.0_f32);
let zoom = move |_: f32, dy: f32| {
    let held = modifiers();
    if !(held.is_ctrl || held.is_meta) {
        turned.update(|turned| *turned = 0.0);
        return;
    }
    let total = turned.get() + dy;
    let steps = (total / ScrollDelta::NOTCH_PIXELS).trunc();
    // What is past a step is let go, since a wheel whose notch is a little longer would add up to a step nobody turned.
    turned.update(|turned| *turned = if steps == 0.0 { total } else { 0.0 });
    for _ in 0..steps.abs() as u32 {
        settings.update(|settings| {
            settings.zoom = match steps > 0.0 {
                true => settings.zoom.zoomed_in(),
                false => settings.zoom.zoomed_out(),
            }
        });
    }
};

[view]
col grow:1 min_width:0 min_height:0 width:100%
    if bare
        view stage
    else
        row align:center shrink:0 height:HEADER_HEIGHT pad_x:HEADER_PAD gap:WORKBENCH_GRID fill:(use_workbench_tokens().panel_background) track_rect:header
            col grow:1 min_width:0 role:status a11y_label:(name.clone())
                text "{name}" min_width:0 font_weight:semibold text_wrap:nowrap clip:(Clip::both())
            row align:center shrink:0
                if $folded
                    row align:center shrink:0 gap:WORKBENCH_GRID
                        view size
                        menu
                            view opener
                            view choices
                            separator
                            view actions
                else
                    row align:center shrink:0 gap:WORKBENCH_GRID track_rect:spread
                        view size
                        toolbar label:(strings::text(CANVAS_TOOLS))
                            for mark in tools.marks.clone()
                                button icon:mark.icon label:(strings::text(mark.name)) variant:ghost tone:ink selected:mark.state disabled:mark.disabled
                            for act in tools.acts.clone()
                                button icon:act.icon label:(strings::text(act.name)) variant:ghost tone:ink on_press:act.act
                        menu
                            view opener
                            view choices
        col grow:1 min_width:0 min_height:0 width:100%
            context_menu grow:1 min_width:0 min_height:0
                col slot:"target" grow:1 min_width:0 min_height:0 width:100% on_scroll:zoom
                    view stage
                view choices
                separator
                view actions

[view "choice" with:(choice: Choice)]
submenu label:(strings::text(choice.name)) detail:choice.shown
    for offer in choice.loose()
        view offer with:offer
    for headed in choice.headed()
        group label:(strings::text(headed.heading))
            for offer in headed.offers
                view offer with:offer

[view "choices"]
for choice in tools.frame.clone()
    view choice with:choice
separator
view choice with:(tools.mode.clone())

[view "actions"]
for mark in tools.marks.clone()
    item label:(strings::text(mark.name)) toggle:ItemToggle::Switch selected:mark.state disabled:mark.disabled
separator
for act in tools.acts.clone()
    item label:(strings::text(act.name)) on_press:act.act

[view "opener"]
button slot:"trigger" icon:"lucide:ellipsis" label:(strings::text(MORE_TOOLS)) variant:ghost tone:ink

[view "size"]
if framed
    size_label settings:settings canvas:(canvas.clone()) scale:scale

[view "stage"]
if framed
    framed_stage state:(state.clone()) canvas:(canvas.clone()) globals:(globals.clone()) custom_room:custom_room scale:scale grow:1 min_width:0 min_height:0
else
    fullscreen_stage state:(state.clone()) canvas:(canvas.clone()) grow:1 min_width:0 min_height:0 width:100%

[view "offer" with:(offer: Offer)]
let detail = offer.detail.clone()
item label:(offer.label.text()) detail:detail toggle:ItemToggle::Radio selected:offer.picked
