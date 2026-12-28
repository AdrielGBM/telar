use telar::{Location, Route};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Page {
    Project(String),
}

impl Route for Page {
    fn to_location(&self) -> Location {
        let Self::Project(slug) = self;
        Location::root().segment("projects").segment(slug.clone())
    }

    fn from_location(_location: &Location) -> Option<Self> {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Screen {
    Inbox,
    Message(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    Today,
    Reading,
}
