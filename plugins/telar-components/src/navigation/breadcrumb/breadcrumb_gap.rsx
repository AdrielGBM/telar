[logic]
use crate::navigation::breadcrumb::context::BreadcrumbContext;
use crate::shared::Mark;
use crate::strings;

/// What a [`breadcrumb`](crate::breadcrumb) draws in place of the crumbs it leaves out: a button drawn as an ellipsis, named "Show path", opening a menu of them, each followed or pressed as it is chosen.
pub(crate) struct Props {
    /// The breadcrumb's trail, which says which crumbs are left out.
    pub trail: BreadcrumbContext,
}

let size = props.trail.size();
let choose = {
    let trail = props.trail.clone();
    move |at: usize| trail.choose(at)
};
let left_out = {
    let trail = props.trail.clone();
    move || trail.left_out()
};

[view]
menu on_activate:choose size:size
    button slot:"trigger" icon:Mark::Ellipsis label:(strings::text(strings::SHOW_PATH)) variant:ghost tone:ink size:size
    for (at, crumb) in left_out()
        item key:at label:(crumb.label.clone()) disabled:(!crumb.acts())
