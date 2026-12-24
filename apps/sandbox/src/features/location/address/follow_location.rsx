[logic]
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
        Location::from_segments(["address", self.slug()])
    }

    fn from_location(location: &Location) -> Option<Self> {
        match location.segments() {
            [section, slug] if section == "address" => {
                Pane::ALL.into_iter().find(|pane| pane.slug() == slug)
            }
            _ => None,
        }
    }
}

let panes = Navigator::new(Pane::Overview).follow_location();
let address = memo(move || location_format().format(&panes.location()));
let depth = memo(move || panes.depth());

[view]
col gap:10
    row gap:8 wrap
        button label:"Overview" on_press:(|_| { panes.push(Pane::Overview) })
        button label:"Pricing" on_press:(|_| { panes.push(Pane::Pricing) })
        button label:"Team" on_press:(|_| { panes.push(Pane::Team) })
        button label:"Back" variant:ghost on_press:(|_| { navigate_back(); })
    text "{$address} · {$depth} deep" font_size:14 color:$theme.ink
    text "Open it again with --location {$address} on a desktop or in a terminal, or reload the page on the web." font_size:13 color:$theme.muted
