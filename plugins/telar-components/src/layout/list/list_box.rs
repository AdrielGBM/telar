//! [`list`]: rows to choose one or several from, declared in its markup rather than built, walked from the keyboard, with only the rows on screen built; and the [`Options`] it shows them as, which a select's list shows its choices as too.

use std::num::NonZeroU32;
use std::ops::Range;
use std::rc::Rc;

use telar::{
    Accessible, AlignItems, Children, Clip, ClippedItem, Color, ConsumedKeys, Container,
    ControlSize, Declared, Handler, JustifyContent, Key, KeyNav, KeyNavMove, LayoutError,
    LayoutItem, LayoutScrollArea, LayoutStyle, LinkTarget, Memo, NamedKey, Props, Reactive, Span,
    StyledContainer, Text, TextWrap, Tone, VirtualList, box_item,
    focus::{Role, SetPosition},
    memo, signal, untrack,
};

use crate::layout::list::list::{ItemProps, ListTokens, heading, lead_of, row_tone, tint};
use crate::shared::collection::{CollectionState, Ends, KeyboardOn, Mode};
use crate::shared::declared_rows::{Row, RowCollection, RowId, RowKind, Rows, ShownRow};
use crate::shared::rows::{RowKey, RowPlaces, RowState, cursor_ring, row_wash, with_empty_state};
use crate::shared::selection::{Gesture, RowSelection, Selection};
use crate::shared::trigger::TriggerMember;
use crate::shared::{self, Mark};
use crate::strings;

const OVERSCAN: usize = 4;

/// Rows to choose one or several from, of any number, read by a screen reader as a list box.
///
/// Its rows are what its markup declares: [`item`](crate::item)s, each named by its `key:` or by the `key` of the loop it is written in, [`group`](crate::group)s of them under a heading, and [`separator`](crate::separator)s between them. Declaring a row builds nothing: the list lists every row from what its props say, and builds only the rows on screen and the row the keyboard's cursor is on, so two thousand rows cost what a screenful does.
///
/// It fills the height its parent gives it and scrolls within it. A row stands at [`ListTokens::row_height`] of the list's size, unless [`wrap`](Self::wrap) lets it grow, and a heading and a rule stand as tall as they draw; each is measured once built and stands at the row height until then. A rule shows only between rows, never before the first or after the last, and once where several meet.
///
/// A row draws what sits in its item's `leading`, its `label`, its `detail` and what sits in its `trailing`, at the list's size, muted while it is disabled and in its `tone` where that is not `ink`; every row keeps the `leading` column once one row has something there, so the labels line up, and a group's heading lines up with them. A reader hears the row by its label, described by its detail, told whether it is chosen and disabled, and where it sits among the rows of its group, inside a group named by the group's heading; what the row draws is not heard. What makes an item a toggle or a command in a menu, its `selected`, `on_press` and `shortcut`, means nothing in a list.
///
/// An item with a `to` is a link: a reader hears it as one, named an external link with an arrow drawn after it where it leaves the application, and the chosen one as the current link, and a press or Enter chooses it and follows it. What an item's `action` holds stands at the end of its row, outside what a reader hears of the row: a control of its own, which Tab reaches after the list, and which a press works without choosing the row.
///
/// Set in the `trigger` slot of a [`menu`](crate::menu), a [`popover`](crate::popover) or another component that opens something, each of its rows joins it as every control there does ([`TriggerMember`]): choosing one with a press, Enter or Space also opens and shuts what the component shows, and a reader hears the row expanded while that is open and pointing at it. Under a menu each row draws the mark that says it drops something at its end: a row naming the workspace a menu switches between.
///
/// The keyboard walks a cursor over the rows, passing over headings, rules and disabled rows: the arrows, going round at either end, Home and End, Page Up and Page Down, and type-ahead on the rows' labels. Enter, Space or a press chooses the row it is on, telling [`on_change`](Self::on_change) when that changes which rows are chosen. Bound to a [`Selection::Many`], the list says it takes several rows, each row says whether it is one of them, and Shift, Ctrl (Command on a Mac) and Space choose them as [`Selection::Many`] says. Enter, or a second press on a row soon after the first, activates it as well, telling [`on_activate`](Self::on_activate).
#[derive(Props)]
pub struct ListProps<K: RowKey> {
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
    /// How large the rows are drawn: their height, padding and text, and the message shown while there are none, as [`ControlSize`] works them out. What a row's `leading` and `trailing` hold is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Whether a row may run onto more lines than one: its label wraps at the row's width instead of being cut off where the row ends, the row growing to hold it. Off (the default), every row is one row height tall.
    #[props(default)]
    pub wrap: bool,
    /// What a reader calls the list: "Layers", "Recent files".
    #[props(into)]
    pub label: Reactive<String>,
    /// What the list says while it has no rows and [`empty`](Self::empty) builds nothing, and a reader hears as a status. `None` (the default) uses the localized `telar_components.nothing_to_show` message.
    #[props(some, into, default)]
    pub empty_label: Option<Reactive<String>>,
    /// What the list shows while it has no rows, in place of [`empty_label`](Self::empty_label); when it builds nothing, the label shows instead.
    #[props(default)]
    pub empty: Children,
}

/// Rows of any number to choose one or several from, declared in markup, with only the rows on screen built.
///
/// Its rows are refused where they break what a list holds, as the markup's author is told: an `item` given no key and written in no loop with a `key`, two rows sharing a key, and a `submenu`.
pub fn list<K: RowKey>(props: ListProps<K>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ListProps {
        children,
        selection,
        on_change,
        on_activate,
        size,
        wrap,
        label,
        empty_label,
        empty,
    } = props;
    let declared = children.declared(Mode::Choosing);
    untrack(|| declared.get())?;
    let rows = move || {
        declared
            .get()
            .unwrap_or_else(|refused| panic!("{}", LayoutError::from(refused)))
    };
    let selection = RowSelection::new(Selection::heard(selection, on_change));
    let opener = TriggerMember::find();
    let row_height = ListTokens::current().row_height(size);

    let mut made: Option<Rc<Options<K>>> = None;
    let scroll = LayoutScrollArea::new_with(LayoutStyle::new().flex_grow(1.0), |viewport| {
        let state = CollectionState::new(
            rows,
            selection,
            |_| true,
            RowPlaces::measured(viewport, size, row_height, wrap),
            on_activate,
        );
        let options = Options::new(state, Host::List(opener), Reactive::Const(Tone::Ink));
        made = Some(options.clone());
        Ok(box_item(options.rows()?))
    })?;
    let list = made.expect("a scroll area builds its content before it returns");

    let multiple = list.state.selection().is_multiple();
    let (seeding, keys, cursor, ringed) = (list.clone(), list.clone(), list.clone(), list.clone());
    let scroll = scroll
        .stop(Role::ListBox)
        .reserve_bar()
        .consumes_keys(move || list_keys(multiple))
        .focus_ring(move || ringed.state.own_ring())
        .on_focus(move |now| {
            if now {
                seeding.state.seed_cursor();
            }
        })
        .active_descendant(move || cursor.state.cursor_control())
        .on_key(move |key: &Key| keys.on_key(key));
    let scroll = match list.state.selection().is_multiple() {
        true => scroll.multiselectable(),
        false => scroll,
    };
    list.state
        .set_keyboard(scroll.focus_id().map(KeyboardOn::Rows));
    let scroll = box_item(scroll.a11y_label(move || label.get()));
    with_empty_state(
        size,
        scroll,
        move || !rows().iter().any(|row| row.kind.is_stop()),
        row_height,
        empty_label,
        empty,
    )
}

/// The host a list box's options are shown in, which says what a press on one does and how the row the cursor rests on is drawn.
pub(crate) enum Host<K: 'static> {
    /// A list, which holds the keyboard itself: a press chooses the option as the modifiers held ask and a second press activates it, and the cursor's row wears the keyboard's ring. Set in a `trigger` slot, each of its options is a control that opens what the component holding the slot shows, which choosing one with a press, Enter or Space opens and shuts.
    List(TriggerMember),
    /// A list dropped from a control that keeps the keyboard, a select's or a combobox's: a press picks the option as [`Picking`] says, and the cursor's row wears the pointer's wash as well as the ring.
    Dropped(Picking<K>),
}

/// What picking an option of a list dropped from a control does.
pub(crate) struct Picking<K: 'static> {
    /// Runs with the key of the option picked, once it is chosen.
    pub(crate) picked: Handler<fn(K)>,
    /// What picking does to the option among those chosen: chooses it alone, in a select or a combobox of one, or puts it in or takes it out, in a combobox of several.
    pub(crate) gesture: Gesture,
    /// For a host searched by what is typed into its control that creates options of it: runs with that text when the row offered for it is picked, a row shown after the options while the text names none of them. `None` offers no such row.
    pub(crate) create: Option<Handler<fn(String)>>,
}

/// The rows of a list box shown as options, over the state that walks them: a [`list`]'s, and the list a select opens.
pub(crate) struct Options<K: RowKey> {
    pub(crate) state: CollectionState<Rc<Row<K>>>,
    /// The rows shown, in order: every row, or, while the query of a host searched by typing holds something, those it finds.
    shown: Memo<RowCollection<K>>,
    /// Whether any row has something in its `leading`, so every row keeps that column.
    led: Memo<bool>,
    host: Host<K>,
    /// What the rows' washes are tinted with where a row's own tone is `ink`: `ink` too for the theme's.
    tone: Reactive<Tone>,
}

impl<K: RowKey> Options<K> {
    /// The options `state` walks, shown in `host`, their washes tinted with `tone` where a row's own is `ink`.
    pub(crate) fn new(
        state: CollectionState<Rc<Row<K>>>,
        host: Host<K>,
        tone: Reactive<Tone>,
    ) -> Rc<Self> {
        let creates = matches!(
            &host,
            Host::Dropped(Picking {
                create: Some(_),
                ..
            })
        );
        let query = state.query();
        let shown = state.shown(Clone::clone, move |rows, found| {
            let view = rows.found_view(found);
            match (creates, query) {
                (true, Some(query)) => query.with(|typed| rows.offering(view, typed, creating)),
                _ => view,
            }
        });
        let led = memo(move || {
            shown.with(|rows| {
                rows.iter()
                    .any(|row| row.item().is_some_and(|item| item.leading.is_handed()))
            })
        });
        Rc::new(Self {
            state,
            shown,
            led,
            host,
            tone,
        })
    }

    /// The rows shown now, subscribing the caller to them.
    pub(crate) fn shown(&self) -> RowCollection<K> {
        self.shown.get()
    }

    /// Whether the rows shown hold any the cursor can stop on: what a search that finds nothing takes away.
    pub(crate) fn shows_any(&self) -> bool {
        self.shown
            .with(|rows| rows.iter().any(|row| row.kind.is_stop()))
    }

    /// How far past a row's padding the labels start: past the `leading` column, where one row has something there.
    pub(crate) fn lead(&self, size: ControlSize) -> f32 {
        lead_of(size, usize::from(self.led.get()))
    }

    /// The rows shown, windowed in the view the state's rows stand in: only those on screen built, and the cursor's wherever the view is.
    pub(crate) fn rows(self: &Rc<Self>) -> Result<VirtualList, LayoutError> {
        let source = {
            let options = self.clone();
            move || options.shown().shown_for(options.state.query_text())
        };
        let cursor = {
            let options = self.clone();
            move || options.state.at(&options.shown())
        };
        let options = self.clone();
        self.state.places().clone().list(
            OVERSCAN,
            source,
            ShownRow::key,
            ShownRow::group,
            move |index, shown| options.build_row(&shown.row, index),
            cursor,
        )
    }

    fn on_key(&self, key: &Key) -> bool {
        let rows = self.shown();
        if rows.is_empty() {
            return false;
        }
        let at = self.state.at(&rows);
        let modifiers = telar::modifiers();
        let multiple = self.state.selection().is_multiple();
        let target = match key {
            Key::Char('a' | 'A')
                if multiple && modifiers == telar::keyboard_convention().primary() =>
            {
                self.state.choose_all(&rows);
                return true;
            }
            Key::Named(NamedKey::Space) if self.state.is_searching() => {
                self.state.seek(' ', &rows, at);
                return true;
            }
            Key::Named(NamedKey::Space) => {
                let gesture = match multiple {
                    true => Gesture::of_space(modifiers.is_shift),
                    false => Gesture::Only,
                };
                if let Some(i) = at
                    && self.state.choose(&rows, i, gesture)
                    && let Host::List(opener) = &self.host
                    && !opener.disabled(Reactive::default())()
                {
                    opener.press();
                }
                return true;
            }
            Key::Named(NamedKey::Enter) => {
                if let Some(i) = at {
                    self.state.enter(&rows, i);
                }
                return true;
            }
            Key::Named(NamedKey::PageDown) if modifiers.is_plain() => {
                self.state.page(&rows, at, true)
            }
            Key::Named(NamedKey::PageUp) if modifiers.is_plain() => {
                self.state.page(&rows, at, false)
            }
            Key::Char(c) if !c.is_control() && !modifiers.is_ctrl && !modifiers.is_meta => {
                self.state.seek(*c, &rows, at);
                return true;
            }
            key => match KeyNav::default().interpret(key, modifiers) {
                Some(KeyNavMove::Cancel | KeyNavMove::Activate) | None => return false,
                Some(KeyNavMove::First) => rows.first(),
                Some(KeyNavMove::Last) => rows.last(),
                Some(KeyNavMove::Next | KeyNavMove::NextRow) => rows.step(at, true, Ends::Wrap),
                Some(KeyNavMove::Previous | KeyNavMove::PreviousRow) => {
                    rows.step(at, false, Ends::Wrap)
                }
            },
        };
        if let Some(i) = target {
            self.state
                .walk_to(&rows, i, at, multiple && modifiers.is_shift);
        }
        true
    }

    /// Picks the option `id` of a list dropped from a control, as its [`Picking`] says: what a press on it does there, and Enter, Space and Tab in a select, which press it through its control.
    fn pick(&self, id: &RowId<K>) {
        let Host::Dropped(picking) = &self.host else {
            return;
        };
        let rows = self.shown();
        let Some(index) = rows.position(id) else {
            return;
        };
        if !self.state.choose(&rows, index, picking.gesture) {
            return;
        }
        match (id, &picking.create, self.state.query()) {
            (RowId::Keyed(key), _, _) => picking.picked.run(key.clone()),
            (RowId::Query, Some(create), Some(query)) => {
                create.run(query.peek().trim().to_string());
            }
            _ => {}
        }
    }

    /// The row at `index` of the rows shown: an option for an item; a group's heading, lined up with the labels, which a reader hears as the name of the group around the rows instead; and for a rule the rule its markup builds, shown only where it divides rows and never heard, since a list box holds nothing but its options.
    fn build_row(
        self: &Rc<Self>,
        row: &Rc<Row<K>>,
        index: usize,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let rows = untrack(|| self.shown());
        match row.kind {
            RowKind::Item | RowKind::Branch => self.option(row, &rows, index),
            RowKind::Heading => {
                let size = self.state.places().size();
                let lead = {
                    let options = self.clone();
                    move || options.lead(size)
                };
                let shown = !row.text.is_empty();
                let heading = heading(size, row.text.clone(), lead)?;
                let held =
                    Container::new(LayoutStyle::column().shown(shown), vec![box_item(heading)])?;
                Ok(box_item(held.a11y_hidden()))
            }
            RowKind::Rule => {
                let shown = rows.is_rule_shown(index);
                let rule = Container::new(LayoutStyle::column().shown(shown), row.build()?)?;
                Ok(box_item(rule.a11y_hidden()))
            }
        }
    }

    /// Reads whether a row that is `own` disabled is unavailable: while it says so, or while the component whose `trigger` slot the list stands in makes its trigger so.
    fn disabled(&self, own: Reactive<bool>) -> Reactive<bool> {
        match &self.host {
            Host::List(opener) => Reactive::of(opener.disabled(own)),
            Host::Dropped(_) => own,
        }
    }

    /// The ranges of the label of the row `id` the query matched, while the host is searched by typing.
    fn marks(&self, id: &RowId<K>) -> Vec<Range<usize>> {
        let entries = self.state.entries();
        self.state
            .found()
            .unwrap_or_default()
            .into_iter()
            .find(|found| entries.get(found.index).is_some_and(|row| &row.id == id))
            .map(|found| found.ranges)
            .unwrap_or_default()
    }

    fn option(
        self: &Rc<Self>,
        row: &Row<K>,
        rows: &RowCollection<K>,
        index: usize,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let item = row.item().ok_or_else(|| {
            LayoutError::Engine(format!(
                "the row \"{}\" of a list declares nothing a list draws a row from: write it as an `item`",
                row.text
            ))
        })?;
        let id = row.id.clone();
        let item = ItemProps {
            disabled: self.disabled(item.disabled.clone()),
            ..item
        };
        let tint = row_tone(item.tone.clone(), self.tone.clone());
        let (label, detail, disabled, to, action) = (
            item.label.clone(),
            item.detail.clone(),
            item.disabled.clone(),
            item.to.clone(),
            item.action.clone(),
        );
        let leaves = to.as_ref().is_some_and(LinkTarget::leaves);
        let mut drawn = vec![self.content(&id, item, leaves)?];
        if action.is_handed() {
            let size = self.state.places().size();
            let place = Container::new(
                LayoutStyle::row()
                    .align_items(AlignItems::CENTER)
                    .flex_shrink(0.0)
                    .padding_start(shared::gap_md(size)),
                action.build()?,
            )?;
            drawn.push(box_item(place));
        }
        let washed = matches!(self.host, Host::Dropped(_));
        let paint = |hovered: bool| {
            let (options, id, tint, disabled) =
                (self.clone(), id.clone(), tint.clone(), disabled.clone());
            move |_r| {
                let cursor = washed && options.state.is_cursor(&id);
                row_wash(
                    ListTokens::current().radius(),
                    &tint,
                    RowState {
                        selected: options.state.selection().is_selected(&id),
                        hovered: (hovered || cursor) && !disabled.get(),
                    },
                )
            }
        };
        let selected = {
            let (options, id) = (self.clone(), id.clone());
            move || options.state.selection().is_selected(&id)
        };
        let press = {
            let (options, id) = (self.clone(), id.clone());
            move || match &options.host {
                Host::List(opener) => {
                    options.state.press(&id, |rows, index, gesture| {
                        options.state.choose(rows, index, gesture)
                    });
                    opener.press();
                }
                Host::Dropped(_) => options.pick(&id),
            }
        };
        let double_press = {
            let (options, id) = (self.clone(), id.clone());
            move || options.state.double_press(&id)
        };
        let reach = {
            let (options, id) = (self.clone(), id.clone());
            move || options.state.reach(&id)
        };
        let cursor = {
            let (options, id) = (self.clone(), id.clone());
            move || {
                options
                    .state
                    .shows_cursor(&id)
                    .then(|| cursor_ring(&options.tone))
            }
        };
        let described = move || detail.as_ref().map(Reactive::get);
        let places = self.state.places().clone();
        let row_box = move || {
            let size = places.size();
            places.sized(
                LayoutStyle::row()
                    .align_items(AlignItems::CENTER)
                    .flex_shrink(0.0)
                    .padding_horizontal(ListTokens::current().pad_x(size)),
            )
        };
        let linked = to.is_some();
        let built = StyledContainer::new(row_box(), paint(false), drawn)?
            .styled_by(row_box)
            .hover_style(paint(true))
            .keyboard_cursor(cursor)
            .disabled(move || disabled.get())
            .presented(Role::Option, reach)
            .maybe_to(to)
            .a11y_label(move || shared::link_name(label.get(), leaves))
            .described(described)
            .positioned(place(rows, index))
            .toggled(selected.clone())
            .on_press(press)
            .on_double_press(double_press);
        let built = match linked {
            true => built.current(selected),
            false => built,
        };
        if let Some(focus_id) = built.focus_id() {
            self.state.built().track(id, focus_id);
        }
        if let Host::List(opener) = &self.host {
            opener.claim(signal(built.focus_id()));
        }
        Ok(box_item(built))
    }

    /// What an option draws of its `item`, at the list's size, in the color its `tone` names where that is not `ink`: its leading column, its label taking the room the row has and broken as the list wraps, muted while it is disabled, the characters a search matched drawn strong in the list's tone or the theme's accent, its detail after it, quiet, its trailing, the mark that says it drops something in a list set in a menu's trigger, and the arrow of a link that `leaves` the application. A reader hears the option by its label and detail, so none of it is heard.
    fn content(
        self: &Rc<Self>,
        id: &RowId<K>,
        item: ItemProps,
        leaves: bool,
    ) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let ItemProps {
            label,
            disabled,
            tone,
            leading,
            trailing,
            detail,
            ..
        } = item;
        let size = self.state.places().size();
        let wrap = self.state.places().text_wrap();
        let led = self.led;
        let column = move || {
            LayoutStyle::row()
                .min_width(shared::icon_size(size))
                .shown(led.get())
                .flex_shrink(0.0)
                .align_items(AlignItems::CENTER)
                .justify_content(JustifyContent::CENTER)
        };
        let leading = Container::new(column(), leading.build()?)?.styled_by(column);
        let layout = LayoutStyle::new()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .min_width(0.0);
        let style = move |t| {
            let text = shared::control_text(size, t, 1.0).with_text_wrap(wrap);
            match disabled.get() {
                true => text.with_color(shared::muted()),
                false => match tint(&tone) {
                    Some(color) => text.with_color(color),
                    None => text,
                },
            }
        };
        let text = match self.state.query() {
            Some(_) => {
                let (options, id) = (self.clone(), id.clone());
                let tone = self.tone.clone();
                Text::spanned_declaring(
                    move || label.get(),
                    move || {
                        marked(
                            options.marks(&id),
                            tint(&tone).unwrap_or_else(shared::accent),
                        )
                    },
                    layout,
                    style,
                )?
            }
            None => Text::declaring(move || label.get(), layout, style)?,
        };
        let mut drawn: Vec<Box<dyn LayoutItem>> = vec![
            box_item(leading),
            box_item(ClippedItem::new(box_item(text), Clip::both())),
        ];
        if let Some(detail) = detail {
            drawn.push(box_item(Text::declaring(
                move || detail.get(),
                LayoutStyle::new().flex_shrink(0.0),
                move |t| {
                    shared::quiet(size, t, shared::CAPTION_RATIO).with_text_wrap(TextWrap::NoWrap)
                },
            )?));
        }
        drawn.extend(trailing.build()?);
        if let Host::List(opener) = &self.host
            && opener.caret()
        {
            drawn.push(shared::mark(size, || Mark::ChevronDown, |text| text.color)?);
        }
        if leaves {
            drawn.push(shared::mark(size, || Mark::External, |text| text.color)?);
        }
        let content = Container::new(
            LayoutStyle::row()
                .align_items(AlignItems::CENTER)
                .gap(shared::gap_md(size))
                .flex_grow(1.0)
                .flex_shrink(1.0)
                .min_width(0.0),
            drawn,
        )?
        .a11y_hidden();
        Ok(box_item(content))
    }
}

/// What a list keeps on top of its role's keys: Page Up and Page Down, the characters it seeks a row by, and in a list choosing several A with the primary modifier alone held, which chooses every row.
fn list_keys(multiple: bool) -> ConsumedKeys {
    let every = match multiple {
        true => ConsumedKeys::character('a').chord(telar::keyboard_convention().primary_chord()),
        false => ConsumedKeys::EMPTY,
    };
    ConsumedKeys::PAGING | ConsumedKeys::CHARACTERS | every
}

/// The row offered to create an option of `typed`, called by the localized `telar_components.create` message.
fn creating(typed: &str) -> ItemProps {
    let typed = typed.to_string();
    ItemProps::props()
        .label(Reactive::of(move || {
            strings::text_with(strings::CREATE, &[("query", &typed)])
        }))
        .build()
}

/// The spans that draw the ranges of a label a search matched, in `color` and the strong weight.
pub(crate) fn marked(ranges: Vec<Range<usize>>, color: Color) -> Vec<Span> {
    ranges
        .into_iter()
        .map(|range| {
            Span::new(
                range.start as u32..range.end as u32,
                Declared::default()
                    .with_color(color)
                    .with_font_weight(shared::strong_weight()),
            )
        })
        .collect()
}

/// The place of the row at `index` among the rows a reader counts with it, those of its group, which it cannot count from the rows that are built.
pub(crate) fn place<K: RowKey>(rows: &RowCollection<K>, index: usize) -> SetPosition {
    let (position, size) = rows
        .set_position(index)
        .expect("an option is a row the cursor stops on");
    let count = |n: usize| NonZeroU32::new(n as u32).expect("a place is counted from one");
    SetPosition {
        level: count(rows[index].depth + 1),
        position: count(position),
        size: count(size),
    }
}

#[cfg(test)]
#[path = "list_box.test.rs"]
mod tests;
