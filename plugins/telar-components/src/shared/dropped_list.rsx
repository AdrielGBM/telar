[logic]
use std::cell::Cell;
use std::rc::Rc;

use crate::shared;
use crate::shared::dropdown::{Dropped, Dropping, Landing, panel_width};
use crate::shared::dropped_panel::{DroppedPanelProps, dropped_panel};
use crate::shared::floating_panel::{FloatingPanelProps, floating_panel};
use crate::shared::opened_panel::{OpenedPanelProps, opened_panel};
use crate::shared::popup::{PanelPaint, PanelWidth};
use crate::shared::rows::RowKey;
use telar::focus::{self, FocusId};
use telar::{Anchored, CloseRequest, NodeId, RwSignal, layout_signal, untrack};

/// The list box a control drops under its frame while `dropped` is open: at least as wide as `dropping` says and as wide as the frame, which a form row may widen (`width:100%`, `grow:1`).
///
/// A modal one stands over everything, which answers nothing else while it is open and shuts it with a press away, and on a sheet while the surface is narrow: a select's, whose control keeps the keyboard. Any other stands beside the page, which keeps answering the pointer, and always under its control: a combobox's, whose field and tags stay in use, and which shuts it as the field lets the keyboard go.
pub(crate) struct Props<T: RowKey> {
    /// The choices, what they are drawn with and searched by, and what picking one does.
    pub dropping: Dropping<T>,
    /// Whether it is open, and what of it the control reads while it is.
    pub dropped: Dropped<T>,
    /// Where the cursor lands as it opens.
    pub landing: Rc<Cell<Landing>>,
    /// Whether nothing else answers while it is open.
    #[props(default)]
    pub modal: bool,
    /// The control it drops from.
    pub control: RwSignal<Option<FocusId>>,
    /// The frame round that control, which it lines up under.
    pub frame: RwSignal<Option<NodeId>>,
}

let Dropped {
    open,
    shown,
    list,
    tabbed,
} = props.dropped;
let (dropping, frame, control) = (props.dropping, props.frame, props.control);
let (size, offset, width) = (dropping.size, dropping.offset, dropping.width);
let paint = PanelPaint::new(shared::radius_surface, None);
let painted: RwSignal<Option<NodeId>> = signal(None);
let gap = memo(move || offset(size));
let under = move || {
    let frame = frame.peek().expect("a list opens once its frame is built");
    let anchored: Rc<dyn Fn() -> Anchored> =
        Rc::new(move || Anchored::below(frame).gap(gap.get()));
    anchored
};
let as_wide = move || {
    let frame = frame.peek().expect("a list opens once its frame is built");
    let laid = layout_signal(frame).expect("a frame is a laid-out node");
    PanelWidth::Exactly(untrack(|| panel_width(width(size), frame, &laid)))
};
let owner = move || control.get().and_then(focus::node_of);
let shut = Handler::from(move || open.set(false));
// Every way of closing comes through `open`, and each leaves the keyboard on the control, where it was before the list opened, unless Tab takes it on.
effect(move || {
    if !open.get() {
        if let Some(way) = tabbed.peek() {
            tabbed.set(None);
            way.go_on();
        }
        if list.peek().is_some() {
            list.set(None);
        }
        if shown.peek_with(Option::is_some) {
            shown.set(None);
        }
    }
});

[view]
col
    if $open
        if props.modal
            overlay on_dismiss:(move |_: CloseRequest| shut.run()) press_away:dismisses_on_press owned_by:(owner())
                opened_panel size:size anchored:(under()) wide:(as_wide()) paint:(paint.clone()) dismiss:shut track_painted:painted
                    dropped_panel dropping:(dropping.clone()) dropped:(props.dropped) landing:(Rc::clone(&props.landing)) control:control
                            paint:(paint.clone()) painted:painted
        else
            overlay click_through
                floating_panel anchored:(under()) wide:(as_wide()) paint:(paint.clone()) track_painted:painted
                    dropped_panel dropping:(dropping.clone()) dropped:(props.dropped) landing:(Rc::clone(&props.landing)) control:control
                            paint:(paint.clone()) painted:painted
