//! [`LoadingMotion`]: how a theme draws what is still loading.

/// How a placeholder standing where content is still coming moves, chosen by the theme's [`loading_motion`](crate::ThemeTokens::loading_motion) for every one of them at once. Each is held still while the person asked for less motion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LoadingMotion {
    /// The placeholder's color swells toward the theme's loading highlight and back, once a period.
    #[default]
    Pulse,
    /// A band of the highlight crosses the placeholder in the direction its text reads, once a period.
    Shimmer,
    /// The placeholder stays in its color.
    Still,
}
