//! [`ExpressionValue`]: what an expression evaluates to, and [`written_number`], how a number reads as text.

use std::fmt;
use std::sync::Arc;

use telar::Color;

use crate::Type;

/// An evaluated value. Cheap to clone: text and lists are shared, since a bound value is read again on every frame that draws it.
///
/// A number is always finite: the evaluator turns an infinity or a NaN into an error at the operation that produced it.
#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionValue {
    /// A finite number.
    Number(f64),
    /// A text.
    Text(Arc<str>),
    /// A boolean.
    Bool(bool),
    /// A color.
    Color(Color),
    /// A list of values.
    List(Arc<[ExpressionValue]>),
}

impl ExpressionValue {
    /// A text value.
    pub fn text(text: impl Into<Arc<str>>) -> Self {
        Self::Text(text.into())
    }

    /// A list value of `items`.
    pub fn list(items: impl IntoIterator<Item = ExpressionValue>) -> Self {
        Self::List(items.into_iter().collect())
    }

    /// The empty value of `ty`: zero, empty text, false, a transparent color, an empty list. What a host shows in place of a reading it must not reveal. [`Type::Never`] has none.
    pub fn empty(ty: &Type) -> Option<Self> {
        Some(match ty {
            Type::Number => Self::Number(0.0),
            Type::Text => Self::text(""),
            Type::Bool => Self::Bool(false),
            Type::Color => Self::Color(Color::TRANSPARENT),
            Type::List(_) => Self::list([]),
            Type::Never => return None,
        })
    }

    /// The type this value has. A list takes its first element's, and an empty one is a list of [`Type::Never`].
    pub fn type_of(&self) -> Type {
        match self {
            ExpressionValue::Number(_) => Type::Number,
            ExpressionValue::Text(_) => Type::Text,
            ExpressionValue::Bool(_) => Type::Bool,
            ExpressionValue::Color(_) => Type::Color,
            ExpressionValue::List(items) => {
                Type::list(items.first().map_or(Type::Never, ExpressionValue::type_of))
            }
        }
    }

    /// Whether this value is a valid `ty`: the right shape all the way down, and every number finite.
    pub fn conforms_to(&self, ty: &Type) -> bool {
        match (self, ty) {
            (ExpressionValue::Number(n), Type::Number) => n.is_finite(),
            (ExpressionValue::Text(_), Type::Text)
            | (ExpressionValue::Bool(_), Type::Bool)
            | (ExpressionValue::Color(_), Type::Color) => true,
            (ExpressionValue::List(items), Type::List(element)) => {
                items.iter().all(|item| item.conforms_to(element))
            }
            _ => false,
        }
    }

    /// The number, or `None` when this is not one.
    pub fn as_number(&self) -> Option<f64> {
        match self {
            ExpressionValue::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// The text, or `None` when this is not one.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            ExpressionValue::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The boolean, or `None` when this is not one.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            ExpressionValue::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// The color, or `None` when this is not one.
    pub fn as_color(&self) -> Option<Color> {
        match self {
            ExpressionValue::Color(color) => Some(*color),
            _ => None,
        }
    }

    /// The items, or `None` when this is not a list.
    pub fn as_list(&self) -> Option<&[ExpressionValue]> {
        match self {
            ExpressionValue::List(items) => Some(items),
            _ => None,
        }
    }
}

/// How a value reads when it becomes text, in `fmt`, `join` or a text property: numbers through [`written_number`], colors as `#rrggbb` (`#rrggbbaa` when not opaque), lists as their items separated by `, `.
impl fmt::Display for ExpressionValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExpressionValue::Number(n) => f.write_str(&written_number(*n)),
            ExpressionValue::Text(text) => f.write_str(text),
            ExpressionValue::Bool(b) => write!(f, "{b}"),
            ExpressionValue::Color(color) => {
                let [r, g, b, a] = color.to_rgba8();
                write!(f, "#{r:02x}{g:02x}{b:02x}")?;
                if a != u8::MAX {
                    write!(f, "{a:02x}")?;
                }
                Ok(())
            }
            ExpressionValue::List(items) => {
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    item.fmt(f)?;
                }
                Ok(())
            }
        }
    }
}

impl From<f64> for ExpressionValue {
    fn from(n: f64) -> Self {
        Self::Number(n)
    }
}

impl From<bool> for ExpressionValue {
    fn from(b: bool) -> Self {
        Self::Bool(b)
    }
}

impl From<&str> for ExpressionValue {
    fn from(text: &str) -> Self {
        Self::text(text)
    }
}

impl From<String> for ExpressionValue {
    fn from(text: String) -> Self {
        Self::text(text)
    }
}

impl From<Color> for ExpressionValue {
    fn from(color: Color) -> Self {
        Self::Color(color)
    }
}

/// A number the way a calculator shows it: no trailing `.0` on a whole number, and rounded to ten decimals so binary noise stays hidden (`0.1 + 0.2` reads `0.3`).
pub fn written_number(value: f64) -> String {
    let scaled = value * 1e10;
    let rounded = if scaled.is_finite() {
        scaled.round() / 1e10
    } else {
        value
    };
    if rounded == rounded.trunc() && rounded.abs() < 1e15 {
        return format!("{}", rounded as i64);
    }
    let text = format!("{rounded}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    }
}
