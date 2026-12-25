//! Every attribute that reads state follows it, or is refused: what no attribute may do is take the value once and say nothing.

use super::*;
use syn::punctuated::Punctuated;
use syn::visit::Visit;

/// The attributes a line needs beside `key` for `tag` to be built and `key` to mean something, so what the line lacks is not what is judged.
fn beside(tag: &str, key: &str) -> String {
    let required: &[(&str, &str)] = match tag {
        "image" => &[("src", "picture"), ("alt", "\"x\"")],
        "svg" => &[("src", "picture")],
        "input" => &[("value", "typed")],
        "path" => &[("d", "\"M0 0 L8 8\""), ("fill", "#fff"), ("stroke", "#fff")],
        "canvas" => &[("paint", "draw")],
        "lazy" => &[("when", "true")],
        "grid" => &[("cols", "2")],
        _ => &[],
    };
    let companions: &[(&str, &str)] = match (tag, key) {
        ("overlay", "modality" | "press_away" | "owned_by") => &[("on_dismiss", "close")],
        ("input", "valued") => &[
            ("role", "spinbutton"),
            ("on_step", "step"),
            ("on_assign", "assign"),
        ],
        (
            "box" | "row" | "col" | "grid",
            "busy" | "controls" | "current" | "keyboard_shortcut" | "toggled",
        ) => &[("role", "button"), ("on_press", "press")],
        ("box" | "row" | "col" | "grid", "required") => {
            &[("role", "checkbox"), ("on_press", "press")]
        }
        ("box" | "row" | "col" | "grid", "announces") => &[("role", "status")],
        ("box" | "row" | "col" | "grid", "reached_by") => &[("role", "option")],
        ("box" | "row" | "col" | "grid", "shortcut_keys") => &[("on_any_key", "answer")],
        ("scroll", "snap_every") => &[("snap_x", "start")],
        ("box" | "row" | "col" | "grid", key) if key.starts_with("stroke_width") => {
            &[("stroke", "#fff")]
        }
        _ => &[],
    };
    required
        .iter()
        .chain(companions)
        .filter(|(beside, _)| *beside != key)
        .map(|(key, value)| format!(" {key}:{value}"))
        .collect()
}

/// `key`'s value reading the signal `probe`, in the form the key takes one.
fn reading(key: &str) -> &'static str {
    match key {
        "hover_style" | "active_style" | "disabled_style" | "focus_style" => "(fill:$probe)",
        "font_variation" => "(wght $probe)",
        "font_features" => "(liga $probe)",
        "transform_origin" => "($probe start)",
        _ => "$probe",
    }
}

fn line(tag: &str, key: &str, value: &str) -> String {
    let words = if matches!(tag, "text" | "span") {
        " \"x\""
    } else {
        ""
    };
    let colon = if key.ends_with("_style") && value.starts_with('(') {
        ""
    } else {
        ":"
    };
    let element = format!("{tag}{words}{} {key}{colon}{value}", beside(tag, key));
    match tag {
        "span" => format!("text\n    {element}"),
        "children" => format!(
            "row\n    {}",
            element.replacen("children", "children props.children", 1)
        ),
        "mask" => format!("{element}\n    text \"x\"\n    text \"y\""),
        _ => element,
    }
}

fn transpiled(tag: &str, key: &str, value: &str) -> String {
    let source = format!(
        "[logic]\nlet probe = signal(1);\n[view]\n{}\n",
        line(tag, key, value)
    );
    crate::transpile_source(&source, "demo", None, None)
        .unwrap_or_else(|error| panic!("{source}: {error}"))
        .rust_code
}

/// Where the generated code reads the signal `probe`: inside a closure, which runs again as it changes, or outside every one, where it is read as the view is built.
#[derive(Default)]
struct Reads {
    closures: usize,
    followed: usize,
    once: usize,
}

impl<'ast> Visit<'ast> for Reads {
    fn visit_expr_closure(&mut self, closure: &'ast syn::ExprClosure) {
        self.closures += 1;
        syn::visit::visit_expr_closure(self, closure);
        self.closures -= 1;
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        let untracked = matches!(&*call.func, syn::Expr::Path(path)
            if path.path.segments.last().is_some_and(|last| last.ident == "untrack"));
        if let (true, [syn::Expr::Closure(read)]) =
            (untracked, call.args.iter().collect::<Vec<_>>().as_slice())
        {
            return self.visit_expr(&read.body);
        }
        syn::visit::visit_expr_call(self, call);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        let items = Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated;
        if let Ok(items) = mac.parse_body_with(items) {
            let mut held = Reads {
                closures: self.closures,
                ..Reads::default()
            };
            items.iter().for_each(|item| held.visit_expr(item));
            self.followed += held.followed;
            self.once += held.once;
        }
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let of_probe =
            matches!(&*call.receiver, syn::Expr::Path(path) if path.path.is_ident("probe"));
        if of_probe && call.method == "get" {
            match self.closures {
                0 => self.once += 1,
                _ => self.followed += 1,
            }
        }
        syn::visit::visit_expr_method_call(self, call);
    }
}

fn reads(code: &str) -> Option<Reads> {
    let file = syn::parse_file(code).ok()?;
    let mut reads = Reads::default();
    reads.visit_file(&file);
    Some(reads)
}

/// Where the state `tag`'s `key` reads ends up in the code it becomes.
#[derive(Debug, PartialEq)]
enum Outcome {
    Followed,
    TakenOnce,
    Dropped,
    Refused(String),
}

fn outcome(tag: &str, key: &str) -> Outcome {
    let code = transpiled(tag, key, reading(key));
    if let Some((_, refusal)) = code.split_once("compile_error!(") {
        return Outcome::Refused(refusal.lines().next().unwrap_or_default().to_string());
    }
    let reads = reads(&code).unwrap_or_else(|| panic!("`{tag} {key}:` generates no Rust:\n{code}"));
    match reads {
        Reads { followed: 1.., .. } => Outcome::Followed,
        Reads { once: 1.., .. } => Outcome::TakenOnce,
        _ => Outcome::Dropped,
    }
}

/// The keys whose value is a notation of its own with no place for a `$`, and what it spells: the value check says what to write.
const NOTATIONS: &[(&str, &str)] = &[
    ("d", "path data, turned into a path as the program is built"),
    (
        "view_box",
        "four numbers, which give the path its natural size",
    ),
    ("stroke_dash", "a list of lengths"),
    ("stroke_dash_offset", "one plain number"),
    ("col_span", "a count of tracks"),
    ("row_span", "a count of tracks"),
    ("transition", "the properties that animate and how"),
    (
        "surface",
        "the amendment handed to the component, read as the box is painted",
    ),
];

/// Whether `why` refuses a reading by saying what `spec` takes: one of a closed list of words, nothing at all for a flag, or a notation.
fn says_what_is_written(spec: &AttrSpec, why: &str) -> bool {
    match spec.kind {
        Some(ValueKind::Keywords(_)) => {
            why.contains("is not a value of") || why.contains("takes no value")
        }
        _ => {
            NOTATIONS.iter().any(|(key, _)| *key == spec.key)
                && (why.contains("$probe") || why.contains(&format!("`{}`", spec.key)))
        }
    }
}

#[test]
fn an_attribute_that_reads_state_follows_it_or_is_refused() {
    let mut broken = Vec::new();
    for (tag, _) in builtin_tags() {
        for spec in tag_attr_specs(tag) {
            if spec.flow != Flow::Reading {
                continue;
            }
            let outcome = outcome(tag, spec.key);
            let kept = match (spec.state, &outcome) {
                (StateRead::Followed, Outcome::Refused(why)) => says_what_is_written(&spec, why),
                (StateRead::Followed, outcome) => *outcome == Outcome::Followed,
                (StateRead::Refused(instead), Outcome::Refused(why)) => {
                    why.contains(&format!("`{}:`", spec.key)) && why.contains(instead)
                }
                (StateRead::Once(_), outcome) => *outcome == Outcome::TakenOnce,
                (StateRead::Refused(_), _) => false,
            };
            if !kept {
                broken.push(format!(
                    "`{tag} {}:` {:?}: {outcome:?}",
                    spec.key, spec.state
                ));
            }
        }
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}
