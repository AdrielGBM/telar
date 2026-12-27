[logic]
use std::f32::consts::FRAC_1_SQRT_2;
use std::time::Duration;

use crate::display::avatar::avatar_group::AvatarGroupContext;
use crate::layout::control_part::control_part::PartMember;
use crate::look::ToneLook;
use crate::shared::trigger::TriggerMember;
use crate::shared::{self, IconContent, IconContentProps, IconContentSize, icon_content};
use crate::strings;
use telar::focus::FocusId;
use telar::{ControlSize, ImageSource, Look, Rect, Tone, Variant, delayed, use_membership};

/// The avatars' own tokens, which an application's theme supplies through a `#[theme(extension)]` field: an [`avatar`]'s and an [`avatar_group`](crate::avatar_group)'s.
///
/// Every field left `None` takes the value named beside it, read as an avatar paints, so a theme that moves a role still moves every avatar it has not given a value of its own.
#[derive(Clone, Debug, Default, PartialEq, telar::ComponentTokens)]
pub struct AvatarTokens {
    /// Corner radius of an avatar and of a group's count. `None` rounds it whole, a disc; a class with a `radius:` squares one avatar off, a team's or a file's.
    #[token(or = || BorderRadius::FULL)]
    pub radius: Option<f32>,
    /// Width of the ring in the theme's `surface` drawn round each avatar of a group, so where one overlaps the next its edge reads, and round an indicator, so it reads over the picture. `None` is the theme's `border_width_strong`.
    #[token(or = shared::border_width_strong)]
    pub ring: Option<f32>,
    /// How far each avatar of a group lies over the one before it, at the regular size, scaled with the group's own. `None` is [`gap_md`](crate::metrics::gap_md).
    #[token(or = shared::gap_md, scaled)]
    pub overlap: Option<f32>,
    /// Whether an avatar with no picture is filled with a hue worked out from its label, the same every time it is drawn, so the people of a list tell apart at a glance; `false` fills every one with the theme's neutral. Its initials are drawn in an ink that reads on the fill. `None` is `true`.
    #[token(or = || true)]
    pub name_hues: Option<bool>,
    /// How long a picture still loading is waited for before the initials stand in, so a picture that arrives quickly never shows them for a moment first. `None` is 600 ms.
    #[token(or = || Duration::from_millis(600))]
    pub stand_in_delay: Option<Duration>,
}

/// A picture of a person or a thing, a collaborator on a file, the author of a version, with their initials in its place where there is no picture.
///
/// A reader hears it once, as a picture named by its `label`, the person's name, followed by what its `indicator` says; the picture and the initials say nothing of their own. The initials are the first letter of the label's first word and of its last, so "Ada Lovelace" is "AL" and "Mira" is "M", unless `initials` gives them ("AL" for "Dr. Ada Lovelace"); an `icon` stands in their place for a thing that has no initials, a team or a bot. They stand in where the picture is missing or cannot be had, and where it is still loading once [`AvatarTokens::stand_in_delay`] has passed, so a picture that arrives quickly shows no initials for a moment first; until then the avatar is its fill alone. With no picture it is filled with a hue worked out from the label, the same each time it is drawn, unless the theme turns that off ([`AvatarTokens::name_hues`]).
///
/// It is a control's height square, as its `size` says, unless its call says otherwise: `width:96` draws the disc of a profile page 96 px across, as tall as it is wide, and its corner, initials, icon and indicator grow with it.
///
/// An `indicator` is a dot on its bottom end corner, the bottom left in right-to-left text, in its `indicator_tone`, or holding an `indicator_icon`: "Online" on a dot in `success`. Its words join the avatar's name, since a colored dot alone says nothing to a reader.
///
/// Set in the `trigger` slot of a [`menu`](crate::menu), a [`popover`](crate::popover), a [`dialog`](crate::dialog) or a [`drawer`](crate::drawer), it joins it as every control there does ([`TriggerMember`]): a button by its name that a press, Enter or Space opens and shuts what the component shows with, heard expanded while that is open and pointing at it, the account menu an avatar in a toolbar opens. It draws no caret there, since the mark would break its shape. Elsewhere it is no control and no Tab stop.
///
/// In an [`avatar_group`](crate::avatar_group) it lies over the one before it, ringed in the theme's `surface`, at the group's size.
pub struct Props {
    /// Who or what the avatar stands for, "Ada Lovelace": the name a reader hears it by, and where its initials and its hue are taken from.
    #[props(into)]
    pub label: Reactive<String>,
    /// The picture: a decoded `ImageData`, or where a load of one stands (an `ImageSource`, a signal of one, or an asset loader's state), followed as it changes. Fitted to cover the avatar, cut to its shape. `None` (the default) is no picture, the initials in its place.
    #[props(some, into, default)]
    pub src: Option<Reactive<ImageSource>>,
    /// The letters drawn where there is no picture, in place of the ones worked out from the label: "AL" for "Dr. Ada Lovelace", whose first word is a title. Drawn as given and, like the worked-out ones, heard by no reader, who hears the label. `None` (the default) works them out.
    #[props(some, into, default)]
    pub initials: Option<Reactive<String>>,
    /// Drawn in place of the initials where there is no picture: an icon, `set:name` (`icon:"lucide:users"`), or one of the catalog's marks, as a [`button`](crate::button)'s icon is; or content of the caller's ([`IconContent::drawn`]), centered in the avatar and cut to its shape, which `width:100% height:100%` fills: an application's own icon, a picture that is drawn rather than decoded.
    #[props(some, into, default)]
    pub icon: Option<IconContent>,
    /// How large the avatar is drawn beside controls, a control's height square, and its initials, icon and indicator with it, as [`ControlSize`] works them out; the `width:` of its call draws it at any other size. `None` (the default) is the regular size, or in an [`avatar_group`](crate::avatar_group) the group's, which an avatar there takes alone: one given a size of its own in a group is refused.
    #[props(some, default)]
    pub size: Option<ControlSize>,
    /// What the dot on the avatar's bottom end corner says, which a reader hears after its name: "Online", "Away". `None` (the default) draws no dot.
    #[props(some, into, default)]
    pub indicator: Option<Reactive<String>>,
    /// What the indicator's color says: a named tone, or a color of the caller's, filling the dot.
    #[props(into, default)]
    pub indicator_tone: Reactive<Tone>,
    /// Drawn on the indicator, which grows to hold it: an icon, or one of the catalog's marks, in the ink that reads on its tone.
    #[props(some, into, default)]
    pub indicator_icon: Option<IconContent>,
    /// Amends the paint of the avatar — its **principal surface**, the shape its picture or initials are cut to — a `radius:` squaring it off included. See [`telar::amend_surface`] for when a theme token or [`AvatarTokens`] is the right instrument instead.
    #[props(some, default)]
    pub style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
}

/// What an avatar shows of itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Face {
    /// The picture, which has arrived.
    Picture,
    /// The initials, or the icon in their place.
    StandIn,
    /// The fill alone, while a picture loading is still waited for.
    Waiting,
}

/// How much of the avatar's side its initials stand: two letters fit inside the disc with room round them.
const INITIALS_SHARE: f32 = 0.4;
/// How many hues the labels are spread over: few enough that neighbors stay apart, enough that a list of people rarely repeats one.
const HUES: u32 = 12;

/// The initials of `label`: the first letter of its first word and of its last, upper-cased, read from the first letter or digit of each word so "(Ada)" is "A".
fn initials_of(label: &str) -> String {
    let mut firsts = label
        .split_whitespace()
        .filter_map(|word| word.chars().find(|c| c.is_alphanumeric()));
    let first = firsts.next();
    let last = firsts.last();
    let mut initials: String = first.into_iter().flat_map(char::to_uppercase).collect();
    if let Some(last) = last {
        // Two letters of a joining script set side by side would join into one word, so a non-joiner keeps them the two letters they are.
        if first.is_some_and(joins) && joins(last) {
            initials.push('\u{200C}');
        }
        initials.extend(last.to_uppercase());
    }
    initials
}

/// Whether `letter` is of a script whose letters join the ones beside them.
fn joins(letter: char) -> bool {
    matches!(letter, '\u{0600}'..='\u{077F}' | '\u{07C0}'..='\u{07FF}' | '\u{0840}'..='\u{08FF}')
}

/// The hue `label` is filled with: one of [`HUES`] around the circle, the same for the same label in every run and on every target.
fn hue_of(label: &str) -> Tone {
    let hash = label.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    let turn = (hash % HUES) as f32 / HUES as f32;
    Tone::Color(Color::from_oklch(0.52, 0.13, turn * 360.0))
}

/// The size an indicator holding an icon draws it at: a step below the avatar's, so the dot stays a corner of it.
fn indicator_icon_size(size: ControlSize) -> ControlSize {
    match size {
        ControlSize::Large => ControlSize::Regular,
        ControlSize::Regular | ControlSize::Small => ControlSize::Small,
    }
}

/// How far the indicator stands in from the bottom and end edges, `diameter` across, so its center lies on the avatar's corner: on the arc a `corner` paints, halfway round it.
fn indicator_inset(corner: f32, diameter: f32) -> f32 {
    corner * (1.0 - FRAC_1_SQRT_2) - diameter / 2.0
}

let group = use_membership::<AvatarGroupContext>();
let size = match (&group, props.size) {
    (Some(_), Some(_)) => {
        return Err(LayoutError::Engine(
    "avatar: an avatar in a group is drawn at the group's size, so its `size` goes on the `avatar_group`".into(),
));
    }
    (Some(group), None) => group.size,
    (None, size) => size.unwrap_or_default(),
};
let opener = TriggerMember::find();
let opens = opener.opens();
let held: RwSignal<Option<FocusId>> = signal(None);
opener.claim(held);
let unavailable = opener.disabled(Reactive::default());
let part = PartMember::find();
let reach = part.reached_by(held, {
    let unavailable = unavailable.clone();
    move || opens && !unavailable()
});
let answer = opener.on_key();
let kept = opener.consumes();
if let Some(answer) = answer.clone() {
    let kept = kept.clone();
    part.hears(answer, move || kept().unwrap_or_default());
}
let press = opens.then(|| {
    let opener = opener.clone();
    Handler::from(move |_: Press| {
        part.pressed();
        opener.press();
    })
});
let lies_over = {
    let group = group.clone();
    move || group.as_ref().map_or(0.0, AvatarGroupContext::overlap)
};
let tokens = memo(AvatarTokens::current);
let laid = signal(Rect::default());
let across = move || match laid.get().width {
    width if width > 0.0 => width,
    _ => shared::control_height(size),
};
let side = move || match laid.get().height {
    height if height > 0.0 => across().min(height),
    _ => across(),
};
let grown = move |length: f32| (length * side() / shared::control_height(size)).round();
let icon_side = move || grown(shared::icon_size(size));
let indicator_icon_side = move || grown(shared::icon_size(indicator_icon_size(size)));
let corner = {
    let style = props.style.clone();
    move || {
        shared::painted_corner(
            tokens.get().radius(),
            Rect::new(0.0, 0.0, side(), side()),
            &style,
        )
        .min(side() / 2.0)
    }
};
let source = props.src.clone();
let waited = delayed(
    false,
    |loading| match loading {
        true => AvatarTokens::current().stand_in_delay(),
        false => Duration::ZERO,
    },
    {
        let source = source.clone();
        move || {
            let source = source.as_ref().map(Reactive::get);
            matches!(source, Some(ImageSource::Loading))
        }
    },
);
let face = memo({
    let source = source.clone();
    move || match source.as_ref().map(Reactive::get) {
        Some(ImageSource::Ready(_)) => Face::Picture,
        Some(ImageSource::Loading) if !waited.get() => Face::Waiting,
        _ => Face::StandIn,
    }
});
let picture_now = move || source.as_ref().map(Reactive::get).unwrap_or_default();
let initials = {
    let (label, given) = (props.label.clone(), props.initials.clone());
    memo(move || match &given {
        Some(initials) => initials.get(),
        None => initials_of(&label.get()),
    })
};
let fill = {
    let label = props.label.clone();
    ToneLook::shown(
        Reactive::of(move || match tokens.get().name_hues() {
            true => hue_of(&label.get()),
            false => Tone::Neutral,
        }),
        Variant::Solid,
    )
};
let name = {
    let (label, indicator) = (props.label.clone(), props.indicator.clone());
    move || match &indicator {
        None => label.get(),
        Some(words) => strings::text_with(
            strings::WITH_INDICATOR,
            &[("name", &label.get()), ("indicator", &words.get())],
        ),
    }
};
let mark = ToneLook::shown(props.indicator_tone.clone(), Variant::Solid);
let ring = move || tokens.get().ring();
let mark_icon = props.indicator_icon.clone();
let mark_across = {
    let shows_icon = mark_icon.is_some();
    move || match shows_icon {
        true => shared::side_around(indicator_icon_side(), ring()),
        false => grown(shared::gap_md(size)) + ring() * 2.0,
    }
};
let mark_inset = {
    let (corner, mark_across) = (corner.clone(), mark_across.clone());
    move || indicator_inset(corner(), mark_across())
};

[view]
row role:(if opens { Role::Button } else { Role::Drawing }) a11y_label:(name())
        track_focus_id:held reached_by:reach on_press:(press.clone()) on_key:answer consumes_keys:(kept()) disabled:(unavailable())
        track_rect:laid width:(shared::control_height(size)) height:(across()) shrink:0 margin_start:(-lies_over()) radius:(corner()) fill:transparent
    row align:center justify:center width:100% height:100% clip a11y:hidden
            fill:(fill.fill($text.ink)) color:(fill.ink($text.ink)) radius:(corner()) surface:props.style
            font_size:(side() * INITIALS_SHARE) font_weight:$theme.font_weight_strong
        match $face as shown key *shown
            Face::Picture
                image src:(picture_now()) alt:"" fit:cover width:100% height:100%
            Face::StandIn
                if let Some(IconContent::Drawn(content)) = props.icon.clone()
                    children content
                else if let Some(icon) = props.icon.clone()
                    icon_content icon:icon size:(IconContentSize::Side(Reactive::of(icon_side)))
                else
                    text "{$initials}" text_wrap:nowrap
            Face::Waiting
                row
    if group.is_some()
        row absolute:fill radius:(corner()) stroke:(shared::surface()) stroke_width:(ring()) a11y:hidden
    if opens
        row absolute:fill radius:(corner()) cursor:pointer a11y:hidden
                hover_style(fill:(shared::hover_wash())) active_style(fill:(shared::pressed_wash()))
    if props.indicator.is_some()
        row absolute inset_end:(mark_inset()) inset_bottom:(mark_inset()) width:(mark_across()) height:(mark_across())
                align:center justify:center radius:(BorderRadius::FULL) a11y:hidden
                fill:(mark.fill($text.ink)) color:(mark.ink($text.ink)) stroke:(shared::surface()) stroke_width:(ring())
            if let Some(icon) = mark_icon.clone()
                icon_content icon:icon size:(IconContentSize::Side(Reactive::of(indicator_icon_side)))
