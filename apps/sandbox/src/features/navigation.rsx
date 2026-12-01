[logic]
use crate::shared::components::card::{CardProps, card};
use crate::shared::components::code_line::{CodeLineProps, code_line};
use crate::shared::components::doc_header::{DocHeaderProps, doc_header};
use crate::shared::components::example::{ExampleProps, example};
let tab = signal(0usize);
let pages = TabPanelLink::new();
let open = signal(true);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pane {
    Overview,
    Pricing,
    Team,
}

impl Pane {
    const ALL: [Pane; 3] = [Pane::Overview, Pane::Pricing, Pane::Team];

    fn slug(self) -> &'static str {
        match self {
            Pane::Overview => "overview",
            Pane::Pricing => "pricing",
            Pane::Team => "team",
        }
    }
}

impl Route for Pane {
    fn to_location(&self) -> Location {
        Location::from_segments(["navigation", self.slug()])
    }

    fn from_location(location: &Location) -> Option<Self> {
        match location.segments() {
            [section, slug] if section == "navigation" => {
                Pane::ALL.into_iter().find(|pane| pane.slug() == slug)
            }
            _ => None,
        }
    }
}

// Following the address makes this stack the app's history: the browser's back and forward, a `--location` argument and an Android link all land on a pane.
let panes = Navigator::new(Pane::Overview).follow_location();
let address = memo(move || location_format().format(&panes.location()));
let depth = memo(move || panes.depth());

[view]
col gap:20
    doc_header kicker:"NAVIGATION" title:"Tabs, accordion & address" desc:"tabs is a bound selected-index bar, one Tab stop walked with the arrows; a TabPanelLink joins it to the tab_panel whose content reactive ifs swap. accordion is a stack of collapsible items that push what follows as they open. Both are components."
    example title:"tabs — a bound index, and the panel it shows"
        card gap:10
            tabs selected:tab items:vec!["Overview","Pricing","Team"] panel:(pages.clone())
            tab_panel link:(pages.clone())
                if $tab == 0
                    text "Overview — what the product does." font_size:14 color:$theme.ink
                if $tab == 1
                    text "Pricing — plans and limits." font_size:14 color:$theme.ink
                if $tab == 2
                    text "Team — who is behind it." font_size:14 color:$theme.ink
        code_line code:"tabs selected:tab items:vec!['Overview','Pricing','Team'] panel:(pages.clone())   >   tab_panel link:(pages.clone())"
    example title:"accordion — items that open one at a time, one bound to a signal"
        card gap:10
            accordion
                accordion_item title:"Shipping details" open:open
                    text "Ships in 2–3 business days. Free over $50." font_size:14 color:$theme.muted
                accordion_item title:"Returns"
                    text "Free returns within 30 days." font_size:14 color:$theme.muted
            text "open · {$open}" font_size:13 color:$theme.muted
        code_line code:"accordion  >  accordion_item title:'Shipping details' open:open  >  …body…"
    example title:"follow_location — a page stack that is the app's address"
        card gap:10
            row gap:8 wrap
                button label:"Overview" on_press:(|| { panes.push(Pane::Overview) })
                button label:"Pricing" on_press:(|| { panes.push(Pane::Pricing) })
                button label:"Team" on_press:(|| { panes.push(Pane::Team) })
                button label:"Back" variant:ghost on_press:(|| { navigate_back(); })
            text "{$address} · {$depth} deep" font_size:14 color:$theme.ink
            text "Open it again with --location {$address} on desktop or in a terminal, or reload the page on the web." font_size:13 color:$theme.muted
        code_line code:"let panes = Navigator::new(Pane::Overview).follow_location();"
