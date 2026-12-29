//! What the guide holds: its areas, the sections under each, and the concepts each section shows.

use telar::highlight::RsxSource;
use telar::{LayoutError, LayoutItem, Route, t};
use telar_navigate::Navigator;

/// The sections read, the one shown last, handed to everything the guide shows: its address follows it.
#[derive(Clone, Copy, telar::Context)]
pub struct Guide(pub Navigator<Section>);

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
    RemoteData,
    Platform,
    Location,
    Accessibility,
}

impl Area {
    pub const ALL: [Area; 10] = [
        Area::Layout,
        Area::Text,
        Area::Paint,
        Area::Motion,
        Area::Reactivity,
        Area::Input,
        Area::RemoteData,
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
            Area::RemoteData => t!("area.remote_data"),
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
            Area::RemoteData => &[Section::Reading, Section::Writing],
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

/// One section of the guide: a subject of telar's API, shown as a page of concepts, at the address of the folder that holds them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Route)]
pub enum Section {
    #[route("/layout/flex", was = "/", title = t!("section.flex"))]
    Flex,
    #[route("/layout/sizing", title = t!("section.sizing"))]
    Sizing,
    #[route("/layout/responsive", title = t!("section.responsive"))]
    Responsive,
    #[route("/layout/positioning", title = t!("section.positioning"))]
    Positioning,
    #[route("/layout/scrolling", title = t!("section.scrolling"))]
    Scrolling,
    #[route("/layout/layers", title = t!("section.layers"))]
    Layers,
    #[route("/text/typography", title = t!("section.typography"))]
    Typography,
    #[route("/text/fonts", title = t!("section.fonts"))]
    Fonts,
    #[route("/text/fitted_text", title = t!("section.fitted_text"))]
    FittedText,
    #[route("/text/case_and_underline", title = t!("section.case_and_underline"))]
    CaseAndUnderline,
    #[route("/text/ruby", title = t!("section.ruby"))]
    Ruby,
    #[route("/paint/color", title = t!("section.color"))]
    Color,
    #[route("/paint/boxes", title = t!("section.boxes"))]
    Boxes,
    #[route("/paint/gradients", title = t!("section.gradients"))]
    Gradients,
    #[route("/paint/shadows", title = t!("section.shadows"))]
    Shadows,
    #[route("/paint/opacity", title = t!("section.opacity"))]
    Opacity,
    #[route("/paint/images", title = t!("section.images"))]
    Images,
    #[route("/paint/svg", title = t!("section.svg"))]
    Svg,
    #[route("/paint/paths", title = t!("section.paths"))]
    Paths,
    #[route("/paint/transforms", title = t!("section.transforms"))]
    Transforms,
    #[route("/paint/blend", title = t!("section.blend"))]
    Blend,
    #[route("/paint/backdrop", title = t!("section.backdrop"))]
    Backdrop,
    #[route("/motion/transitions", title = t!("section.transitions"))]
    Transitions,
    #[route("/motion/springs", title = t!("section.springs"))]
    Springs,
    #[route("/motion/frame_clock", title = t!("section.frame_clock"))]
    FrameClock,
    #[route("/motion/scroll_timelines", title = t!("section.scroll_timelines"))]
    ScrollTimelines,
    #[route("/motion/reduced_motion", title = t!("section.reduced_motion"))]
    ReducedMotion,
    #[route("/reactivity/signals", title = t!("section.signals"))]
    Signals,
    #[route("/reactivity/conditions", title = t!("section.conditions"))]
    Conditions,
    #[route("/reactivity/lists", title = t!("section.lists"))]
    Lists,
    #[route("/reactivity/virtual_lists", title = t!("section.virtual_lists"))]
    VirtualLists,
    #[route("/reactivity/built_again", title = t!("section.built_again"))]
    BuiltAgain,
    #[route("/reactivity/timing", title = t!("section.timing"))]
    Timing,
    #[route("/input/press_and_hover", title = t!("section.press_and_hover"))]
    PressAndHover,
    #[route("/input/drag", title = t!("section.drag"))]
    Drag,
    #[route("/input/pointer_events", title = t!("section.pointer_events"))]
    PointerEvents,
    #[route("/input/keyboard", title = t!("section.keyboard"))]
    Keyboard,
    #[route("/input/text_entry", title = t!("section.text_entry"))]
    TextEntry,
    #[route("/remote_data/reading", title = t!("section.reading"))]
    Reading,
    #[route("/remote_data/writing", title = t!("section.writing"))]
    Writing,
    #[route("/platform/system_preferences", title = t!("section.system_preferences"))]
    SystemPreferences,
    #[route("/platform/surface_title", title = t!("section.surface_title"))]
    SurfaceTitle,
    #[route("/platform/background_work", title = t!("section.background_work"))]
    BackgroundWork,
    #[route("/platform/files", title = t!("section.files"))]
    Files,
    #[route("/location/links", title = t!("section.links"))]
    Links,
    #[route("/location/address", title = t!("section.address"))]
    Address,
    #[route("/location/current_place", title = t!("section.current_place"))]
    CurrentPlace,
    #[route("/location/translations", title = t!("section.translations"))]
    Translations,
    #[route("/location/locale_address", title = t!("section.locale_address"))]
    LocaleAddress,
    #[route("/accessibility/names", title = t!("section.names"))]
    Names,
    #[route("/accessibility/roles", title = t!("section.roles"))]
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
        Route::title(&self).expect("every section's route says its title")
    }

    pub fn page(self) -> &'static Page {
        use crate::features::{
            accessibility, input, layout, location, motion, paint, platform, reactivity,
            remote_data, text,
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
            Section::Reading => &remote_data::pages::READING,
            Section::Writing => &remote_data::pages::WRITING,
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

#[cfg(test)]
#[path = "contents.test.rs"]
mod tests;
