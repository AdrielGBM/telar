//! What the guide holds: its areas, the sections under each, and the concepts each section shows.

use telar::highlight::RsxSource;
use telar::{LayoutError, LayoutItem, Location, Route, t};
use telar_navigate::Navigator;

/// The sections read, the one shown last, handed to everything the guide shows: its address follows it.
#[derive(Clone, Copy, telar::Context)]
pub struct Guide(pub Navigator<Section>);

/// Where a concept's file stands under `src/features`: its area and its section, which are the section's address too.
fn folders(file: &str) -> impl Iterator<Item = &str> {
    file.split('/').take(2)
}

/// One concept: a live example built from its own `.rsx` file, the source of that file, and what it shows.
pub struct Concept {
    pub title: &'static str,
    pub about: &'static str,
    /// The example's file, relative to `src/features`.
    pub file: &'static str,
    pub source: RsxSource,
    pub build: fn() -> Result<Box<dyn LayoutItem>, LayoutError>,
}

/// A section's page: a sentence that frames it, then its concepts from the most basic to the most advanced.
pub struct Page {
    pub intro: &'static str,
    pub concepts: &'static [Concept],
}

/// Builds a section's concepts from the paths of their files, `src/features/<area>/<section>/<concept>.rsx`, so a concept's example, its file name and the source shown beside it cannot name different files.
macro_rules! concepts {
    ($($area:ident / $section:ident / $name:ident ($props:ident) $title:literal => $about:literal;)*) => {
        &[$($crate::core::contents::Concept {
            title: $title,
            about: $about,
            file: concat!(stringify!($area), "/", stringify!($section), "/", stringify!($name), ".rsx"),
            source: telar::highlight::rsx_source!($crate::features::$area::$section::$name),
            build: || {
                $crate::features::$area::$section::$name::$name(
                    <$crate::features::$area::$section::$name::$props>::props().build(),
                )
            },
        }),*]
    };
}
pub(crate) use concepts;

/// The areas of telar's API the guide is grouped by, in the order the navigation lists them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Area {
    Layout,
    Text,
    Paint,
    Motion,
    Reactivity,
    Input,
    Platform,
    Location,
    Accessibility,
}

impl Area {
    pub const ALL: [Area; 9] = [
        Area::Layout,
        Area::Text,
        Area::Paint,
        Area::Motion,
        Area::Reactivity,
        Area::Input,
        Area::Platform,
        Area::Location,
        Area::Accessibility,
    ];

    pub fn title(self) -> String {
        match self {
            Area::Layout => t!("area.layout"),
            Area::Text => t!("area.text"),
            Area::Paint => t!("area.paint"),
            Area::Motion => t!("area.motion"),
            Area::Reactivity => t!("area.reactivity"),
            Area::Input => t!("area.input"),
            Area::Platform => t!("area.platform"),
            Area::Location => t!("area.location"),
            Area::Accessibility => t!("area.accessibility"),
        }
    }

    /// The area's sections, from the most basic to the most advanced.
    pub fn sections(self) -> &'static [Section] {
        match self {
            Area::Layout => &[
                Section::Flex,
                Section::Sizing,
                Section::Responsive,
                Section::Positioning,
                Section::Scrolling,
                Section::Layers,
            ],
            Area::Text => &[
                Section::Typography,
                Section::Fonts,
                Section::FittedText,
                Section::CaseAndUnderline,
                Section::Ruby,
            ],
            Area::Paint => &[
                Section::Color,
                Section::Boxes,
                Section::Gradients,
                Section::Shadows,
                Section::Opacity,
                Section::Images,
                Section::Svg,
                Section::Paths,
                Section::Transforms,
                Section::Blend,
                Section::Backdrop,
            ],
            Area::Motion => &[
                Section::Transitions,
                Section::Springs,
                Section::FrameClock,
                Section::ScrollTimelines,
                Section::ReducedMotion,
            ],
            Area::Reactivity => &[
                Section::Signals,
                Section::Conditions,
                Section::Lists,
                Section::VirtualLists,
                Section::BuiltAgain,
                Section::Timing,
            ],
            Area::Input => &[
                Section::PressAndHover,
                Section::Drag,
                Section::PointerEvents,
                Section::Keyboard,
                Section::TextEntry,
            ],
            Area::Platform => &[
                Section::SystemPreferences,
                Section::SurfaceTitle,
                Section::BackgroundWork,
                Section::Files,
            ],
            Area::Location => &[
                Section::Links,
                Section::Address,
                Section::CurrentPlace,
                Section::Translations,
                Section::LocaleAddress,
            ],
            Area::Accessibility => &[Section::Names, Section::Roles],
        }
    }
}

/// One section of the guide: a subject of telar's API, shown as a page of concepts.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, serde::Serialize, serde::Deserialize)]
pub enum Section {
    Flex,
    Sizing,
    Responsive,
    Positioning,
    Scrolling,
    Layers,
    Typography,
    Fonts,
    FittedText,
    CaseAndUnderline,
    Ruby,
    Color,
    Boxes,
    Gradients,
    Shadows,
    Opacity,
    Images,
    Svg,
    Paths,
    Transforms,
    Blend,
    Backdrop,
    Transitions,
    Springs,
    FrameClock,
    ScrollTimelines,
    ReducedMotion,
    Signals,
    Conditions,
    Lists,
    VirtualLists,
    BuiltAgain,
    Timing,
    PressAndHover,
    Drag,
    PointerEvents,
    Keyboard,
    TextEntry,
    SystemPreferences,
    SurfaceTitle,
    BackgroundWork,
    Files,
    Links,
    Address,
    CurrentPlace,
    Translations,
    LocaleAddress,
    Names,
    Roles,
}

impl Section {
    /// Every section, in the order the navigation lists them.
    pub fn all() -> impl Iterator<Item = Section> {
        Area::ALL
            .into_iter()
            .flat_map(|area| area.sections().iter().copied())
    }

    pub fn area(self) -> Area {
        Area::ALL
            .into_iter()
            .find(|area| area.sections().contains(&self))
            .expect("every section is listed under an area")
    }

    pub fn title(self) -> String {
        match self {
            Section::Flex => t!("section.flex"),
            Section::Sizing => t!("section.sizing"),
            Section::Responsive => t!("section.responsive"),
            Section::Positioning => t!("section.positioning"),
            Section::Scrolling => t!("section.scrolling"),
            Section::Layers => t!("section.layers"),
            Section::Typography => t!("section.typography"),
            Section::Fonts => t!("section.fonts"),
            Section::FittedText => t!("section.fitted_text"),
            Section::CaseAndUnderline => t!("section.case_and_underline"),
            Section::Ruby => t!("section.ruby"),
            Section::Color => t!("section.color"),
            Section::Boxes => t!("section.boxes"),
            Section::Gradients => t!("section.gradients"),
            Section::Shadows => t!("section.shadows"),
            Section::Opacity => t!("section.opacity"),
            Section::Images => t!("section.images"),
            Section::Svg => t!("section.svg"),
            Section::Paths => t!("section.paths"),
            Section::Transforms => t!("section.transforms"),
            Section::Blend => t!("section.blend"),
            Section::Backdrop => t!("section.backdrop"),
            Section::Transitions => t!("section.transitions"),
            Section::Springs => t!("section.springs"),
            Section::FrameClock => t!("section.frame_clock"),
            Section::ScrollTimelines => t!("section.scroll_timelines"),
            Section::ReducedMotion => t!("section.reduced_motion"),
            Section::Signals => t!("section.signals"),
            Section::Conditions => t!("section.conditions"),
            Section::Lists => t!("section.lists"),
            Section::VirtualLists => t!("section.virtual_lists"),
            Section::BuiltAgain => t!("section.built_again"),
            Section::Timing => t!("section.timing"),
            Section::PressAndHover => t!("section.press_and_hover"),
            Section::Drag => t!("section.drag"),
            Section::PointerEvents => t!("section.pointer_events"),
            Section::Keyboard => t!("section.keyboard"),
            Section::TextEntry => t!("section.text_entry"),
            Section::SystemPreferences => t!("section.system_preferences"),
            Section::SurfaceTitle => t!("section.surface_title"),
            Section::BackgroundWork => t!("section.background_work"),
            Section::Files => t!("section.files"),
            Section::Links => t!("section.links"),
            Section::Address => t!("section.address"),
            Section::CurrentPlace => t!("section.current_place"),
            Section::Translations => t!("section.translations"),
            Section::LocaleAddress => t!("section.locale_address"),
            Section::Names => t!("section.names"),
            Section::Roles => t!("section.roles"),
        }
    }

    pub fn page(self) -> &'static Page {
        use crate::features::{
            accessibility, input, layout, location, motion, paint, platform, reactivity, text,
        };
        match self {
            Section::Flex => &layout::pages::FLEX,
            Section::Sizing => &layout::pages::SIZING,
            Section::Responsive => &layout::pages::RESPONSIVE,
            Section::Positioning => &layout::pages::POSITIONING,
            Section::Scrolling => &layout::pages::SCROLLING,
            Section::Layers => &layout::pages::LAYERS,
            Section::Typography => &text::pages::TYPOGRAPHY,
            Section::Fonts => &text::pages::FONTS,
            Section::FittedText => &text::pages::FITTED_TEXT,
            Section::CaseAndUnderline => &text::pages::CASE_AND_UNDERLINE,
            Section::Ruby => &text::pages::RUBY,
            Section::Color => &paint::pages::COLOR,
            Section::Boxes => &paint::pages::BOXES,
            Section::Gradients => &paint::pages::GRADIENTS,
            Section::Shadows => &paint::pages::SHADOWS,
            Section::Opacity => &paint::pages::OPACITY,
            Section::Images => &paint::pages::IMAGES,
            Section::Svg => &paint::pages::SVG,
            Section::Paths => &paint::pages::PATHS,
            Section::Transforms => &paint::pages::TRANSFORMS,
            Section::Blend => &paint::pages::BLEND,
            Section::Backdrop => &paint::pages::BACKDROP,
            Section::Transitions => &motion::pages::TRANSITIONS,
            Section::Springs => &motion::pages::SPRINGS,
            Section::FrameClock => &motion::pages::FRAME_CLOCK,
            Section::ScrollTimelines => &motion::pages::SCROLL_TIMELINES,
            Section::ReducedMotion => &motion::pages::REDUCED_MOTION,
            Section::Signals => &reactivity::pages::SIGNALS,
            Section::Conditions => &reactivity::pages::CONDITIONS,
            Section::Lists => &reactivity::pages::LISTS,
            Section::VirtualLists => &reactivity::pages::VIRTUAL_LISTS,
            Section::BuiltAgain => &reactivity::pages::BUILT_AGAIN,
            Section::Timing => &reactivity::pages::TIMING,
            Section::PressAndHover => &input::pages::PRESS_AND_HOVER,
            Section::Drag => &input::pages::DRAG,
            Section::PointerEvents => &input::pages::POINTER_EVENTS,
            Section::Keyboard => &input::pages::KEYBOARD,
            Section::TextEntry => &input::pages::TEXT_ENTRY,
            Section::SystemPreferences => &platform::pages::SYSTEM_PREFERENCES,
            Section::SurfaceTitle => &platform::pages::SURFACE_TITLE,
            Section::BackgroundWork => &platform::pages::BACKGROUND_WORK,
            Section::Files => &platform::pages::FILES,
            Section::Links => &location::pages::LINKS,
            Section::Address => &location::pages::ADDRESS,
            Section::CurrentPlace => &location::pages::CURRENT_PLACE,
            Section::Translations => &location::pages::TRANSLATIONS,
            Section::LocaleAddress => &location::pages::LOCALE_ADDRESS,
            Section::Names => &accessibility::pages::NAMES,
            Section::Roles => &accessibility::pages::ROLES,
        }
    }

    /// Whether `query` finds this section: in its title, or in the title or explanation of one of its concepts, ignoring case. An empty query finds every section.
    pub fn matches(self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let found = |text: &str| text.to_lowercase().contains(&query);
        found(&self.title())
            || self
                .page()
                .concepts
                .iter()
                .any(|concept| found(concept.title) || found(concept.about))
    }
}

impl Route for Section {
    fn to_location(&self) -> Location {
        Location::from_segments(folders(self.page().concepts[0].file))
    }

    fn from_location(location: &Location) -> Option<Self> {
        if location.segments().is_empty() {
            return Section::all().next();
        }
        Section::all().find(|section| section.to_location().segments() == location.segments())
    }

    fn title(&self) -> Option<String> {
        Some(Section::title(*self))
    }

    fn pages() -> Vec<Self> {
        Section::all().collect()
    }
}

#[cfg(test)]
#[path = "contents.test.rs"]
mod tests;
