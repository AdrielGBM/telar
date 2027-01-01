//! The `[style]` section: what a class is checked for where it is declared, and the layout properties every element, a class's included, resolves its keys through.

use telar_parser::StyleClass;

use crate::registry;
use crate::theme_access::ThemeAccess;

/// A number for a key [`crate::registry::value_kind`] describes, where a value the key cannot mean has already been reported on the attribute itself. What stands in its place only has to be *something*: the build stops before anything reads it.
pub fn number_or(value: &str, fallback: &str, theme: ThemeAccess) -> String {
    match format_number(value, theme) {
        Ok(number) => declared_or(number, fallback),
        Err(_) => fallback.to_string(),
    }
}

/// `expr`, or `fallback` where it is an `Option` holding nothing: the value of a number that stands inside a larger expression, where no declaration can be left out.
pub fn declared_or(expr: String, fallback: &str) -> String {
    match always_declares(&expr) {
        true => expr,
        false => format!("{}.unwrap_or({fallback})", declared(&expr)),
    }
}

/// [`declared_or`] for a number of any type, cast to the `f32` it is drawn with.
pub fn cast_or(expr: String, fallback: &str) -> String {
    match always_declares(&expr) {
        true => format!("({expr}) as f32"),
        false => format!("{}.map_or({fallback}, |__v| __v as f32)", declared(&expr)),
    }
}

/// The `Option` `expr` declares: itself when it is one, and `Some` of any other value.
pub fn declared(expr: &str) -> String {
    let expr = crate::view::redundant_parens(expr).unwrap_or(expr);
    format!("(&::telar::__markup::Handed({expr})).declared()")
}

/// The `Option` `expr` declares, written out where it is plain that it declares one.
pub fn declared_option(expr: String) -> String {
    match always_declares(&expr) {
        true => format!("Some({expr})"),
        false => declared(&expr),
    }
}

/// The `Option` of words `expr` says, written out: itself when it is one, and `Some` of any other value a text can show.
pub fn said(expr: &str) -> String {
    format!("::telar::__markup::Said(&({expr})).words()")
}

/// Whether `expr` is plainly a value and never an `Option`: a literal, a constant, or a read that is never absent.
fn always_declares(expr: &str) -> bool {
    let expr = crate::view::redundant_parens(expr).unwrap_or(expr);
    expr.parse::<f32>().is_ok()
        || matches!(expr, "true" | "false")
        || crate::rust::is_const_expr(expr)
        || never_absent(expr)
}

/// A number in a position with no attribute of its own to carry a diagnostic — a nested `hover_style(…)` property — where the error has to travel inside the expression or not at all.
pub fn number_or_error(value: &str, theme: ThemeAccess) -> String {
    format_number(value, theme).unwrap_or_else(|message| format!("compile_error!({message:?})"))
}

/// A corner radius: `full`, the roundest corner its box allows, or a number as [`format_number`] reads one.
pub fn format_radius(value: &str, theme: ThemeAccess) -> Result<String, String> {
    match value.trim() {
        "full" => Ok("BorderRadius::FULL".to_string()),
        _ => format_number(value, theme),
    }
}

const CONTENT_SIZE: &str = "SizeDimension::Content";

/// Whether `key` is a size that may be the content's own (`content`), rather than a bound or an edge that cannot.
pub(crate) fn takes_content_size(key: &str) -> bool {
    matches!(key, "width" | "height" | "basis")
}

/// A box's size: `content`, the size of what it holds with nothing wrapped, or a number as [`format_number`] reads one.
fn format_size(value: &str, theme: ThemeAccess) -> Result<String, String> {
    match value.trim() {
        "content" => Ok(CONTENT_SIZE.to_string()),
        _ => format_number(value, theme),
    }
}

/// What a `key:value` attribute contributes to a `LayoutStyle`.
pub enum PropCall {
    /// The builder call to chain on.
    Call(String),
    /// Not a layout property — a paint or behavior key its own emitter handles.
    Other,
    /// A value this key cannot mean, and why. Reported on the attribute rather than dropped, which is the whole difference between a misspelled key and a misspelled value having a diagnostic.
    Invalid(String),
}

/// What a class may carry beyond the layout keys: what a box paints with, how it paints in each state, and what flows down to the text below it. Anything else is a typo, and is refused rather than dropped.
fn is_style_key(key: &str) -> bool {
    crate::view::is_paint_key(key)
        || crate::registry::STATE_STYLE_KEYS.contains(&key)
        || crate::registry::is_inheritable_text_attr(key)
        || matches!(key, "max_lines" | "ellipsis")
}

/// The `compile_error!`s a class earns where it is declared: a key no element takes from a class, a value no element could mean, and a `pub @name` reading what only this file's component binds. What one tag makes of it is judged on each element naming it. `scope` is what the component binds that a class may read on its own elements and nowhere else: the `[logic]` statements' bindings, `props`, and the view's `let`s.
pub fn class_errors(class: &StyleClass, scope: &[String], theme: ThemeAccess) -> String {
    // The key is checked as well as the value: an unrecognized one is otherwise dropped, and a renamed key silently stops laying out.
    let mut messages: Vec<String> = class
        .props
        .iter()
        .filter_map(
            |prop| match layout_prop_call(&prop.key, &prop.value, theme) {
                PropCall::Invalid(message) => Some(message),
                PropCall::Other if !is_style_key(&prop.key) => {
                    Some(match crate::registry::former_key(&prop.key) {
                        Some(now) => crate::registry::former_key_error(&prop.key, now),
                        None => format!("`{}` is not a style property", prop.key),
                    })
                }
                PropCall::Other
                    if crate::registry::STATE_STYLE_KEYS.contains(&prop.key.as_str()) =>
                {
                    None
                }
                PropCall::Other => crate::view::value_error("box", &prop.key, &prop.value, theme),
                PropCall::Call(_) => None,
            },
        )
        .map(|message| format!("in `@{}`: {message}", class.name))
        .collect();
    let read = component_reads(class, scope);
    if class.public && !read.is_empty() {
        messages.push(format!(
            "`pub @{0}` reads {1}, which only this file's component binds: a shared class is read where another file names it, so keep `@{0}` to this file, or have it read what any file can reach",
            class.name,
            read.iter()
                .map(|name| format!("`{name}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    messages
        .iter()
        .map(|message| format!("compile_error!({message:?});\n"))
        .collect()
}

/// The names of `scope` a class's values read, in `scope`'s order. A `$theme` read is read as a library reads it, through a path, since the theme is never a binding of the component's own.
pub fn component_reads<'s>(class: &StyleClass, scope: &'s [String]) -> Vec<&'s str> {
    let values: Vec<String> = class
        .props
        .iter()
        .map(|prop| crate::view::substitute_reads(&prop.value, ThemeAccess::Tokens))
        .collect();
    let free: Vec<Option<Vec<String>>> = values
        .iter()
        .map(|value| crate::rust::free_idents(value))
        .collect();
    scope
        .iter()
        .filter(|name| {
            values.iter().zip(&free).any(|(value, free)| match free {
                Some(free) => free.contains(name),
                None => crate::lexer::contains_ident(value, name),
            })
        })
        .map(String::as_str)
        .collect()
}

/// The order one element's layout keys are applied in: a padding naming fewer edges after one naming more, so the narrower key wins however the author ordered them, as an edge does for `radius` and `stroke_width`. Every other key keeps its written place.
pub fn in_application_order<T>(props: &[T], key: impl Fn(&T) -> &str) -> Vec<&T> {
    let rank = |prop: &T| match key(prop) {
        "pad" => Some(0),
        "pad_x" | "pad_y" => Some(1),
        "pad_top" | "pad_bottom" => Some(2),
        _ => None,
    };
    let mut paddings: Vec<&T> = props.iter().filter(|prop| rank(prop).is_some()).collect();
    paddings.sort_by_key(|prop| rank(prop));
    let mut paddings = paddings.into_iter();
    props
        .iter()
        .map(|prop| match rank(prop) {
            Some(_) => paddings.next().unwrap_or(prop),
            None => prop,
        })
        .collect()
}

/// Maps a style property to the `LayoutStyle` builder call it contributes — or reports the value as one this key cannot mean, which is what stops a misspelling from being a property that silently does nothing.
pub fn layout_prop_call(key: &str, value: &str, theme: ThemeAccess) -> PropCall {
    match layout_call(key, value.trim(), theme) {
        Ok(Some(call)) => PropCall::Call(declared_when_handed(call)),
        Ok(None) => PropCall::Other,
        Err(message) => PropCall::Invalid(message),
    }
}

fn layout_call(key: &str, value: &str, theme: ThemeAccess) -> Result<Option<String>, String> {
    let written = value;
    // The markup's delimiting parens, dropped once here rather than at each key that splices the value as Rust: a key that forgot warned `unused_parens` in code the author cannot edit. An empty pair is a value of its own (`()`), not a delimiter around nothing.
    let value = crate::view::redundant_parens(value)
        .filter(|inner| !inner.trim().is_empty())
        .unwrap_or(value);
    let call = match key {
        "width" => format!(".width({})", format_size(value, theme)?),
        "height" => format!(".height({})", format_size(value, theme)?),
        "min_width" => format!(".min_width({})", format_number(value, theme)?),
        "min_height" => format!(".min_height({})", format_number(value, theme)?),
        "max_width" => format!(".max_width({})", format_number(value, theme)?),
        "max_height" => format!(".max_height({})", format_number(value, theme)?),
        "basis" => format!(".basis({})", format_size(value, theme)?),
        "aspect" => format!(".aspect({})", format_number(value, theme)?),
        "wrap" | "contents" => while_read(key, value, theme),
        "align_self" => match keyword_or_expression(key, written, registry::ALIGN_VALUES, theme)? {
            Spelled::Keyword(align) => format!(".align_self({align})"),
            Spelled::Expression(align) => format!(".align_self({align})"),
        },
        "pad" => format!(".pad({})", format_number(value, theme)?),
        "pad_x" => format!(".pad_x({})", format_number(value, theme)?),
        "pad_y" => format!(".pad_y({})", format_number(value, theme)?),
        "pad_top" => format!(".pad_top({})", format_number(value, theme)?),
        "pad_bottom" => format!(".pad_bottom({})", format_number(value, theme)?),
        "margin_top" => format!(".margin_top({})", format_number(value, theme)?),
        "margin_bottom" => format!(".margin_bottom({})", format_number(value, theme)?),
        // Resolved against the writing direction at layout time, so one build serves LTR and RTL.
        "pad_start" => format!(".pad_start({})", format_number(value, theme)?),
        "pad_end" => format!(".pad_end({})", format_number(value, theme)?),
        "margin_start" => format!(".margin_start({})", format_number(value, theme)?),
        "margin_end" => format!(".margin_end({})", format_number(value, theme)?),
        "inset_start" => format!(".inset_start({})", format_number(value, theme)?),
        "inset_end" => format!(".inset_end({})", format_number(value, theme)?),
        "inset_top" => format!(".inset_top({})", format_number(value, theme)?),
        "inset_bottom" => format!(".inset_bottom({})", format_number(value, theme)?),
        // `absolute_fill` is the all-four-at-zero shorthand `overlay` uses; a floating panel wants three edges and its own size on the fourth.
        "absolute" => {
            match keyword_or_expression(key, written, registry::ABSOLUTE_VALUES, theme)? {
                Spelled::Keyword(call) => format!(".{call}()"),
                Spelled::Expression(_) => while_read("absolute", value, theme),
            }
        }
        "sticky" => match value.is_empty() {
            true => ".sticky()".to_string(),
            false => format!(
                ".sticky_when({})",
                crate::view::substitute_reads(value, theme)
            ),
        },
        // `shown:$open` keeps the subtree it hides — its scroll, its measurements — where an `if` rebuilds it.
        "shown" => match value.is_empty() {
            true => ".shown(true)".to_string(),
            false => format!(".shown({})", crate::view::substitute_reads(value, theme)),
        },
        "gap" => format!(".gap({})", format_number(value, theme)?),
        "gap_x" => format!(".gap_x({})", format_number(value, theme)?),
        "gap_y" => format!(".gap_y({})", format_number(value, theme)?),
        "grow" => format!(".grow({})", format_number(value, theme)?),
        "shrink" => format!(".shrink({})", format_number(value, theme)?),
        "main_size" => format!(".main_size({})", format_size(value, theme)?),
        "cross_size" => format!(".cross_size({})", format_size(value, theme)?),
        "min_main_size" => format!(".min_main_size({})", format_number(value, theme)?),
        "min_cross_size" => format!(".min_cross_size({})", format_number(value, theme)?),
        "max_main_size" => format!(".max_main_size({})", format_number(value, theme)?),
        "max_cross_size" => format!(".max_cross_size({})", format_number(value, theme)?),
        "pad_main" => format!(".pad_main({})", format_number(value, theme)?),
        "pad_cross" => format!(".pad_cross({})", format_number(value, theme)?),
        "pad_main_start" => format!(".pad_main_start({})", format_number(value, theme)?),
        "pad_main_end" => format!(".pad_main_end({})", format_number(value, theme)?),
        "inset_main_start" => format!(".inset_main_start({})", format_number(value, theme)?),
        "inset_main_end" => format!(".inset_main_end({})", format_number(value, theme)?),
        "inset_cross_start" => format!(".inset_cross_start({})", format_number(value, theme)?),
        "inset_cross_end" => format!(".inset_cross_end({})", format_number(value, theme)?),
        "col_at" => format!(".col_at({})", track_line(key, written, value, theme)?),
        "row_at" => format!(".row_at({})", track_line(key, written, value, theme)?),
        "col_span" => format!(".col_span({})", track_count(key, value)?),
        "row_span" => format!(".row_span({})", track_count(key, value)?),
        "cols" => {
            let v = value.trim();
            match (v.parse::<u16>(), parse_grid_template(v)) {
                (Ok(0), _) => return Err("`cols:0` is a grid with no columns".to_string()),
                (Ok(count), _) => format!(".display_grid().cols({count})"),
                (_, Some(tracks)) => {
                    format!(".display_grid().col_tracks(vec![{tracks}])")
                }
                _ if let Some(count) = column_count(written, v, theme) => {
                    format!(".display_grid().cols({count})")
                }
                _ => {
                    return Err(format!(
                        "`cols:{value}` is not a track list: write a count (`cols:3`, `cols:$count`, or `cols:(count)` for one worked out in Rust), sizes (`cols(240 25sw 1fr auto content minmax(160 1fr))`), or `cols(fill 260)`"
                    ));
                }
            }
        }
        "axis" => match keyword_or_expression(key, written, registry::AXIS_VALUES, theme)? {
            Spelled::Keyword(call) => format!(".{call}()"),
            Spelled::Expression(axis) => format!(".flex_axis({axis})"),
        },
        "align" => match keyword_or_expression(key, written, registry::ALIGN_VALUES, theme)? {
            Spelled::Keyword(align) => format!(".align({align})"),
            Spelled::Expression(align) => format!(".align({align})"),
        },
        "justify" => match keyword_or_expression(key, written, registry::JUSTIFY_VALUES, theme)? {
            Spelled::Keyword(justify) => format!(".justify({justify})"),
            Spelled::Expression(justify) => format!(".justify({justify})"),
        },
        // Visual-only props are applied at node level, not in LayoutStyle.
        _ => return Ok(None),
    };
    Ok(Some(call))
}

/// `.method()` for a key written bare, or applied only while the `value` it was given reads true.
fn while_read(method: &str, value: &str, theme: ThemeAccess) -> String {
    match value.is_empty() {
        true => format!(".{method}()"),
        false => format!(
            ".declaring_if(bool::then_some({}, ()), |__s, ()| __s.{method}())",
            crate::view::substitute_reads(value, theme)
        ),
    }
}

/// The Rust name `value` generates under `key`, or the message naming what the key does accept.
pub fn keyword(
    key: &str,
    value: &str,
    table: &'static [(&'static str, &'static str)],
) -> Result<&'static str, String> {
    registry::keyword(table, value).ok_or_else(|| {
        let spellings: Vec<String> = table
            .iter()
            .filter(|(name, _)| !name.is_empty())
            .map(|(name, _)| format!("`{name}`"))
            .collect();
        let expected = match spellings.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
            None => String::new(),
        };
        let flag = table.iter().any(|(name, _)| name.is_empty());
        if spellings.is_empty() {
            return format!("`{key}` takes no value: writing it is the assertion itself, and one that holds only sometimes takes the condition in parentheses, `{key}:(…)`");
        }
        let bare = if flag { ", or the bare flag" } else { "" };
        match value.is_empty() {
            true => format!("`{key}` needs a value: expected {expected}"),
            false => {
                format!("`{key}:{value}` is not a value of `{key}`: expected {expected}{bare}")
            }
        }
    })
}

/// The Rust a keywords-or-number `value` generates under `key`: a number as written, a step's spelling as its number, and anything else (a `$` read, a constant, a parenthesized expression) as the expression it reads, the way a `Number` or a `Color` key takes one. A bare lowercase word is always taken for a spelling, so a misspelled step is refused with the list rather than reaching rustc as a name it cannot find.
pub fn keyword_or_number(
    key: &str,
    value: &str,
    table: &'static [(&'static str, &'static str)],
    theme: ThemeAccess,
) -> Result<String, String> {
    let v = value.trim();
    if v.parse::<f32>().is_ok() {
        return Ok(v.to_string());
    }
    keyword_or_expression(key, v, table, theme).map(|spelled| match spelled {
        Spelled::Keyword(rust) => rust.to_string(),
        Spelled::Expression(expr) => expr,
    })
}

/// What a keywords-or-expression value was written as: one of the key's spellings, as the Rust name it generates, or the author's own expression with its `$` reads substituted.
pub enum Spelled {
    Keyword(&'static str),
    Expression(String),
}

/// A keywords-or-expression `value` under `key`: a bare lowercase word is a spelling, refused with the list when it is none, and anything else is an expression for rustc to judge.
pub fn keyword_or_expression(
    key: &str,
    value: &str,
    table: &'static [(&'static str, &'static str)],
    theme: ThemeAccess,
) -> Result<Spelled, String> {
    let v = value.trim();
    if is_bare_word(v) {
        return keyword(key, v, table).map(Spelled::Keyword);
    }
    let v = crate::view::redundant_parens(v).unwrap_or(v);
    Ok(Spelled::Expression(crate::view::substitute_reads(v, theme)))
}

fn is_bare_word(value: &str) -> bool {
    value
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// Whether `value` is a number written with a fraction or a unit, `1.5` or `50%`, which counts nothing.
fn is_measure(value: &str) -> bool {
    value.parse::<f32>().is_ok()
        || value.starts_with(|c: char| c.is_ascii_digit()) && !crate::rust::is_const_expr(value)
}

/// The line of a grid `value` names: a whole number other than 0, or an expression.
fn track_line(key: &str, written: &str, value: &str, theme: ThemeAccess) -> Result<String, String> {
    match value.trim().parse::<i16>() {
        Ok(0) => Err(format!(
            "`{key}:0` names no line: a grid's lines are counted from 1, or from -1 at its end"
        )),
        Ok(line) => Ok(line.to_string()),
        Err(_) if is_bare_word(written.trim()) || is_measure(value.trim()) => Err(format!(
            "`{key}:{value}` is not a line of the grid: write its number, or an expression in parens"
        )),
        Err(_) => Ok(crate::view::substitute_reads(value, theme)),
    }
}

fn track_count(key: &str, value: &str) -> Result<u16, String> {
    value
        .parse::<u16>()
        .map_err(|_| format!("`{key}:{value}` is not a whole number of grid tracks"))
}

/// The count of columns a `cols` value that is no track list works out in Rust, its `$` reads substituted; `None` for a bare lowercase word, which is a mistyped track or a name to write in parens, and for what is no expression, as a list with a mistyped track is not.
fn column_count(written: &str, value: &str, theme: ThemeAccess) -> Option<String> {
    if is_bare_word(written.trim()) || value.trim().starts_with("minmax(") {
        return None;
    }
    let count = crate::view::substitute_reads(value, theme);
    crate::rust::is_computed_expr(&count).then_some(count)
}

/// Whether a `cols` value lists its tracks, each a size as written, rather than working out a count.
pub(crate) fn is_track_list(value: &str) -> bool {
    parse_grid_template(crate::view::redundant_parens(value).unwrap_or(value)).is_some()
}

/// Parses a `cols` value into a comma-separated `TemplateTrack` expression list. `"3"` → `repeat(3, 1fr)`; `"1fr 2fr"` → individual tracks; `"fill 260"` / `"fit 260"` → `repeat(auto-fill|auto-fit, minmax(260px, 1fr))` — a responsive grid that reflows like flex-wrap but, unlike it, reports a correct height when nested in another container.
fn parse_grid_template(value: &str) -> Option<String> {
    let s = value.trim();
    let tokens: Vec<&str> = s.split_whitespace().collect();
    if let [kind @ ("fill" | "fit"), min] = tokens.as_slice() {
        let min = fixed_track(min)?;
        let repeat = if *kind == "fill" { "fill" } else { "fit" };
        return Some(format!(
            "TemplateTrack::{repeat}(TemplateTrack::minmax({min}, TemplateTrack::fr(1.0)))"
        ));
    }
    if let Ok(n) = s.parse::<u32>() {
        return Some(format!(
            "TemplateTrack::repeat({n}, TemplateTrack::fr(1.0))"
        ));
    }
    let tracks: Option<Vec<String>> = track_tokens(s).into_iter().map(parse_track_token).collect();
    tracks.map(|v| v.join(", "))
}

/// The tracks of a list as written, one that takes arguments whole.
fn track_tokens(list: &str) -> Vec<&str> {
    let mut depth = 0usize;
    list.split(|c: char| {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && c.is_whitespace()
    })
    .filter(|token| !token.is_empty())
    .collect()
}

/// One track of a `cols(…)` list. `fr` earns its suffix — it is a real unit with no other spelling — where `px` was the implicit unit everywhere else in the language and a second spelling of a bare number here.
fn parse_track_token(s: &str) -> Option<String> {
    if let Some(rest) = s.strip_suffix("fr") {
        let n: f32 = rest.parse().ok()?;
        return Some(format!("TemplateTrack::fr({})", format_f32(n)));
    }
    if s == "auto" {
        return Some("TemplateTrack::auto()".to_string());
    }
    if s == "content" {
        return Some("TemplateTrack::max_content()".to_string());
    }
    if let Some(range) = s.strip_prefix("minmax(").and_then(|s| s.strip_suffix(')')) {
        let [min, max] = track_tokens(range)[..] else {
            return None;
        };
        if max.starts_with("minmax(") {
            return None;
        }
        let (min, max) = (fixed_track(min)?, parse_track_token(max)?);
        return Some(format!("TemplateTrack::minmax({min}, {max})"));
    }
    fixed_track(s)
}

/// A track of one fixed length: pixels, or a fraction of the surface written as `25sw` the way any other length is.
fn fixed_track(s: &str) -> Option<String> {
    if let Some((variant, n)) = surface_fraction(s) {
        return Some(format!(
            "TemplateTrack::length(SizeDimension::{variant}({}))",
            format_f32(n / 100.0)
        ));
    }
    let n: f32 = s.parse().ok()?;
    Some(format!("TemplateTrack::px({})", format_f32(n)))
}

/// Whether `value` names a color this file can resolve, or the message naming what a color may be.
///
/// A bare name is a `[style]` constant and nothing else, so a typo is refused here rather than compiled to a theme field access that fails in rustc against code the author never wrote. `theme.x` is the theme's only spelling.
pub fn color(value: &str) -> Result<(), String> {
    let v = value.trim();
    let v = crate::view::redundant_parens(v).unwrap_or(v);
    if v.is_empty() {
        return Err("`color` needs a value: a hex literal, `transparent`, a `$` read, or any Rust expression that yields a `Color`".to_string());
    }
    // The only place a gradient's stops can be checked: inside `linear(…)` there is no attribute to report against.
    if let Some((kind, args)) = crate::gradient::split_call(v) {
        return match crate::gradient::parse(kind, args) {
            Some(gradient) => gradient.stops.iter().try_for_each(|(_, stop)| color(stop)),
            None => Err(format!(
                "`{v}` is not a gradient: write `{kind}(…)` with two or more stops separated by commas, each a color, optionally followed by where it sits"
            )),
        };
    }
    Ok(())
}

/// Resolves a numeric value to the Rust expression it stands for.
///
/// Four token shapes resolve here — `50%`, a fraction of the surface like `50sw` (see [`surface_fraction`]), a length in the box's text like `1lh` (see [`text_lengths`]) and a `$` read — and a plain literal is normalized so `12` reaches an `f32` parameter. Everything else is the author's own Rust, spliced as written for rustc to judge against this attribute's own line.
pub fn format_number(value: &str, theme: ThemeAccess) -> Result<String, String> {
    // Emitted, the markup's delimiting parens warn `unused_parens` in code the author cannot edit.
    let v = value.trim();
    let v = crate::view::redundant_parens(v).unwrap_or(v);
    if let Some(v) = text_lengths(v) {
        return Ok(crate::view::substitute_reads(&v, theme));
    }
    // A token shape rather than a key's private grammar, so it expands wherever written and rustc rejects it under a key that is not a length.
    if let Some(pct) = v.strip_suffix('%') {
        return match pct.trim().parse::<f32>() {
            Ok(n) => Ok(format!("SizeDimension::Percent({})", format_f32(n / 100.0))),
            Err(_) => Err(format!("`{v}` is not a percentage")),
        };
    }
    if let Some((variant, n)) = surface_fraction(v) {
        return Ok(format!(
            "SizeDimension::{variant}({})",
            format_f32(n / 100.0)
        ));
    }
    // Emitted inline, which is correct in both places the style expression lands: at construction, and again inside the `styled_by` effect a reactive layout prop grows.
    if v.contains('$') {
        return Ok(crate::view::substitute_reads(v, theme));
    }
    if let Ok(n) = v.parse::<f32>() {
        return Ok(format_f32(n));
    }
    Ok(v.to_string())
}

/// The fraction of the surface a token like `50sw` names, as the `SizeDimension` variant and the number before the unit: `sw` and `sh` are the surface's width and height, `smin` and `smax` its shorter and longer side. Named for the surface rather than the viewport because a window and a terminal have one too.
pub fn surface_fraction(value: &str) -> Option<(&'static str, f32)> {
    const UNITS: [(&str, &str); 4] = [
        ("smin", "SurfaceMin"),
        ("smax", "SurfaceMax"),
        ("sw", "SurfaceWidth"),
        ("sh", "SurfaceHeight"),
    ];
    UNITS.iter().find_map(|(unit, variant)| {
        let n = value.strip_suffix(unit)?.trim().parse::<f32>().ok()?;
        Some((*variant, n))
    })
}

/// The `BoxText` reading a `row`, `col`, `grid` or `box` keeps when anything it says reads its own text (a length in `em` or `lh`, or a `$text` read), and a `path` whose paint reads the text it is drawn in binds each paint.
pub const BOX_TEXT_BINDING: &str = "__text";

const TEXT_UNITS: [&str; 2] = ["em", "lh"];

/// `value` with every length in its box's text written out as what it comes to, or `None` when it names none: `0.5em` of the size of the text the box holds, `1lh` of the height one line of it takes, and either after a parenthesized number (`(scale)em`), anywhere in an expression (`(1lh + $pad * 2)`).
///
/// Never a misreading of the author's Rust: a unit after a number or a closing paren is no Rust a box length could hold.
pub fn text_lengths(value: &str) -> Option<String> {
    let mut out = value.to_string();
    let mut found = false;
    while let Some((start, end, unit)) = first_text_length(&out) {
        let quantity = &out[start..end - unit.len()];
        let quantity = match quantity.parse::<f32>() {
            Ok(n) => format_f32(n),
            Err(_) => quantity.to_string(),
        };
        let length = format!("{quantity} * {BOX_TEXT_BINDING}.get().{unit}");
        let whole = start == 0 && end == out.len();
        out.replace_range(
            start..end,
            &if whole { length } else { format!("({length})") },
        );
        found = true;
    }
    found.then_some(out)
}

/// Whether a style expression reads [`BOX_TEXT_BINDING`], so whatever builds it has to bind them.
pub fn reads_box_text(style: &str) -> bool {
    style.contains(&format!("{BOX_TEXT_BINDING}."))
}

/// The first length in a text unit in `s`, as the span of its number and unit, and the unit.
fn first_text_length(s: &str) -> Option<(usize, usize, &'static str)> {
    let bytes = s.as_bytes();
    let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut quoted = false;
    for i in 1..bytes.len() {
        if bytes[i] == b'"' && bytes[i - 1] != b'\\' {
            quoted = !quoted;
        }
        if quoted {
            continue;
        }
        let Some(unit) = TEXT_UNITS
            .into_iter()
            .find(|unit| bytes[i..].starts_with(unit.as_bytes()))
        else {
            continue;
        };
        let end = i + unit.len();
        if bytes.get(end).copied().is_some_and(ident) {
            continue;
        }
        let start = match bytes[i - 1] {
            b')' => opening_paren(bytes, i - 1),
            b'0'..=b'9' | b'.' => Some(
                bytes[..i]
                    .iter()
                    .rposition(|b| !(b.is_ascii_digit() || *b == b'.'))
                    .map_or(0, |at| at + 1),
            ),
            _ => None,
        };
        match start {
            Some(start)
                if (bytes[start] == b'(' || bytes[start].is_ascii_digit())
                    && (start == 0 || !ident(bytes[start - 1])) =>
            {
                return Some((start, end, unit));
            }
            _ => {}
        }
    }
    None
}

/// Where the paren closed at `close` opens.
fn opening_paren(bytes: &[u8], close: usize) -> Option<usize> {
    let mut depth = 0usize;
    for at in (0..=close).rev() {
        match bytes[at] {
            b')' => depth += 1,
            b'(' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

/// The integer twin of [`format_number`], for the one property that counts rather than measures: `max_lines:2` feeds a `u16`, so it stays `2` where a length would become `2.0`.
pub fn format_integer(value: &str, theme: ThemeAccess) -> String {
    let v = value.trim();
    let v = crate::view::redundant_parens(v).unwrap_or(v);
    match v.contains('$') {
        true => crate::view::substitute_reads(v, theme),
        false => v.to_string(),
    }
}

/// Formats an f32 so it always carries a decimal point (`240` -> `240.0`).
pub fn format_f32(n: f32) -> String {
    if n.fract() == 0.0 {
        format!("{n:.1}")
    } else {
        let s = format!("{n}");
        if s.contains('.') { s } else { format!("{s}.0") }
    }
}

/// Builds a `Color::rgba(...)` const expression from a hex string, at any length [`geometry_core::parse_hex`] accepts. Anything else falls back to opaque black, which the parser has already rejected before a value reaches here.
pub fn hex_to_color_expr(hex: &str) -> String {
    let [r, g, b, a] = geometry_core::parse_hex(hex).unwrap_or([0, 0, 0, 255]);
    format!("Color::rgba({r}.0 / 255.0, {g}.0 / 255.0, {b}.0 / 255.0, {a}.0 / 255.0)")
}

#[cfg(test)]
#[path = "style.test.rs"]
mod tests;

#[cfg(test)]
#[path = "style.class.test.rs"]
mod class_tests;

/// `call`, the `.method(arg)` an attribute becomes, applied only when `arg` declares something: a value declares itself, and an `Option` its value or nothing, which leaves what the tree around declared or the default (`telar::__markup::Handed`). A literal or a constant is left as it is, since neither is an `Option`, and so is a call that is not one method of one argument.
pub fn declared_when_handed(call: String) -> String {
    let Some((method, arg)) = single_argument_call(&call) else {
        return call;
    };
    if always_declares(arg) {
        return call;
    }
    format!(
        ".declaring_if({}, |__s, __v| __s.{method}(__v))",
        declared(arg)
    )
}

/// The method and the one argument of `.method(arg)`, or `None` for anything else: no argument, several, or several calls chained.
fn single_argument_call(call: &str) -> Option<(&str, &str)> {
    let (method, rest) = call.strip_prefix('.')?.split_once('(')?;
    let arg = rest.strip_suffix(')')?;
    if arg.trim().is_empty()
        || !method
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return None;
    }
    let mut depth = 0i32;
    let bytes = arg.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if let Some(end) = crate::lexer::literal_or_comment_end(arg, at) {
            at = end;
            continue;
        }
        match bytes[at] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            b',' if depth == 0 => return None,
            _ => {}
        }
        at += 1;
    }
    (depth == 0).then_some((method, arg))
}

/// Whether a color written `raw` may be an `Option`: not a `#hex`, a keyword or a `$theme`/`$text` read, each of which is a color.
pub fn color_may_be_absent(raw: &str) -> bool {
    let raw = raw.trim();
    !(raw.starts_with('#')
        || raw.starts_with("$theme.")
        || raw.starts_with("$text.")
        || crate::registry::color_keywords().contains(&raw))
}

/// Whether `arg` is a fixed length, or read from the theme or the text around the box, none of which is ever absent.
fn never_absent(arg: &str) -> bool {
    let read = arg.trim_start_matches('(');
    let fixed = arg == CONTENT_SIZE
        || ["SizeDimension::", "TextLength::"].iter().any(|kind| {
            arg.strip_prefix(kind)
                .and_then(|rest| rest.split_once('('))
                .and_then(|(_, number)| number.strip_suffix(')'))
                .is_some_and(|number| number.trim().parse::<f32>().is_ok())
        });
    let text = format!("{BOX_TEXT_BINDING}.get()");
    fixed
        || read.starts_with("theme.get().")
        || read.starts_with("::telar::use_theme_tokens().")
        || arg.contains(&text) && arg.matches(".get()").count() == arg.matches(&text).count()
}

/// What a component binds that its classes may read on its own elements and nowhere else: its `[logic]` statements' bindings, `props`, and its view's `let`s.
pub fn component_scope(doc: &telar_parser::RsxDocument) -> Vec<String> {
    let mut scope = crate::logic::logic_bindings(&doc.logic.source);
    for name in crate::view::view_let_names(&doc.view.nodes) {
        if !scope.contains(&name) {
            scope.push(name);
        }
    }
    scope
}
