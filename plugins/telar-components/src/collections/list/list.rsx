[logic]
use crate::EmptyContent;
use crate::collections::list::list_body::{ListBodyProps, list_body};
use crate::collections::list::options::shaped;
use crate::collections::rows_handle::RowsHandle;
use crate::shared::collection::Mode;
use crate::shared::declared_rows::Rows;
use crate::shared::rows::RowKey;
use crate::shared::selection::Selection;
use crate::shared::trigger::TriggerMember;
use telar::{ControlSize, LayoutError, untrack};

/// Rows to choose one or several from, of any number, read by a screen reader as a list box, as a group of buttons in a `trigger` slot, or as a grid once a row holds an action or is a link.
///
/// Its rows are what its markup declares: [`item`](crate::item)s, each named by its `key:` or by the `key` of the loop it is written in, [`group`](crate::group)s of them under a heading, and [`separator`](crate::separator)s between them. Declaring a row builds nothing: the list lists every row from what its props say, and builds only the rows on screen and the row the keyboard's cursor is on, so two thousand rows cost what a screenful does.
///
/// It fills the height its parent gives it and scrolls within it. A row stands at [`ListTokens::row_height`] of the list's size, unless [`wrap`](Self::wrap) lets it grow, and a heading and a rule stand as tall as they draw; each is measured once built and stands at the row height until then. A rule shows only between rows, never before the first or after the last, and once where several meet.
///
/// A row draws what sits in its item's `leading`, its `label`, its `detail` and what sits in its `trailing`, at the list's size, muted while it is disabled and in its `tone` where that is not `ink`; every row keeps the `leading` column once one row has something there, so the labels line up, and a group's heading lines up with them. A reader hears the row by its label, described by its detail, told whether it is chosen and disabled, and where it sits among the rows of its group, inside a group named by the group's heading; what the row draws is not heard. What makes an item a toggle or a command in a menu, its `selected`, `on_press` and `shortcut`, means nothing in a list.
///
/// An option of a list box can hold nothing a reader presses, so a list with a row that does is a grid, each row a row of a cell named by its item's label. An item with a `to` holds a link in that cell: a reader hears it as one, named an external link with an arrow drawn after it where it leaves the application, and the chosen one as the current link, and a press or Enter chooses the row and follows it. What an item's `action` holds stands at the end of its row, in a cell of its own, heard by the action's own name. The cursor walks onto the action, the list still the one Tab stop, and a press, Enter or Space works it without choosing the row; a grid shows no group around its rows, its headings drawn but not heard.
///
/// Set in the `trigger` slot of a [`menu`](crate::menu), a [`popover`](crate::popover) or another component that opens something, it is a group of buttons named by its `label` rather than a list box, since an option can say neither what it opens nor whether that is open. Each row joins the slot as every control there does ([`TriggerMember`]): a reader hears it as a button that opens what the component shows, expanded while that is open and pointing at it, and the chosen row as the current one of the set; choosing one with a press, Enter or Space also opens and shuts what the component shows, and the keyboard walks the rows as it walks a list box's. Under a menu each row draws the mark that says it drops something at its end, a row naming the workspace a menu switches between, and under a [`collapsible`](crate::collapsible) the [`disclosure_chevron`](crate::disclosure_chevron), or what the list's `open_mark` holds in place of either. There the list chooses one row at a time, so one bound to a [`Selection::Many`] is refused as it builds, and an item with a `to` is refused where it is written, since its row opens rather than goes; a row holding an action makes it a grid as anywhere, the cell its item names saying what it opens and whether that is open.
///
/// The keyboard walks a cursor over the rows, passing over headings, rules and disabled rows: the arrows, going round at either end, Home and End, Page Up and Page Down, and type-ahead on the rows' labels. Enter, Space or a press chooses the row it is on, telling [`on_change`](Self::on_change) when that changes which rows are chosen. Bound to a [`Selection::Many`], the list says it takes several rows, each row says whether it is one of them, and Shift, Ctrl (Command on a Mac) and Space choose them as [`Selection::Many`] says. Enter, or a second press on a row soon after the first, activates it as well, telling [`on_activate`](Self::on_activate). Once a row holds an action the arrows also walk across a row, Left and Right (swapped where lines read right to left) going on to the next row or back to the one before at either end, Home and End go to the first and the last cell of the row, and Ctrl or Command with them to the first and the last row.
///
/// Its rows are refused where they break what a list holds, as the markup's author is told: an `item` given no key and written in no loop with a `key`, two rows sharing a key, and a `submenu`.
#[props(former(items = "write an `item` for each, in a `for` with a `key`", row = "write the `item` in a `for` with a `key`", selection_mode = "bind `selection:` to a `Selection::One` or a `Selection::Many`", selected = selection, selected_rows = selection, on_select = "write `on_change:`, or `on_activate:` for Enter and a double press", on_selection_change = on_change, empty_label = "write an `empty_state slot:\"empty\"`", color = "the theme decides it"))]
pub struct Props<K: RowKey> {
    /// The rows, in the order shown: [`item`](crate::item)s keyed by a `K`, [`group`](crate::group)s of them, and [`separator`](crate::separator)s.
    #[props(default)]
    pub children: Rows<K>,
    /// The rows chosen, by key, and how many can be: one ([`Selection::One`]) or any number ([`Selection::Many`]). `None` (the default) chooses one row at a time, kept by the list itself.
    #[props(some, into, default)]
    pub selection: Option<Selection<K>>,
    /// Runs with the rows chosen, by key, each time the person changes which are: one at most in a [`Selection::One`], in the order they were chosen in a [`Selection::Many`]. A change written through `selection` by the app does not run it.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(Vec<K>)>>,
    /// Fired with the key of a row acted on: Enter on it, or a second press on it soon after a first, each choosing it alone. A disabled row is never activated.
    #[props(some, default)]
    pub on_activate: Option<Handler<fn(K)>>,
    /// What the application brings a row into view with, by its key, built or not, moving neither the focus nor the selection: see [`RowsHandle`]. `None` (the default) leaves the view to the person and the keyboard.
    #[props(some, default)]
    pub handle: Option<RowsHandle<K>>,
    /// How large the rows are drawn: their height, padding and text, and the message shown while there are none, as [`ControlSize`] works them out. What a row's `leading` and `trailing` hold is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Whether a row may run onto more lines than one: its label wraps at the row's width instead of being cut off where the row ends, the row growing to hold it. Off (the default), every row is one row height tall.
    #[props(default)]
    pub wrap: bool,
    /// What a reader calls the list: "Layers", "Recent files".
    #[props(into)]
    pub label: Reactive<String>,
    /// What stands in place of the mark saying each row opens something, in a component's `trigger` slot, built from whether that is open now: an `icon` that is one while it is and another while it is not (`slot:"open_mark" with:open`), set where the mark stands and hidden from readers as it is. Not handed (the default), the mark is the catalog's; [`Template::empty`](telar::Template::empty) leaves it out.
    #[props(default)]
    pub open_mark: Template<Reactive<bool>>,
    /// What the list shows while it has no rows: the one [`empty_state`](crate::empty_state) written here, whose title a reader hears as a status as the last row goes. Nothing written (the default) shows one titled by the localized `telar_components.nothing_to_show` message.
    #[props(default)]
    pub empty: EmptyContent,
}

props.empty.check()?;
let opener = TriggerMember::find();
let opens = opener.opens();
let declared = props.children.declared(match opens {
    true => Mode::Opening,
    false => Mode::Choosing,
});
untrack(|| declared.get())?;
let rows = Reactive::of(move || {
    declared
        .get()
        .unwrap_or_else(|refused| panic!("{}", LayoutError::from(refused)))
});
let selection = Selection::heard(props.selection, props.on_change);
if opens && matches!(selection, Selection::Many { .. }) {
    return Err(LayoutError::Engine(
        "a `list` set in a `trigger` slot chooses one row at a time, which a reader hears as the current one of its set: bind it to a `Selection::One`, or leave its `selection` unset".to_string(),
    ));
}
let shape = shaped(rows, opens);

[view]
col grow:1 min_height:0
    match $shape as shape key *shape
        _
            list_body rows:rows shape:(shape.peek()) selection:selection on_activate:props.on_activate handle:props.handle opener:opener
                    open_mark:props.open_mark size:props.size wrap:props.wrap label:props.label empty:(props.empty.clone())
