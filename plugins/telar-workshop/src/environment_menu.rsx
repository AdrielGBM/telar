[logic]
use telar::LocaleTag;
use telar_components::{
    ButtonProps, GroupProps, ItemProps, ItemToggle, MenuProps, SeparatorProps, SubmenuProps,
    button, group, item, menu, separator, submenu,
};

use crate::canvas_toolbar::{Choice, Environment, Offer};
use crate::locale_dialog::{LocaleDialogProps, locale_dialog};
use crate::state::WorkshopState;
use crate::strings::{self, SETTINGS};

/// The top bar's preview settings as one menu: the mode, locale, direction and background every canvas is shown in, each a row naming the one in use that opens a submenu of its choices, then reduced motion and high contrast, switched on and off.
pub(crate) struct Props {
    pub state: WorkshopState,
}

let other = signal(false);
let canvas = props.state.canvas_settings();
let environment = Environment::new(&props.state, other);
let show = move |locale: LocaleTag| canvas.update(|settings| settings.locale = Some(locale));

[view]
row align:center
    menu
        button slot:"trigger" label:(strings::text(SETTINGS)) variant:ghost tone:ink
        for choice in environment.choices
            view choice with:choice
        separator
        for switch in environment.switches
            item label:(strings::text(switch.name)) toggle:ItemToggle::Switch selected:switch.state disabled:switch.disabled
    locale_dialog open:other show:show

[view "choice" with:(choice: Choice)]
submenu label:(strings::text(choice.name)) detail:choice.shown
    for offer in choice.loose()
        view offer with:offer
    for headed in choice.headed()
        group label:(strings::text(headed.heading))
            for offer in headed.offers
                view offer with:offer
    for other in choice.other.iter()
        item label:(strings::text(other.name)) on_press:other.ask

[view "offer" with:(offer: Offer)]
let detail = offer.detail.clone()
item label:(offer.label.text()) detail:detail toggle:ItemToggle::Radio selected:offer.picked
