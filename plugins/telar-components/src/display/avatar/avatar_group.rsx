[logic]
use std::rc::Rc;

use crate::look::ToneLook;
use crate::shared::{self, IconContent, IconContentProps, icon_content};
use crate::{AvatarTokens, strings};
use telar::{ControlSize, Look, Membership, Tone, Variant};

/// The membership an [`avatar_group`] builds its avatars with: the size they are drawn at and how far each lies over the one before it.
#[derive(Clone, Membership)]
pub(crate) struct AvatarGroupContext {
    pub(crate) size: ControlSize,
    overlap: Rc<dyn Fn() -> f32>,
}

impl AvatarGroupContext {
    /// How far an avatar of the group lies over the one before it, now.
    pub(crate) fn overlap(&self) -> f32 {
        (self.overlap)()
    }
}

/// [`avatar`](crate::avatar)s set side by side, each lying over the one before it toward the reading direction and ringed in the theme's `surface` so its edge reads where it does: the people editing a file, the authors of a thread.
///
/// A reader hears a group named by its `label`, holding each avatar by its name in turn, and then how many more there are where it leaves some out (`more`): drawn at its end as a disc of the neutral wash laid on the theme's `surface`, so the avatar it lies over does not show through, "+3" or an icon in place of the count, and heard as "3 more" in the reader's locale.
pub struct Props {
    /// What the group is, the name a reader hears it by: "People editing this file".
    #[props(into)]
    pub label: Reactive<String>,
    /// How large its avatars and the count at its end are drawn, and how far the avatars lie over each other, as [`ControlSize`] works them out. An avatar in a group takes no size of its own.
    #[props(default)]
    pub size: ControlSize,
    /// How many more there are than the group shows, drawn at its end as "+3" and heard as "3 more". `0` (the default) draws nothing there.
    #[props(into, default)]
    pub more: Reactive<usize>,
    /// Drawn in place of the count, which a reader still hears: an icon, `set:name` (`more_icon:"lucide:ellipsis"`), or one of the catalog's marks.
    #[props(some, into, default)]
    pub more_icon: Option<IconContent>,
    /// The avatars, in the order they are read.
    #[props(default)]
    pub children: Children,
}

let size = props.size;
let tokens = memo(AvatarTokens::current);
let overlap = move || tokens.get().overlap(size);
let avatars = {
    let (children, context) = (
        props.children.clone(),
        AvatarGroupContext {
            size,
            overlap: Rc::new(overlap),
        },
    );
    Children::new(move || children.build_with_membership(context.clone()))
};
let side = move || shared::control_height(size);
let more = props.more.clone();
let counted = {
    let more = more.clone();
    move || strings::text_with(strings::MORE, &[("count", &more.get().to_string())])
};
let wash = ToneLook::shown(Reactive::default_to(|| Tone::Neutral), Variant::Soft);

[view]
row role:group a11y_label:$props.label align:center pad_start:(overlap())
    children avatars
    if $more > 0
        row a11y_label:(counted()) height:(side()) min_width:(side()) shrink:0 margin_start:(-overlap())
                align:center justify:center pad_x:(shared::gap_xs(size)) radius:($tokens.radius())
                fill:(wash.fill($text.ink).over(shared::surface())) color:(wash.ink($text.ink))
                font_size:(size.text_scale() * shared::CAPTION_RATIO)em font_weight:$theme.font_weight_strong
            if let Some(icon) = props.more_icon.clone()
                icon_content icon:icon size:size
            else
                text "+{$more}" text_wrap:nowrap
            row absolute:fill radius:($tokens.radius()) stroke:(shared::surface()) stroke_width:($tokens.ring()) a11y:hidden
