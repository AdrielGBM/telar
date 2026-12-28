[logic]
use std::cell::Cell;
use std::rc::Rc;

use crate::navigation::tabs::tab_panel::{TabPanelProps, tab_panel};
use crate::navigation::tabs::tab_strip::{TabStripProps, Walked, tab_strip};
use crate::shared;
use telar::focus::{self, FocusId};
use telar::{
    Axis, Binding, ControlSize, Handler, MemberId, Membership, NodeId, RovingAxis, RovingGroup,
    effect, on_cleanup, untrack,
};

/// The tabs' own tokens, which an application's theme supplies through a `#[theme(extension)]` field.
///
/// Every field left `None` follows the theme role named beside it, read when a tab paints and lays out, so a theme that moves the role still moves every tab it has not given a value of its own.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct TabsTokens {
    /// Corner radius of each tab of a segmented bar, and of the arrows that scroll a bar, its track rounded to match. `None` is the theme's `radius_control`.
    #[token(or = shared::radius_control)]
    pub radius: Option<f32>,
    /// Space between a tab's edge and its name at the regular size, scaled with the bar's own. `None` is [`metrics::control_pad_x`](crate::metrics::control_pad_x).
    #[token(or = shared::control_pad_x, scaled)]
    pub pad_x: Option<f32>,
    /// Space between a segmented bar's track and the tabs inside it at the regular size, scaled with the bar's own. `None` is [`metrics::gap_xs`](crate::metrics::gap_xs).
    #[token(or = shared::gap_xs, scaled)]
    pub inset: Option<f32>,
    /// Width of the accent line that marks the chosen tab of a line bar. `None` is the theme's `border_width_strong`.
    #[token(or = shared::border_width_strong)]
    pub line_width: Option<f32>,
}

/// How a bar of [`tabs`] marks the tab chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum TabsAppearance {
    /// The tabs stand in a quiet rounded track, and the chosen one is raised out of it on the surface, in the ink around the bar: a choice among views of one thing.
    #[default]
    Segmented,
    /// The tabs stand on a rule along the bar's edge, and the chosen one is marked by a line of the accent over that rule: the sections of a page or a panel.
    Line,
}

/// What reaching a tab of [`tabs`] with the keys does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, telar::PreviewArg)]
pub enum TabsActivation {
    /// Chooses it, its panel shown at once.
    #[default]
    Automatic,
    /// Gives it the keyboard and leaves the tab chosen as it is, until Enter or Space chooses the one reached: for panels that cost something to show, as one that asks a server.
    Manual,
}

/// A tab of the bar, as the arrows and the strip read it.
#[derive(Clone)]
pub(crate) struct Joined<T> {
    value: T,
    focus: RwSignal<Option<FocusId>>,
    disabled: Reactive<bool>,
}

/// What a [`tab`](crate::tab) shows while its value is chosen: what it holds and what it is called.
pub(crate) struct PanelContent<T> {
    pub(crate) tab: MemberId,
    pub(crate) value: T,
    pub(crate) label: Reactive<String>,
    pub(crate) content: Children,
}

/// The panel a [`tab`](crate::tab) hands its [`tabs`] to build after the bar. Equal only to itself, since neither its name nor what it holds can be compared.
pub(crate) struct Panel<T>(Rc<PanelContent<T>>);

impl<T> Panel<T> {
    pub(crate) fn new(content: PanelContent<T>) -> Self {
        Self(Rc::new(content))
    }
}

impl<T> std::ops::Deref for Panel<T> {
    type Target = PanelContent<T>;

    fn deref(&self) -> &PanelContent<T> {
        &self.0
    }
}

impl<T> Clone for Panel<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<T> PartialEq for Panel<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// What a [`tab`](crate::tab) learns from the [`tabs`] it is built in: how the bar is drawn, which value is chosen, where it stands among the others, and which panel it shows.
pub(crate) struct Group<T: 'static> {
    value: Binding<Option<T>>,
    on_change: Option<Handler<fn(T)>>,
    pub(crate) size: ControlSize,
    pub(crate) appearance: TabsAppearance,
    pub(crate) orientation: Axis,
    activation: TabsActivation,
    tabs: RovingGroup<Joined<T>>,
    /// Every tab built in the bar, drawn yet or not.
    joined: RwSignal<Vec<(MemberId, Joined<T>)>>,
    panels: RwSignal<Vec<Panel<T>>>,
    built: RwSignal<Vec<(MemberId, FocusId)>>,
}

impl<T: Clone + PartialEq + 'static> Group<T> {
    fn drawn(&self) -> Vec<Joined<T>> {
        drawn(&self.tabs)
    }

    fn chosen_tab(&self) -> Option<Joined<T>> {
        self.drawn().into_iter().find(|tab| self.holds(&tab.value))
    }

    fn holds(&self, value: &T) -> bool {
        self.value.with(|chosen| chosen.as_ref() == Some(value))
    }

    /// Makes `value` the one chosen, telling `on_change` when it was not.
    fn pick(&self, value: T) {
        if self.value.set_if_changed(Some(value.clone()))
            && let Some(on_change) = &self.on_change
        {
            on_change.run(value);
        }
    }

    /// Whether the tab chosen is one built in the bar that can be used.
    fn is_usable(&self) -> bool {
        self.joined.with(|joined| {
            joined
                .iter()
                .any(|(_, tab)| self.holds(&tab.value) && !tab.disabled.get())
        })
    }

    /// Keeps a tab that can be used chosen, for a bar whose value is its own: where the one chosen goes or is disabled, the enabled one nearest to where it stood, the one after it before the one before.
    fn keep_usable(self: Rc<Self>) {
        let stood = Cell::new(0);
        effect(move || {
            let drawn = self.drawn();
            let at = drawn.iter().position(|tab| self.holds(&tab.value));
            if let Some(at) = at {
                stood.set(at);
            }
            if self.is_usable() {
                return;
            }
            let stood = stood.get();
            let distance = |place: usize| match at {
                None if place >= stood => place + 1 - stood,
                _ => place.abs_diff(stood),
            };
            let nearest = drawn
                .iter()
                .enumerate()
                .filter(|(_, tab)| !tab.disabled.get())
                .min_by_key(|(place, _)| (distance(*place), *place < stood))
                .map(|(_, tab)| tab.value.clone());
            if let Some(nearest) = nearest {
                untrack(|| self.pick(nearest));
            }
        });
    }

    /// The tab past the chosen one the strip's arrows choose, toward the end of the line or its start, passing over a disabled one: `None` past the last or the first.
    fn beside(&self, toward_end: bool) -> Option<T> {
        let drawn = self.drawn();
        let at = drawn.iter().position(|tab| self.holds(&tab.value))?;
        let reachable = |tab: &&Joined<T>| !tab.disabled.get();
        match toward_end {
            true => drawn[at + 1..].iter().find(reachable),
            false => drawn[..at].iter().rev().find(reachable),
        }
        .map(|tab| tab.value.clone())
    }
}

impl<T: Clone + PartialEq + 'static> Walked for Group<T> {
    fn chosen(&self) -> Option<NodeId> {
        self.chosen_tab()?.focus.get().and_then(focus::use_node_of)
    }

    fn can_step(&self, toward_end: bool) -> bool {
        self.beside(toward_end).is_some()
    }

    fn step(&self, toward_end: bool) {
        if let Some(next) = self.beside(toward_end) {
            self.pick(next);
        }
    }
}

fn drawn<T: Clone + 'static>(tabs: &RovingGroup<Joined<T>>) -> Vec<Joined<T>> {
    tabs.drawn()
        .into_iter()
        .filter_map(|id| tabs.get(id))
        .collect()
}

/// The membership a [`tabs`] gives its tabs, found by the type of their value, so a tab whose value is not the bar's type is no tab of it.
#[derive(Membership)]
pub(crate) struct TabsContext<T: 'static> {
    pub(crate) group: Rc<Group<T>>,
}

impl<T> Clone for TabsContext<T> {
    fn clone(&self) -> Self {
        Self {
            group: Rc::clone(&self.group),
        }
    }
}

impl<T: Clone + PartialEq + 'static> TabsContext<T> {
    /// Counts in the tab standing for `value` whose control writes its focus id into `focus`, until the tab is cleaned up, answering the group the arrows walk it in and the member it is there.
    pub(crate) fn join(
        &self,
        focus: RwSignal<Option<FocusId>>,
        value: T,
        disabled: Reactive<bool>,
    ) -> (RovingGroup<Joined<T>>, MemberId) {
        if self.group.value.peek_with(Option::is_none) && !untrack(|| disabled.get()) {
            self.group.value.set(Some(value.clone()));
        }
        let (chosen_in, chosen) = (Rc::clone(&self.group), value.clone());
        let (choosing_in, reached) = (Rc::clone(&self.group), value.clone());
        let tab = Joined {
            value,
            focus,
            disabled,
        };
        let member = self.group.tabs.claim(
            focus,
            move || chosen_in.holds(&chosen),
            move || {
                if choosing_in.activation == TabsActivation::Automatic {
                    choosing_in.pick(reached.clone());
                }
            },
            tab.clone(),
        );
        let joined = self.group.joined;
        joined.update(|joined| joined.push((member, tab)));
        on_cleanup(move || joined.update(|joined| joined.retain(|(of, _)| *of != member)));
        (self.group.tabs.clone(), member)
    }

    /// Whether `value` is the one chosen now.
    pub(crate) fn chosen(&self, value: &T) -> bool {
        self.group.holds(value)
    }

    /// Chooses `value`, telling what follows the bar's value even when it is the one chosen already, since a press on the tab shown asks to see it, and `on_change` only when it was not.
    pub(crate) fn choose(&self, value: T) {
        if self.group.holds(&value) {
            self.group.value.set(Some(value));
        } else {
            self.group.pick(value);
        }
    }

    /// Hands the bar `panel` to build after it, until the tab it belongs to is cleaned up.
    pub(crate) fn offer(&self, panel: Panel<T>) {
        let (panels, tab) = (self.group.panels, panel.tab);
        panels.update(|panels| panels.push(panel));
        on_cleanup(move || panels.update(|panels| panels.retain(|panel| panel.tab != tab)));
    }

    /// Publishes the panel of the tab `tab`, whose box writes its focus id into `panel`, until the panel is cleaned up.
    pub(crate) fn shows(&self, tab: MemberId, panel: RwSignal<Option<FocusId>>) {
        let built = self.group.built;
        effect(move || {
            let id = panel.get();
            built.update(|built| {
                built.retain(|(of, _)| *of != tab);
                built.extend(id.map(|id| (tab, id)));
            });
        });
        on_cleanup(move || built.update(|built| built.retain(|(of, _)| *of != tab)));
    }

    /// The panel of the tab `tab`, once it is built.
    pub(crate) fn panel_of(&self, tab: MemberId) -> Option<FocusId> {
        self.group
            .built
            .with(|built| built.iter().find(|(of, _)| *of == tab).map(|(_, id)| *id))
    }
}

/// A bar of [`tab`](crate::tab)s choosing one value among them, and after it the panel of the tab chosen: the views of one document, the sections of a settings page, the panels of an inspector. Its tabs are the ones built in it whose value is a `T`, each standing for its value.
///
/// The bar is one stop in the tab order, landing on the chosen tab: the arrows of its orientation move focus from tab to tab and choose the one they reach, or leave that to Enter and Space as its `activation` says, wrapping at either end, with Left and Right following the writing direction, and Home and End go to the first and the last, passing over a disabled tab. A press chooses a tab too. A reader hears the bar as a tab list called by its `label`, each tab as selected or not, and the panel shown as a tab panel called by its tab's name.
///
/// A tab's panel is built the first time the tab is chosen and kept from then on, hidden while another is chosen, so what it holds keeps its state and a panel never visited costs nothing. Panels stand under the bar when it is horizontal, and beside it, at its inline end, when it is vertical. A horizontal bar too narrow for its tabs scrolls them sideways, the wheel too, keeping the chosen tab in view and fading them toward each edge past which more of them run, with an arrow at either end that chooses the tab before or after it.
#[props(former(items = "write a `tab` for each, with its `value:`", selected = value, panel = "write what it held in its `tab`", color = "amend its paint with `style:`"))]
pub struct Props<T: Clone + PartialEq + 'static> {
    /// The value of the tab chosen, a signal or a part of a value one holds ([`RwSignal::bind`](telar::RwSignal::bind)), which choosing another sets. `None` (the default) is a bar that keeps its own, starting at the first tab built in it that is not disabled, and going to the nearest such one when the tab chosen goes or is disabled. A value bound here is only ever changed by the person choosing.
    #[props(some, into, default)]
    pub value: Option<Binding<T>>,
    /// Runs with the value of the tab the person chose, by a press, the arrows or the strip's arrows, when it is not the one chosen already, and with the one a bar that keeps its own value went to in place of a tab that went or was disabled.
    #[props(some, default)]
    pub on_change: Option<Handler<fn(T)>>,
    /// What a reader calls the bar: "Inspector sections".
    #[props(into)]
    pub label: Reactive<String>,
    /// How the bar marks the tab chosen: raised out of a track (`Segmented`, the default) or underlined by a line of the accent (`Line`).
    #[props(default)]
    pub appearance: TabsAppearance,
    /// The way the tabs run: side by side (`horizontal`, the default), with the panels under them, or one under the other (`vertical`), as wide as the widest, with the panels beside them and an icon tab's hint beside it rather than below.
    #[props(default = Axis::Horizontal)]
    pub orientation: Axis,
    /// Whether the arrows, Home and End choose the tab they reach (`Automatic`, the default) or only move to it, Enter or Space choosing it (`Manual`).
    #[props(default)]
    pub activation: TabsActivation,
    /// How large the bar is drawn: each tab's height, padding and name, the gaps between them and the arrows that scroll them, as [`ControlSize`] works them out. What a panel holds is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Whether a horizontal bar too narrow for its tabs fades them toward each edge past which more of them run, as a scroll that [fades its edges](telar::LayoutScrollArea::fade_edges) does, so the bar shows it runs on. On by default.
    #[props(default = true)]
    pub fade_edges: bool,
    /// Amends the paint of the bar, its **principal surface**: the rule of a line bar, a band behind the whole bar. See [`telar::amend_surface`] for when a theme token or [`TabsTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
    /// What stands at the end of the bar, for tools that act on the panel shown: after the tabs at the inline end of a horizontal bar, the tabs taking the room left, and under the tabs of a vertical one.
    #[props(default)]
    pub trailing: Children,
    /// The tabs: [`tab`](crate::tab)s whose value is a `T`.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let appearance = props.appearance;
let orientation = props.orientation;
let value: Binding<Option<T>> = match props.value.clone() {
    Some(value) => value.bind(
        |chosen| Some(chosen.clone()),
        |chosen, picked| {
            if let Some(picked) = picked {
                *chosen = picked;
            }
        },
    ),
    None => signal(None).into(),
};
let list = signal(None::<NodeId>);
let tabs = RovingGroup::new(
    match orientation {
        Axis::Horizontal => RovingAxis::Horizontal,
        Axis::Vertical => RovingAxis::Vertical,
    },
    move || list.get(),
);
let group = Rc::new(Group {
    value,
    on_change: props.on_change.clone(),
    size,
    appearance,
    orientation,
    activation: props.activation,
    tabs,
    joined: signal(Vec::new()),
    panels: signal(Vec::new()),
    built: signal(Vec::new()),
});
if props.value.is_none() {
    Rc::clone(&group).keep_usable();
}
let panels = group.panels;
let walked: Rc<dyn Walked> = group.clone();
let in_bar = TabsContext { group };
let line = appearance == TabsAppearance::Line;
let tokens = memo(TabsTokens::current);
let track = move || match line {
    true => Color::TRANSPARENT,
    false => shared::surface_alt(),
};
let inset = move || match line {
    true => 0.0,
    false => tokens.get().inset(size),
};
let tab_gap = match line {
    true => shared::gap_sm(size),
    false => shared::gap_xs(size),
};
let rule = move || match line {
    true => shared::border_width(),
    false => 0.0,
};
let ends = props.trailing.is_handed();

[view]
if orientation == Axis::Horizontal
    col
        // A line bar stands what it holds on its bottom edge, so the line marking the chosen tab lies over the rule.
        row shrink:0 align:(if line { AlignItems::END } else { AlignItems::CENTER }) gap:(shared::gap_md(size))
                stroke:(shared::border()) stroke_width_bottom:(rule()) surface:props.style
            row role:tablist a11y_label:$props.label track_node_id:list shrink:1 min_width:0 fill:(track()) radius:($tokens.radius() + inset()) pad:(inset())
                tab_strip size:size fade_edges:props.fade_edges walked:(walked.clone())
                    row gap:tab_gap
                        children props.children member_of:in_bar
            if ends
                row grow:1 shrink:0 justify:end align:center gap:(shared::gap_sm(size))
                    children props.trailing
        col grow:1 min_height:0
            for panel in $panels key panel.tab
                tab_panel panel:(panel.peek()) tabs:(in_bar.clone())
else
    row
        col shrink:0 gap:(shared::gap_md(size)) stroke:(shared::border()) stroke_width_end:(rule()) surface:props.style
            col role:tablist oriented:(Axis::Vertical) a11y_label:$props.label track_node_id:list gap:tab_gap fill:(track()) radius:($tokens.radius() + inset()) pad:(inset())
                children props.children member_of:in_bar
            if ends
                col gap:(shared::gap_sm(size))
                    children props.trailing
        col grow:1 min_width:0
            for panel in $panels key panel.tab
                tab_panel panel:(panel.peek()) tabs:(in_bar.clone())
