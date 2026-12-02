[logic]
use std::cell::Cell;
use std::rc::Rc;

use crate::navigation::tabs::strip::{TabStripProps, Walked, tab_strip};
use crate::shared::{self, members::Members};
use telar::focus::{self, FocusId};
use telar::{
    Axis, ControlSize, Membership, NodeId, RovingAxis, RovingGroup, effect, on_cleanup,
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
pub enum TabsVariant {
    /// The tabs stand in a quiet rounded track, and the chosen one is raised out of it on the surface, in the ink around the bar: a choice among views of one thing.
    #[default]
    Segmented,
    /// The tabs stand on a rule along the bar's edge, and the chosen one is marked by a line of the accent over that rule: the sections of a page or a panel.
    Line,
}

/// Which build of its tabs a [`tabs`] is making: the tabs in its bar, or the panels after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pass {
    Bar,
    Panels,
}

/// A tab of the bar, as the arrows and the strip read it.
#[derive(Clone)]
struct Joined<T> {
    at: usize,
    value: T,
    focus: RwSignal<Option<FocusId>>,
    disabled: Reactive<bool>,
}

/// What a [`tab`](crate::tab) learns from the [`tabs`] it is built in: how the bar is drawn, which value is chosen, where it stands among the others, and which panel it shows.
pub(crate) struct Group<T: 'static> {
    value: RwSignal<T>,
    pub(crate) size: ControlSize,
    pub(crate) variant: TabsVariant,
    pub(crate) orientation: Axis,
    tabs: Members<Joined<T>>,
    roving: RovingGroup,
    joined: Cell<usize>,
    panels: RwSignal<Vec<(T, FocusId)>>,
}

impl<T: Clone + PartialEq + 'static> Group<T> {
    fn drawn(&self) -> Vec<Joined<T>> {
        drawn(&self.tabs)
    }

    fn chosen_tab(&self) -> Option<Joined<T>> {
        self.drawn()
            .into_iter()
            .find(|tab| self.value.with(|chosen| *chosen == tab.value))
    }

    /// The tab past the chosen one the strip's arrows choose, toward the end of the line or its start, passing over a disabled one: `None` past the last or the first.
    fn beside(&self, toward_end: bool) -> Option<T> {
        let drawn = self.drawn();
        let at = drawn
            .iter()
            .position(|tab| self.value.with(|chosen| *chosen == tab.value))?;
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
        self.chosen_tab()?
            .focus
            .get()
            .and_then(focus::track_node_of)
    }

    fn can_step(&self, toward_end: bool) -> bool {
        self.beside(toward_end).is_some()
    }

    fn step(&self, toward_end: bool) {
        if let Some(next) = self.beside(toward_end) {
            self.value.set(next);
        }
    }
}

fn drawn<T: Clone + 'static>(tabs: &Members<Joined<T>>) -> Vec<Joined<T>> {
    tabs.drawn()
        .into_iter()
        .filter_map(|id| tabs.get(id))
        .collect()
}

/// The membership a [`tabs`] gives its tabs, found by the type of their value, so a tab whose value is not the bar's type is no tab of it. Each tab is built twice, once in the bar and once among the panels, and `pass` says which.
pub(crate) struct TabsContext<T: 'static> {
    pub(crate) group: Rc<Group<T>>,
    pub(crate) pass: Pass,
}

impl<T> Clone for TabsContext<T> {
    fn clone(&self) -> Self {
        Self {
            group: Rc::clone(&self.group),
            pass: self.pass,
        }
    }
}

impl<T: 'static> Membership for TabsContext<T> {}

impl<T: Clone + PartialEq + 'static> TabsContext<T> {
    /// Counts in the tab standing for `value` whose control writes its focus id into `focus`, until the tab is cleaned up, answering its place among the tabs the arrows walk.
    pub(crate) fn join(
        &self,
        focus: RwSignal<Option<FocusId>>,
        value: T,
        disabled: Reactive<bool>,
    ) -> (RovingGroup, usize) {
        let at = self.group.joined.get();
        self.group.joined.set(at + 1);
        self.group.tabs.claim(
            focus,
            Joined {
                at,
                value,
                focus,
                disabled,
            },
        );
        (self.group.roving.clone(), at)
    }

    /// Whether `value` is the one chosen now.
    pub(crate) fn chosen(&self, value: &T) -> bool {
        self.group.value.with(|chosen| chosen == value)
    }

    /// Chooses `value`, telling what follows the bar's value even when it is the one chosen already: a press on the tab shown asks to see it.
    pub(crate) fn choose(&self, value: T) {
        self.group.value.set(value);
    }

    /// Publishes the panel of the tab standing for `value`, whose box writes its focus id into `panel`, until the tab is cleaned up.
    pub(crate) fn shows(&self, value: T, panel: RwSignal<Option<FocusId>>) {
        let panels = self.group.panels;
        let held = value.clone();
        effect(move || {
            let id = panel.get();
            panels.update(|panels| {
                panels.retain(|(of, _)| *of != held);
                panels.extend(id.map(|id| (held.clone(), id)));
            });
        });
        on_cleanup(move || panels.update(|panels| panels.retain(|(of, _)| *of != value)));
    }

    /// The panel the tab standing for `value` shows, once it is built.
    pub(crate) fn panel_of(&self, value: &T) -> Option<FocusId> {
        self.group
            .panels
            .with(|panels| panels.iter().find(|(of, _)| of == value).map(|(_, id)| *id))
    }

    fn in_pass(&self, pass: Pass) -> Self {
        Self {
            group: Rc::clone(&self.group),
            pass,
        }
    }
}

/// The space between the bar and the panel shown after it.
pub(crate) fn panel_gap(orientation: Axis, size: ControlSize) -> f32 {
    match orientation {
        Axis::Horizontal => shared::gap_md(size),
        Axis::Vertical => shared::gap_lg(size),
    }
}

/// A bar of [`tab`](crate::tab)s choosing one value among them, and after it the panel of the tab chosen: the views of one document, the sections of a settings page, the panels of an inspector. Its tabs are the ones built in it whose value is a `T`, each standing for its value.
///
/// The bar is one stop in the tab order, landing on the chosen tab: the arrows of its orientation move focus from tab to tab and choose the one they reach, wrapping at either end, with Left and Right following the writing direction, and Home and End go to the first and the last, passing over a disabled tab. A press chooses a tab too. A reader hears the bar as a tab list called by its `label`, each tab as selected or not, and the panel shown as a tab panel called by its tab's name.
///
/// A tab's panel is built the first time the tab is chosen and kept from then on, hidden while another is chosen, so what it holds keeps its state and a panel never visited costs nothing. Panels stand under the bar when it is horizontal, and beside it, at its inline end, when it is vertical. A horizontal bar too narrow for its tabs scrolls them sideways, the wheel too, keeping the chosen tab in view, with an arrow at either end that chooses the tab before or after it.
pub struct Props<T: Clone + PartialEq + 'static> {
    /// The value of the tab chosen, which choosing another sets.
    pub value: RwSignal<T>,
    /// What a reader calls the bar: "Inspector sections". `None` (the default) leaves it unnamed.
    #[props(some, into, default)]
    pub label: Option<Reactive<String>>,
    /// How the bar marks the tab chosen: raised out of a track (`Segmented`, the default) or underlined by a line of the accent (`Line`).
    #[props(default)]
    pub variant: TabsVariant,
    /// The way the tabs run: side by side (`horizontal`, the default), with the panels under them, or one under the other (`vertical`), as wide as the widest, with the panels beside them.
    #[props(default = Axis::Horizontal)]
    pub orientation: Axis,
    /// How large the bar is drawn: each tab's height, padding and name, the gaps between them and the arrows that scroll them, as [`ControlSize`] works them out. What a panel holds is sized where it is written.
    #[props(default)]
    pub size: ControlSize,
    /// Amends the paint of the bar, its **principal surface**: the rule of a line bar, a band behind the whole bar. See [`telar::SurfaceStyle`] for when a theme token or [`TabsTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<SurfaceAmendment>,
    /// What stands at the end of the bar, for tools that act on the panel shown: after the tabs at the inline end of a horizontal bar, the tabs taking the room left, and under the tabs of a vertical one.
    #[props(default)]
    pub end: Children,
    /// The tabs: [`tab`](crate::tab)s whose value is a `T`.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let variant = props.variant;
let orientation = props.orientation;
let value = props.value;
let list = signal(None::<NodeId>);
let tabs: Members<Joined<T>> = Members::new(move || list.get());
let roving = {
    let (chosen_in, choosing_in) = (tabs.clone(), tabs.clone());
    let axis = match orientation {
        Axis::Horizontal => RovingAxis::Horizontal,
        Axis::Vertical => RovingAxis::Vertical,
    };
    RovingGroup::new(
        axis,
        move || {
            drawn(&chosen_in)
                .into_iter()
                .find(|tab| value.with(|chosen| *chosen == tab.value))
                .map(|tab| tab.at)
        },
        move |at| {
            // Read out before choosing, which may build tabs again and count them in.
            let reached = drawn(&choosing_in).into_iter().find(|tab| tab.at == at);
            if let Some(reached) =
                reached.filter(|tab| value.with(|chosen| *chosen != tab.value))
            {
                value.set(reached.value);
            }
        },
    )
};
let group = Rc::new(Group {
    value,
    size,
    variant,
    orientation,
    tabs,
    roving,
    joined: Cell::new(0),
    panels: signal(Vec::new()),
});
let walked: Rc<dyn Walked> = group.clone();
let in_bar = TabsContext {
    group,
    pass: Pass::Bar,
};
let in_panels = in_bar.in_pass(Pass::Panels);
let name = {
    let label = props.label.clone();
    move || label.as_ref().map(Reactive::get).unwrap_or_default()
};
let line = variant == TabsVariant::Line;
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
let ends = props.end.is_handed();

[view]
if orientation == Axis::Horizontal
    col
        // A line bar stands what it holds on its bottom edge, so the line marking the chosen tab lies over the rule.
        row shrink:0 align:(if line { AlignItems::END } else { AlignItems::CENTER }) gap:(shared::gap_md(size))
                stroke:(shared::border()) stroke_bottom:(rule()) surface:props.style
            row role:tablist a11y_label:(name()) node_id:list shrink:1 min_width:0 fill:(track()) radius:($tokens.radius() + inset()) pad:(inset())
                tab_strip size:size walked:(walked.clone())
                    row gap:tab_gap
                        children props.children member_of:in_bar
            if ends
                row grow:1 shrink:0 justify:end align:center gap:(shared::gap_sm(size))
                    children props.end
        col grow:1 min_height:0
            children props.children member_of:in_panels
else
    row
        col shrink:0 gap:(shared::gap_md(size)) stroke:(shared::border()) stroke_end:(rule()) surface:props.style
            col role:tablist a11y_label:(name()) node_id:list gap:tab_gap fill:(track()) radius:($tokens.radius() + inset()) pad:(inset())
                children props.children member_of:in_bar
            if ends
                col gap:(shared::gap_sm(size))
                    children props.end
        col grow:1 min_width:0
            children props.children member_of:in_panels
