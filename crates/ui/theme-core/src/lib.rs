//! The application's vocabulary of named values, and the root of what flows down its tree.
//!
//! A theme is one of four layers that decide what a property is worth here, and knowing which is which is most of knowing where to put something:
//!
//! | | Owns | Scope |
//! | --- | --- | --- |
//! | **`[style]`** | named classes | one `.rsx` file, resolved at transpile time, no runtime cost |
//! | **The theme** | the application's value vocabulary, and the root [`Inherited`] | the application, swappable at runtime |
//! | **`Inherited`** | which property has which value *here* | a subtree, resolved per node |
//! | **An attribute** | one property on one node | one node |
//!
//! Each overrides the one above it. The middle two are the ones that did not exist: for a long time there was a theme and there was an attribute and nothing in between, which is why everything in between had to be a global — a process-wide font family, a thread-local control size, a catalog reading tokens behind the markup's back and arriving at a different answer from the `text` beside it.
//!
//! What a theme is *not* is a second channel beside the cascade, and the trait is shaped to make that unwritable: a property that *inherits* has no token here, only a place in [`ThemeTokens::root`]. So "the body text is 11px" is a theme change said once at the top, and there is no reader a component could use to reach past the region it is standing in. See `telar-ui-core`'s `inherit` module for how a declaration reaches a node.
//!
//! [`Inherited`]: https://docs.rs/telar-ui-core/latest/telar_ui_core/struct.Inherited.html

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod appearance;
mod context;
mod contrast;
mod high_contrast;
mod loading;
mod mode;

pub use appearance::{ControlSize, Tone, Variant};
pub use context::{
    ScopedTheme, Shown, Theme, ThemeExtensions, ThemeSource, ThemeTokens, follow_theme,
    nearest_theme, set_theme, use_theme, use_theme_extension, use_theme_tokens,
};
pub use contrast::{
    CONTRAST_PAIRS, ColorToken, ContrastLevel, ContrastPair, ContrastShortfall, ContrastUse,
    contrast_shortfalls,
};
pub use loading::LoadingMotion;
pub use mode::{
    ModeContext, ModeId, ResolvedScheme, SchemePreference, UnknownMode, follow_system_scheme,
    peek_mode, peek_scheme_preference, peek_thread_mode, register_mode, register_mode_theme,
    registered_modes, scheme_mode, set_mode, set_mode_scheme, set_scheme_preference,
    set_surface_mode, use_dark, use_mode, use_resolved_scheme, use_scheme_preference,
    use_surface_mode,
};
