//! Holds the catalog to its rule: every length, corner, border, color and weight a component draws comes from a theme role, the control size, or the component's own `XTokens` — through `shared`'s helpers — and never from a number written in the component.
//!
//! The scan reads every non-test source file of the crate (`previews/` is demo content and is left out) and fails on anything that breaks the rule, naming the file and the kind. There is no allowance: a value no role or token can say belongs in a new role or in the component's tokens, not in an exception.
//!
//! The kinds:
//!
//! - `radius-literal`: `BorderRadius::all(4.0)`. Read a role: `radius_control`, `radius_surface`, `radius_dialog`, `radius_item`.
//! - `pill-by-hand`: `BorderRadius::all(size / 2.0)`. Use `pill(rect)` or `pill_radius(side)`.
//! - `radius-factor`: `radius() * 3.0`, `radius_md() * 2.0`. A primitive scaled by a factor of the component's own is a role nobody named; read the role.
//! - `color-literal`: `Color::rgb(…)`, `Color::rgba(…)`, `Color::from_hex(…)` and the other constructors, written with numbers or a string. Read a theme color (`inverse_surface`, `overlay`, `thumb`, …). A constructor fed values the code worked out — a color-model conversion, a hex the user typed — draws no color of its own, and is not one.
//! - `fixed-paint`: `with_fill(Color::WHITE)`, `Border::uniform(Color::BLACK, …)`: a named constant painted as a surface or a frame. `Color::TRANSPARENT` is no paint, and is allowed.
//! - `spacing-literal`: `pad(10.0)`, `gap(8.0)`, `margin_*(4.0)`. Use `gap_*`, `control_pad_x`, `panel_pad`, `spacing`.
//! - `size-literal`: `width(180.0)`, `height(32.0)`, `min_*`/`max_*` the same. Use `control_height`, `row_height`, `icon_size`, or a token.
//! - `border-literal`: `Border::uniform(c, 1.5)`, `Border::per_side(c, 0.0, 0.0, 1.0, 0.0)`. Use `border_width`, `border_width_strong`, `focus_ring`.
//! - `weight-literal`: `with_font_weight(600)`. Use `strong_weight`.
//! - `text-size-literal`: `font_size:0.75em`. Use `CAPTION_RATIO`, `heading_scale`, or a token.
//!
//! A view's attributes are held to the same: `gap:8`, `stroke_width:1`, `font_weight:(if current { 600 } else { 400 })`.
//!
//! Zero is not a literal here: `gap(0.0)` and `BorderRadius::all(0.0)` say "none", which no theme changes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const SPACING: &[&str] = &[
    "pad",
    "pad_x",
    "pad_y",
    "pad_top",
    "pad_bottom",
    "pad_left",
    "pad_right",
    "pad_start",
    "pad_end",
    "margin_top",
    "margin_bottom",
    "margin_left",
    "margin_start",
    "margin_end",
    "gap",
    "gap_x",
    "gap_y",
];

const SIZES: &[&str] = &[
    "width",
    "height",
    "min_width",
    "min_height",
    "max_width",
    "max_height",
];

const COLOR_CONSTRUCTORS: &[&str] = &[
    "Color::rgb(",
    "Color::rgba(",
    "Color::from_rgb_u8(",
    "Color::from_rgba_u8(",
    "Color::from_hex(",
    "Color::from_oklch(",
    "Color::from_oklcha(",
];

const PRIMITIVE_RADII: &[&str] = &["radius()", "radius_sm()", "radius_md()", "radius_lg()"];

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The sources the rule covers, relative to `src/`.
fn sources() -> Vec<String> {
    let src = crate_root().join("src");
    let mut files = Vec::new();
    collect_sources(&src, &src, &mut files);
    files.sort();
    files
}

fn collect_sources(src: &Path, dir: &Path, files: &mut Vec<String>) {
    for path in std::fs::read_dir(dir)
        .expect("src/ is readable")
        .filter_map(|entry| Some(entry.ok()?.path()))
    {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if path.is_dir() {
            if !name.starts_with('.') && name != "previews" {
                collect_sources(src, &path, files);
            }
        } else if (name.ends_with(".rs") || name.ends_with(".rsx"))
            && !name.ends_with(".test.rs")
            && !name.ends_with(".preview.rsx")
            && name != "test_support.rs"
        {
            let relative = path.strip_prefix(src).expect("a source is under src/");
            files.push(relative.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// `source` with comments and the contents of string and character literals blanked out, so a doc comment quoting `gap(8.0)`, or a label that reads like code, is not an offense.
fn without_comments(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '/' if chars.get(i + 1) == Some(&'/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '"' => {
                out.push('"');
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' {
                        i += 1;
                    }
                    i += 1;
                }
                out.push('"');
                i += 1;
            }
            '\'' if chars.get(i + 2) == Some(&'\'') => {
                out.push_str("' '");
                i += 3;
            }
            '\'' if chars.get(i + 1) == Some(&'\\') => {
                out.push_str("' '");
                i += 2;
                while i < chars.len() && chars[i] != '\'' {
                    i += 1;
                }
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// The top-level arguments of the call whose `(` is at `open`.
fn arguments(text: &str, open: usize) -> Vec<String> {
    let mut depth = 0usize;
    let mut args = Vec::new();
    let mut current = String::new();
    for c in text[open..].chars() {
        match c {
            '(' | '[' | '{' => {
                depth += 1;
                if depth > 1 {
                    current.push(c);
                }
            }
            ')' | ']' | '}' => {
                depth -= 1;
                if depth == 0 {
                    args.push(current.trim().to_string());
                    return args;
                }
                current.push(c);
            }
            ',' if depth == 1 => args.push(std::mem::take(&mut current).trim().to_string()),
            _ => current.push(c),
        }
    }
    args
}

/// A number written out.
fn number(arg: &str) -> bool {
    let arg = arg.trim_end_matches("_f32").trim_end_matches("f32");
    arg.parse::<f32>().is_ok()
}

/// A number written out, other than zero.
fn nonzero_literal(arg: &str) -> bool {
    let arg = arg.trim_end_matches("_f32").trim_end_matches("f32");
    arg.parse::<f32>().is_ok_and(|n| n != 0.0)
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Every call to the method or path `name` in `text`, as the offset of its `(`. A method name only counts as itself, not as the tail of a longer one.
fn calls<'a>(text: &'a str, name: &'a str) -> impl Iterator<Item = usize> + 'a {
    let needle = format!("{name}(");
    text.match_indices(&needle)
        .map(|(at, _)| at)
        .filter(move |&at| at == 0 || !is_ident_byte(text.as_bytes()[at - 1]))
        .map(move |at| at + name.len())
        .collect::<Vec<_>>()
        .into_iter()
}

/// The value of every attribute `name` a view gives in `text`: what follows `name:` up to the next space outside brackets, empty for a field or an argument written with one after its colon.
fn attributes<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    text.match_indices(&format!("{name}:"))
        .filter(|(at, _)| text[..*at].ends_with([' ', '\n']))
        .map(|(at, found)| {
            let value = &text[at + found.len()..];
            let mut depth = 0usize;
            let end = value.find(|c: char| {
                match c {
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => depth = depth.saturating_sub(1),
                    _ => {}
                }
                depth == 0 && c.is_whitespace()
            });
            &value[..end.unwrap_or(value.len())]
        })
        .collect()
}

/// Whether `value` is, or anywhere inside it holds, a number written out other than zero.
fn holds_nonzero_literal(value: &str) -> bool {
    value
        .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
        .any(|word| nonzero_literal(word.trim_end_matches("em")))
}

fn count(text: &str) -> BTreeMap<&'static str, usize> {
    let mut found: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut add = |kind: &'static str| *found.entry(kind).or_default() += 1;

    for open in calls(text, "BorderRadius::all") {
        let args = arguments(text, open);
        let arg = args.first().map(String::as_str).unwrap_or_default();
        if nonzero_literal(arg) {
            add("radius-literal");
        } else if arg.replace(' ', "").ends_with("/2.0") {
            add("pill-by-hand");
        }
    }
    for radius in PRIMITIVE_RADII {
        for (at, _) in text.match_indices(radius) {
            let prefixed = at > 0 && is_ident_byte(text.as_bytes()[at - 1]);
            let next = text[at + radius.len()..].trim_start();
            if !prefixed && (next.starts_with('*') || next.starts_with('/')) {
                add("radius-factor");
            }
        }
    }
    for constructor in COLOR_CONSTRUCTORS {
        for (at, _) in text.match_indices(constructor) {
            let written = arguments(text, at + constructor.len() - 1)
                .iter()
                .all(|arg| arg.starts_with('"') || number(arg));
            if written {
                add("color-literal");
            }
        }
    }
    for painter in ["with_fill", "Border::uniform", "Border::per_side"] {
        for open in calls(text, painter) {
            let args = arguments(text, open);
            let paint = args.first().map(String::as_str).unwrap_or_default();
            let named = paint
                .strip_prefix("Color::")
                .is_some_and(|name| name.chars().all(|c| c.is_ascii_uppercase() || c == '_'));
            if named && paint != "Color::TRANSPARENT" {
                add("fixed-paint");
            }
            if painter != "with_fill" && args.iter().skip(1).any(|w| nonzero_literal(w)) {
                add("border-literal");
            }
        }
    }
    for method in SPACING {
        for open in calls(text, method) {
            if arguments(text, open).iter().any(|a| nonzero_literal(a)) {
                add("spacing-literal");
            }
        }
    }
    for method in SIZES {
        for open in calls(text, method) {
            if arguments(text, open).iter().any(|a| nonzero_literal(a)) {
                add("size-literal");
            }
        }
    }
    for open in calls(text, "with_font_weight") {
        if arguments(text, open).iter().any(|a| nonzero_literal(a)) {
            add("weight-literal");
        }
    }
    let whole = |value: &str| nonzero_literal(value.trim_end_matches("em"));
    for (kind, names, literal) in [
        ("spacing-literal", SPACING, whole as fn(&str) -> bool),
        ("size-literal", SIZES, whole),
        ("radius-literal", &["radius"], whole),
        ("border-literal", &["stroke_width"], whole),
        ("weight-literal", &["font_weight"], holds_nonzero_literal),
        ("text-size-literal", &["font_size"], holds_nonzero_literal),
    ] {
        for value in names.iter().flat_map(|name| attributes(text, name)) {
            if literal(value) {
                add(kind);
            }
        }
    }
    found
}

/// What the sources hold now, by file and kind.
fn scanned() -> BTreeMap<(String, String), usize> {
    let src = crate_root().join("src");
    let mut all = BTreeMap::new();
    for file in sources() {
        let text = std::fs::read_to_string(src.join(&file)).expect("a source is readable");
        for (kind, n) in count(&without_comments(&text)) {
            all.insert((file.clone(), kind.to_string()), n);
        }
    }
    all
}

#[test]
fn components_draw_no_literal() {
    let problems: Vec<String> = scanned()
        .into_iter()
        .map(|((file, kind), n)| {
            format!("{file}: {n} `{kind}` — read a theme role, a `shared` helper or the component's tokens instead")
        })
        .collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_scan_sees_each_kind_and_skips_comments_and_zero() {
    let source = r#"
        // gap(8.0) in a comment
        let a = BorderRadius::all(4.0);
        let b = BorderRadius::all(size / 2.0);
        let c = BorderRadius::all(0.0);
        let d = shared::radius() * 3.0;
        let e = shared::pill_radius(side) * 1.0;
        let f = Color::rgba(0.0, 0.0, 0.0, 0.5);
        let g = rect.with_fill(Color::WHITE);
        let h = rect.with_fill(Color::TRANSPARENT);
        let i = Border::uniform(shared::accent(), 2.0);
        let j = LayoutStyle::new().pad_x(10.0).gap(0.0).height(32.0);
        let k = text.with_font_weight(600);
        let l = "gap(8.0)";
        let m = '"';
        let n = gap(8.0);
        let o = Color::rgba(r + m, g + m, b + m, alpha);
        let p = Color::from_hex(typed.trim());
        let q = Color::from_hex("ffffff");
    "#;
    let found = count(&without_comments(source));
    let expected: BTreeMap<&str, usize> = [
        ("radius-literal", 1),
        ("pill-by-hand", 1),
        ("radius-factor", 1),
        ("color-literal", 2),
        ("fixed-paint", 1),
        ("border-literal", 1),
        ("spacing-literal", 2),
        ("size-literal", 1),
        ("weight-literal", 1),
    ]
    .into_iter()
    .collect();
    assert_eq!(found, expected);
}

#[test]
fn the_scan_sees_the_attributes_of_a_view() {
    let source = r#"
        let named = Label { gap: 8.0, width: side };
        row gap:8 pad:(shared::gap_sm(size)) margin_top:0 width:100% min_height:1lh stroke_width:1
            text "font_weight:600" font_weight:(if current { 600 } else { 400 }) font_size:0.75em
            text "x" font_weight:$theme.font_weight_strong font_size:(shared::CAPTION_RATIO)em
    "#;
    let found = count(&without_comments(source));
    let expected: BTreeMap<&str, usize> = [
        ("spacing-literal", 1),
        ("border-literal", 1),
        ("weight-literal", 1),
        ("text-size-literal", 1),
    ]
    .into_iter()
    .collect();
    assert_eq!(found, expected);
}
