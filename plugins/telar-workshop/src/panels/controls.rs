//! What the controls panel says of an arg besides its value: its type and its default.

use telar::preview::host::ArgState;
use telar::preview::{ControlKind, PropDefault};

/// The prop's type as the struct declares it, or else what the control says of the value.
pub(super) fn type_text(arg: &ArgState) -> String {
    match arg.prop {
        Some(prop) => prop.ty.to_string(),
        None => kind_text(&arg.control),
    }
}

fn kind_text(control: &ControlKind) -> String {
    match control {
        ControlKind::Toggle => "bool".to_string(),
        ControlKind::Number(number) if number.integer => "integer".to_string(),
        ControlKind::Number(_) => "float".to_string(),
        ControlKind::Text { .. } => "String".to_string(),
        ControlKind::Color => "Color".to_string(),
        ControlKind::Choice { variants } => variants.join(" | "),
        ControlKind::Optional(inner) => format!("Option<{}>", kind_text(inner)),
        _ => String::new(),
    }
}

/// The default the arg resets to, or else what the prop falls back to when the builder is not given it.
pub(super) fn default_text(arg: &ArgState) -> String {
    match (&arg.default, arg.prop.map(|prop| prop.default)) {
        (Some(value), _) => value.to_string(),
        (None, Some(PropDefault::Expr(expr))) => expr.to_string(),
        (None, Some(PropDefault::TypeDefault)) => "Default::default()".to_string(),
        _ => "—".to_string(),
    }
}
