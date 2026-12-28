use telar::{Route, RouteParams};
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
