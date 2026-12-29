use telar::{Location, Route, RouteParams};
use telar_navigate::PageIdentity;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Route)]
pub enum Page {
    #[route("/projects/:slug")]
    Project { slug: String },
}

#[derive(Debug, Clone, PartialEq, Route)]
pub enum Shop {
    #[route("/")]
    Home,
    #[route("/products")]
    Products(#[params] Filters),
}

#[derive(Debug, Clone, PartialEq, RouteParams)]
pub struct Filters {
    #[param("q")]
    pub search: String,
    pub page: usize,
}

impl Default for Filters {
    fn default() -> Self {
        Self {
            search: String::new(),
            page: 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Route)]
pub enum Account {
    #[route("/")]
    Home,
    #[route("/orders")]
    Orders,
    #[route("/sign-in")]
    SignIn(#[params] Next),
}

impl Account {
    pub fn is_private(&self) -> bool {
        matches!(self, Account::Orders)
    }
}

/// Where signing in goes back to.
#[derive(Debug, Clone, PartialEq, RouteParams)]
pub struct Next {
    pub to: Location,
}

impl Default for Next {
    fn default() -> Self {
        Self {
            to: Location::root(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    Restoring,
    Out,
    In,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Screen {
    Inbox,
    Message(u32),
}

impl PageIdentity for Screen {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    Today,
    Reading,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum App {
    Home,
    Profile,
    Security,
}

impl PageIdentity for App {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Settings,
}

impl App {
    pub fn sections(self) -> Vec<Section> {
        match self {
            App::Home => vec![],
            App::Profile | App::Security => vec![Section::Settings],
        }
    }
}
