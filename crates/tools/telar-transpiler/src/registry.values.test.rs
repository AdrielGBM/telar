//! What the value of an attribute comes to, over every tag and every attribute: one that reads state follows it or is refused, never taken once with nothing said, and one written in parentheses leaves none behind that the compiler calls unused.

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
        ("input", "expanded") => &[("role", "combobox"), ("on_open", "open")],
        (
            "box" | "row" | "col" | "grid",
            "busy" | "controls" | "current" | "keyboard_shortcut" | "toggled" | "expanded"
            | "checked" | "has_popup" | "readonly" | "on_assign" | "consumes_keys",
        ) => &[("role", "button"), ("on_press", "press")],
        ("box" | "row" | "col" | "grid", "multiselectable") => {
            &[("role", "listbox"), ("active_descendant", "(held)")]
        }
        ("box" | "row" | "col" | "grid", "active_descendant") => &[("role", "listbox")],
        ("text", "ellipsis") => &[("max_lines", "2")],
        (
            "scroll",
            "presented" | "stop_while" | "on_key" | "consumes_keys" | "on_focus"
            | "active_descendant" | "multiselectable" | "focus_ring" | "track_focus_id",
        ) => &[("role", "listbox")],
        ("box" | "row" | "col" | "grid", "required") => {
            &[("role", "checkbox"), ("on_press", "press")]
        }
        ("box" | "row" | "col" | "grid", "announces") => &[("role", "status")],
        ("box" | "row" | "col" | "grid", "reached_by") => &[("role", "option")],
        ("box" | "row" | "col" | "grid", "shortcut_keys") => &[("on_any_key", "answer")],
        ("box" | "row" | "col" | "grid", "press_away") => &[("on_press_away", "close")],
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
    let colon = if STATE_STYLE_KEYS.contains(&key) && value.starts_with('(') {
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
        "outlet" => element.replacen("outlet", "outlet panel", 1),
        "view" => element.replacen("view", "view part", 1),
        "mask" => format!("{element}\n    text \"x\"\n    text \"y\""),
        _ => element,
    }
}

fn transpiled(tag: &str, key: &str, value: &str) -> String {
    let placed = match tag {
        "view" => "\n[view \"part\" with:(n: i32)]\ntext \"{n}\"",
        _ => "",
    };
    transpiled_view(&format!("{}{placed}", line(tag, key, value)))
}

fn transpiled_view(view: &str) -> String {
    let source = format!("[logic]\nlet probe = signal(1);\n[view]\n{view}\n");
    crate::transpile_source(&source, "demo", None, None)
        .unwrap_or_else(|error| panic!("{source}: {error}"))
        .rust_code
}

/// The expressions a macro is handed as a list, which a visitor of the file it stands in does not enter.
fn macro_items(mac: &syn::Macro) -> Vec<syn::Expr> {
    let items = Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated;
    mac.parse_body_with(items)
        .map(|items| items.into_iter().collect())
        .unwrap_or_default()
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
        let mut held = Reads {
            closures: self.closures,
            ..Reads::default()
        };
        macro_items(mac)
            .iter()
            .for_each(|item| held.visit_expr(item));
        self.followed += held.followed;
        self.once += held.once;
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

/// The pairs of parentheses `rustc` calls unused: around a whole argument, a closure's body, what a `let` binds, a condition and the value of a block.
#[derive(Default)]
struct UnusedPairs(usize);

impl UnusedPairs {
    fn judge(&mut self, expr: &syn::Expr) {
        self.0 += usize::from(matches!(expr, syn::Expr::Paren(_)));
    }
}

impl<'ast> Visit<'ast> for UnusedPairs {
    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        call.args.iter().for_each(|arg| self.judge(arg));
        syn::visit::visit_expr_call(self, call);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        call.args.iter().for_each(|arg| self.judge(arg));
        syn::visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_closure(&mut self, closure: &'ast syn::ExprClosure) {
        self.judge(&closure.body);
        syn::visit::visit_expr_closure(self, closure);
    }

    fn visit_expr_if(&mut self, branch: &'ast syn::ExprIf) {
        self.judge(&branch.cond);
        syn::visit::visit_expr_if(self, branch);
    }

    fn visit_expr_match(&mut self, choice: &'ast syn::ExprMatch) {
        self.judge(&choice.expr);
        syn::visit::visit_expr_match(self, choice);
    }

    fn visit_local_init(&mut self, init: &'ast syn::LocalInit) {
        self.judge(&init.expr);
        syn::visit::visit_local_init(self, init);
    }

    fn visit_block(&mut self, block: &'ast syn::Block) {
        if let Some(syn::Stmt::Expr(value, None)) = block.stmts.last() {
            self.judge(value);
        }
        syn::visit::visit_block(self, block);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        let mut held = UnusedPairs::default();
        for item in macro_items(mac) {
            held.visit_expr(&item);
        }
        self.0 += held.0;
    }
}

/// How many unused pairs `code` holds, `None` for none and where it is no Rust, its value refused.
fn unused_pairs(code: &str) -> Option<usize> {
    let mut pairs = UnusedPairs::default();
    pairs.visit_file(&syn::parse_file(code).ok()?);
    (pairs.0 > 0).then_some(pairs.0)
}

/// A value in parentheses, which a `.rsx` line needs where Rust does not, reaches the generated code without them: the author cannot take them out of there.
#[test]
fn a_value_in_parentheses_generates_no_pair_the_compiler_calls_unused() {
    let mut unused = Vec::new();
    for (tag, _) in builtin_tags() {
        for spec in tag_attr_specs(tag) {
            for value in [
                "($probe.0)",
                "(probe.0)",
                "(held(\")\"))",
                "(Vec::<(u8, u8)>::new())",
            ] {
                unused.extend(
                    unused_pairs(&transpiled(tag, spec.key, value))
                        .map(|pairs| format!("`{tag} {}:{value}`: {pairs}", spec.key)),
                );
            }
        }
    }
    assert!(unused.is_empty(), "{}", unused.join("\n"));
}

#[test]
fn a_component_call_given_a_value_in_parentheses_generates_no_unused_pair() {
    for view in [
        "chip label:($probe.0)",
        "chip label:(probe.0) on_press:(held)",
        "chip label:(held(\")\"))",
    ] {
        let code = transpiled_view(view);
        assert_eq!(unused_pairs(&code), None, "{view}:\n{code}");
    }
}

/// The parentheses that are the value's own stay: a tuple's, and those a cast or a comparison binds by.
#[test]
fn a_value_keeps_the_parentheses_that_mean_something() {
    for (written, kept) in [
        ("((1, 2))", "(1, 2)"),
        ("(1, 2)", "(1, 2)"),
        ("()", "()"),
        ("(($probe + 1) as f32)", "(probe.get() + 1) as f32"),
        ("((a < b) == c)", "(a < b) == c"),
        ("({ let x = 1; x })", "{ let x = 1; x }"),
        ("(\"a (b, c\")", "\"a (b, c\""),
    ] {
        let code = transpiled("svg", "src", written);
        assert!(code.contains(kept), "{written}: {code}");
    }
}
