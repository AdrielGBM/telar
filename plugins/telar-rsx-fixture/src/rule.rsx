[logic]
/// A line across what holds it, in the theme's primary color, with nothing to set.
pub struct Props;

fn thickness() -> f32 {
    2.0
}

[view]
box width:100% height:(thickness()) fill:$theme.primary
