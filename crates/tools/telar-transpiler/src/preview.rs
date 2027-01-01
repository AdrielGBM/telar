//! The `[previews]` meta section and its `[preview]` variants: a build fn per variant and the `{STEM}_PREVIEW_ENTRIES` table that lists them, inside `::telar::__previews!` so a build without the `previews` feature compiles none of it.
//!
//! A variant reads its inputs from the canvas's `PreviewContext`, named `__preview` in its build fn:
//!
//! - each `signals(name:default)` becomes a two-way signal the body reads as `$name`, through `::telar::__preview_signal!`;
//! - each `args(name:default)` becomes the arg's value the body reads as `$name`, through `::telar::__preview_arg!`, so a change of its control builds the preview again;
//! - each literal attribute of the root component call becomes a value its control can change, through `::telar::__preview_arg!`, unless the header says `args:none`;
//! - every call to the component under preview logs the callbacks it holds in the canvas's action log, as a Rust preview's calls do.
//!
//! A `[play]` zone is part of its preview's source and is also compiled, into a `{component}_play_{i}` fn the entry's `.play(…)` runs against the mounted preview.

use std::fmt::Write;
use std::ops::Range;

use semantics_core::LocaleTag;
use telar_parser::{
    ArgDecl, ArgKind, Attr, ControlDecl, Element, Preview, PreviewsMeta, RsxDocument, StyleClass,
    StyleProp, Value, ViewNode,
};
use telar_project::naming::{
    is_ident, preview_entries_const_name, preview_file_expr, preview_slug, to_pascal_case,
};
use telar_project::{
    AssetContext, MATRIX_GLOBAL_AXES, MatrixAxis, MatrixDirection, Viewport, is_preview_name,
};

use crate::codegen::{Code, push_theme_binding, scheme_binding};
use crate::source_map::{ExprSpan, ShadowBinding};
use crate::split::split_top_level;
use crate::style::{format_f32, hex_to_color_expr};
use crate::theme_access::ThemeAccess;
use crate::view::{
    ViewGen, expr_marker, is_component_tag, on_source_line, props_type, resolve_source_map,
};

/// What the previews of one `.rsx` are emitted against.
pub(crate) struct Previews<'a> {
    pub document: &'a RsxDocument,
    /// The snake-case name of the component the previews belong to, which names their build fns, their ids and their table.
    pub component: &'a str,
    /// The props type of that component, which describes it to the docs and refines its args' controls. `None` to read it from the root of each preview, as a preview file does.
    pub props_type: Option<&'a str>,
    /// The `.rsx` text, which each preview's source is cut from.
    pub source: &'a str,
    pub assets: Option<&'a AssetContext>,
    pub theme: ThemeAccess,
    pub theme_type: Option<&'a str>,
    /// The `.rsx` path relative to its package root, which each entry records as where it is written.
    pub rsx_path: Option<&'a str>,
    pub classes: &'a [StyleClass],
    /// What the file's items declare, which a build fn sees as a sibling of them and a bare word naming one means.
    pub bindings: &'a [String],
}

/// The local a build fn binds the canvas's action log to, which the body reads as `actions` to log a call no root prop holds.
pub(crate) const ACTIONS: &str = "actions";

/// The opening of the block every preview item is emitted in; [`CLOSE`] ends it.
pub(crate) const OPEN: &str = "::telar::__previews! {\n";
pub(crate) const CLOSE: &str = "}\n";

/// What the build fns copy verbatim from the `.rsx`, for the file's source map.
#[derive(Default)]
pub(crate) struct Mapped {
    pub expr_spans: Vec<ExprSpan>,
    pub shadows: Vec<ShadowBinding>,
}

/// Emits a build fn per preview, the `compile_error!` of each option or arg the previews get wrong on the line that wrote it, and the entry table, which a meta section with no preview under it has none of. Positions in what it answers are offsets in `code`.
pub(crate) fn emit_variants(code: &mut Code, previews: &Previews<'_>) -> Mapped {
    let doc = previews.document;
    let mut mapped = Mapped::default();
    let meta_options = doc
        .previews_meta
        .as_ref()
        .map_or(&[][..], |meta| &meta.options);
    let (meta, meta_errors) = Options::parse(meta_options, "[previews]");
    if let Some(meta) = &doc.previews_meta {
        push_errors(code, &meta_errors, meta.line);
    }
    if doc.previews.is_empty() {
        return mapped;
    }

    let handles = crate::handles::bare_handles(previews.source);
    let mut entries = Vec::new();
    for (index, preview) in doc.previews.iter().enumerate() {
        let header = format!("[preview {:?}]", preview.name);
        let (own, mut errors) = Options::parse(&preview.options, &header);
        if own.snapshot.is_some() && !has_play(preview) {
            errors.push(format!(
                "{header} `snapshot:` picks the moments of a play its snapshots keep, and the preview has no [play]"
            ));
        }
        let options = own.over(&meta);
        errors.extend(options.errors(&header));
        if preview.args.iter().any(|arg| arg.name == ACTIONS) {
            errors.push(format!(
                "{header} declares an arg named `{ACTIONS}`, which is the preview's action log, read as `{ACTIONS}`: give the arg another name"
            ));
        }

        let explicit: Vec<String> = preview.args.iter().map(|arg| arg.name.clone()).collect();
        let plain: Vec<String> = preview
            .args
            .iter()
            .filter(|arg| arg.kind == ArgKind::Value)
            .map(|arg| arg.name.clone())
            .chain([ACTIONS.to_string()])
            .collect();
        errors.extend(signal_reads_of_plain(
            &header,
            excerpt(previews.source, &doc.previews, index),
            &plain,
        ));
        let root = root_component(&preview.body);
        let mut view = ViewGen::new(previews.classes, previews.assets)
            .with_source(previews.source)
            .with_theme_access(previews.theme)
            .with_previewed(previews.component)
            .with_locals(
                explicit
                    .iter()
                    .cloned()
                    .chain([ACTIONS.to_string()])
                    .collect(),
            )
            .with_file_bindings(
                previews
                    .bindings
                    .iter()
                    .cloned()
                    .chain(crate::view::view_let_names(&preview.body))
                    .chain(plain.iter().cloned())
                    .collect(),
            );
        let implicit: Vec<&Attr> = match (root, options.implicit_args) {
            (Some(root), true) => view.implicit_args(root),
            _ => Vec::new(),
        };
        if let Some(root) = root {
            view = view.with_preview_root(root, options.implicit_args);
        }
        errors.extend(arg_conflicts(&header, &preview.args, &implicit));
        errors.extend(control_errors(
            &header,
            &preview.controls,
            &explicit,
            &implicit,
        ));
        if let Some(matrix) = &options.matrix {
            errors.extend(unknown_arg_axes(
                &header,
                &matrix.axes(),
                &explicit,
                &implicit,
            ));
        }

        let body = view.generate_root(&preview.body);
        emit_build_fn(
            code,
            previews,
            preview,
            index,
            options.fixture.as_deref(),
            &body,
            &mut mapped,
        );
        emit_play_fn(code, previews.component, preview, index);
        push_errors(code, &errors, preview.line);

        let entry = match id_suffix(previews.component, &doc.previews, index) {
            Ok(suffix) => Entry {
                previews,
                preview,
                index,
                suffix: &suffix,
                handles: &handles,
                meta: doc.previews_meta.as_ref(),
                options: &options,
                root,
                implicit: &implicit,
            }
            .render(),
            Err(message) => format!("    compile_error!({message:?}),\n"),
        };
        entries.push((preview.line, entry));
    }

    code.push("\n", None);
    let const_name = preview_entries_const_name(previews.component);
    code.push(
        &format!("pub const {const_name}: &[::telar::preview::PreviewEntry] = &[\n"),
        None,
    );
    for (line, entry) in entries {
        let src = Some(line.saturating_sub(1) as u32);
        for text in entry.lines() {
            code.push(text, src);
            code.push("\n", src);
        }
    }
    code.push("];\n", None);
    mapped
}

fn has_play(preview: &Preview) -> bool {
    preview
        .play
        .as_ref()
        .is_some_and(|play| !play.source.trim().is_empty())
}

fn emit_play_fn(code: &mut Code, component: &str, preview: &Preview, index: usize) {
    let Some(play) = preview.play.as_ref().filter(|_| has_play(preview)) else {
        return;
    };
    code.push("\n", None);
    code.push(
        "#[allow(dead_code, unused_imports, unused_variables)]\n",
        None,
    );
    code.push(
        &format!("pub fn {component}_play_{index}(canvas: &mut ::telar::preview::Play) -> ::telar::preview::PlayResult {{\n"),
        None,
    );
    code.push(
        "    use ::telar::Role;\n    use ::telar::preview::*;\n",
        None,
    );
    for (offset, line) in play.source.lines().enumerate() {
        let src = Some((play.start_line - 1 + offset) as u32);
        if !line.trim().is_empty() {
            code.push("    ", src);
        }
        code.push(line, src);
        code.push("\n", src);
    }
    code.push("    Ok(())\n", None);
    code.push("}\n", None);
}

/// The root of a preview's body when it is one component call: the call whose literal attributes are args and whose callbacks are logged.
fn root_component(body: &[ViewNode]) -> Option<&Element> {
    let mut nodes = body
        .iter()
        .filter(|node| !matches!(node, ViewNode::Comment(_)));
    match (nodes.next(), nodes.next()) {
        (Some(ViewNode::Element(element)), None) if is_component_tag(&element.tag) => Some(element),
        _ => None,
    }
}

fn emit_build_fn(
    code: &mut Code,
    previews: &Previews<'_>,
    preview: &Preview,
    index: usize,
    fixture: Option<&str>,
    body: &str,
    mapped: &mut Mapped,
) {
    let component = previews.component;
    code.push("\n", None);
    code.push("#[allow(dead_code, unused_variables, unused_mut)]\n", None);
    code.push(
        &format!("pub fn {component}_preview_{index}(__preview: &::telar::preview::PreviewContext) -> Result<Box<dyn LayoutItem>, LayoutError> {{\n"),
        None,
    );
    push_theme_binding(code, previews.theme_type);
    let binds_scheme = preview.args.iter().any(|arg| arg.name == "scheme");
    if let Some(binding) = scheme_binding(body, binds_scheme) {
        code.push(binding, None);
    }
    // A path rather than a `[logic]` name: a component's logic zone is emitted inside the component fn, which a sibling preview fn cannot see into.
    if let Some(fixture) = fixture {
        code.push(&format!("    {fixture}();\n"), None);
    }
    let signals: String = std::iter::once(format!("    let {ACTIONS} = __preview.actions();\n"))
        .chain(preview.args.iter().map(|arg| {
            on_source_line(
                preview.line,
                &format!(
                    "    let {} = ::telar::{}!(__preview, {:?}, {});",
                    arg.name,
                    match arg.kind {
                        ArgKind::Signal => "__preview_signal",
                        ArgKind::Value => "__preview_arg",
                    },
                    arg.name,
                    arg_default_expr(arg)
                ),
            ) + "\n"
        }))
        .collect();
    let prefix = code.out.len();
    let resolved = resolve_source_map(&format!("{signals}{body}"));
    for (line, src) in &resolved.lines {
        code.push(line, *src);
        code.push("\n", *src);
    }
    for &(rel, rsx_start, len) in &resolved.expr_spans {
        mapped.expr_spans.push(ExprSpan {
            rsx_start,
            len,
            gen_start: (prefix + rel) as u32,
        });
    }
    for (rel, name) in &resolved.shadows {
        mapped.shadows.push(ShadowBinding {
            gen_decl: (prefix + rel) as u32,
            name: name.clone(),
        });
    }
    if !code.out.ends_with('\n') {
        code.push("\n", None);
    }
    code.push("}\n", None);
}

/// Each error as an item-level `compile_error!` attributed to the 1-based `.rsx` `line` of the header that wrote it.
fn push_errors(code: &mut Code, errors: &[String], line: usize) {
    let src = Some(line.saturating_sub(1) as u32);
    for error in errors {
        code.push(&format!("compile_error!({error:?});\n"), src);
    }
}

/// The `--<component>--<slug(name)>` that follows the crate name in the id of the `index`th preview, or why the preview cannot have one: an id names exactly one preview for as long as its name stays the same, so a name that slugs to nothing, or to what an earlier preview's already did, is refused rather than numbered.
fn id_suffix(component: &str, previews: &[Preview], index: usize) -> Result<String, String> {
    let name = &previews[index].name;
    let suffix = telar_project::naming::preview_id_suffix(component, name)
        .map_err(|error| error.to_string())?;
    let slug = preview_slug(name);
    if let Some(earlier) = previews[..index]
        .iter()
        .find(|earlier| preview_slug(&earlier.name) == slug)
    {
        return Err(format!(
            "[preview \"{name}\"] has the same id as [preview \"{}\"] on line {}: `{component}--{slug}`; rename one of them",
            earlier.name, earlier.line
        ));
    }
    Ok(suffix)
}

/// One element of the entry table.
struct Entry<'e> {
    previews: &'e Previews<'e>,
    preview: &'e Preview,
    index: usize,
    suffix: &'e str,
    /// Where the whole file names a handle bare.
    handles: &'e [Range<usize>],
    meta: Option<&'e PreviewsMeta>,
    options: &'e Options,
    root: Option<&'e Element>,
    implicit: &'e [&'e Attr],
}

impl Entry<'_> {
    fn render(&self) -> String {
        let (component, preview) = (self.previews.component, self.preview);
        let file = match self.previews.rsx_path {
            Some(path) => preview_file_expr(path),
            None => "\"\"".to_string(),
        };
        let mut entry = format!(
            "    ::telar::preview::PreviewEntry::new(concat!(env!(\"CARGO_CRATE_NAME\"), {:?}), {component:?}, {:?}, {component}_preview_{})\n        .package(env!(\"CARGO_PKG_NAME\"))\n        .location({file}, {})",
            self.suffix, preview.name, self.index, preview.line
        );
        let mut push = |setter: String| {
            let _ = write!(entry, "\n        .{setter}");
        };
        if let Some(title) = self.meta.and_then(|meta| meta.title.as_deref()) {
            push(format!("title({title:?})"));
        }
        if let Some(docs) = self
            .meta
            .map(|meta| meta.body.as_str())
            .filter(|body| !body.is_empty())
        {
            push(format!("docs({docs:?})"));
        }
        let source = excerpt(
            self.previews.source,
            &self.previews.document.previews,
            self.index,
        );
        push(format!(
            "source({source:?}, &[::telar::preview::SourceSpan::new(0, {}, {})])",
            source.len(),
            preview.line
        ));
        let start = line_offset(self.previews.source, preview.line);
        let handles: Vec<String> = self
            .handles
            .iter()
            .filter(|handle| start <= handle.start && handle.end <= start + source.len())
            .map(|handle| format!("{}..{}", handle.start - start, handle.end - start))
            .collect();
        if !handles.is_empty() {
            push(format!("source_handles(&[{}])", handles.join(", ")));
        }
        if has_play(preview) {
            push(format!("play({component}_play_{})", self.index));
        }
        if let Some(props) = self.props_type() {
            push(format!(
                "props(<{props} as ::telar::preview::HasPropsSchema>::schema)"
            ));
        }
        if let Some(tag) = self.builtin() {
            push(format!("builtin(&{tag})"));
        }
        let specs = self.arg_specs();
        if !specs.is_empty() {
            push(format!("args(&[{}])", specs.join(", ")));
        }
        self.options.push_setters(&mut push);
        entry.push_str(",\n");
        entry
    }

    /// The props type of the component under preview: the file's own, or the one the root names when the file previews a component written elsewhere. `None` for a built-in tag, which takes attributes rather than props.
    fn props_type(&self) -> Option<String> {
        if let Some(props) = &self.options.props {
            return Some(props.clone());
        }
        if let Some(props) = self.previews.props_type {
            return Some(props.to_string());
        }
        let component = self.previews.component;
        if crate::registry::is_builtin_tag(component) {
            return None;
        }
        Some(match self.root {
            Some(root) if root.tag.rsplit("::").next() == Some(component) => props_type(&root.tag),
            _ => to_pascal_case(component) + "Props",
        })
    }

    /// The built-in tag under preview as its docs page describes it, for a file named after one.
    fn builtin(&self) -> Option<String> {
        let tag = self.previews.component;
        let doc = crate::registry::builtin_tag_doc(tag)?;
        let attributes: Vec<String> = crate::registry::tag_attr_specs(tag)
            .iter()
            .map(|spec| {
                format!(
                    "::telar::preview::BuiltinAttribute::new({:?}, {:?}, {:?})",
                    spec.key,
                    spec.takes(),
                    spec.doc
                )
            })
            .collect();
        Some(format!(
            "::telar::preview::BuiltinTag::new({tag:?}, {doc:?}, &[{}])",
            attributes.join(", ")
        ))
    }

    /// The args the preview declares ahead of being built, so each has its control before the first build: the `signals(…)` ones live, the `args(…)` and implicit ones read at build. A default is declared only where its text form is certain from the literal.
    fn arg_specs(&self) -> Vec<String> {
        let explicit = self.preview.args.iter().map(|arg| {
            let spec = format!("::telar::preview::ArgSpec::new({:?})", arg.name);
            let spec = match arg.kind {
                ArgKind::Signal => {
                    format!("{spec}.binding(::telar::preview::ArgBinding::Live)")
                }
                ArgKind::Value => spec,
            };
            self.refined(
                &arg.name,
                with_default(spec, arg_value_text(&arg.default, Numbers::AsWritten)),
            )
        });
        let implicit = self.implicit.iter().map(|attr| {
            let spec = format!("::telar::preview::ArgSpec::new({:?})", attr.key);
            let default =
                arg_value_text(&attr.value, Numbers::AsFloat).or_else(|| word_text(&attr.value));
            self.refined(&attr.key, with_default(spec, default))
        });
        explicit.chain(implicit).collect()
    }

    /// `spec` with the refinement the preview's `controls(…)` writes for `name`, where it writes a valid one.
    fn refined(&self, name: &str, spec: String) -> String {
        let refinement = self
            .preview
            .controls
            .iter()
            .find(|control| control.name == name)
            .and_then(|control| refinement_fn(&control.refinement).ok());
        match refinement {
            Some(refine) => format!("{spec}.refine({refine})"),
            None => spec,
        }
    }
}

/// The text form of an implicit arg written as a word of the vocabulary, which is the word itself.
fn word_text(value: &Value) -> Option<String> {
    let text = value.text().trim();
    (matches!(value, Value::Expr(_)) && is_ident(text)).then(|| text.to_string())
}

fn with_default(spec: String, default: Option<String>) -> String {
    match default {
        Some(text) => format!("{spec}.default({text:?})"),
        None => spec,
    }
}

/// The text of the `index`th preview as written, from its header to the next one or the end of the file, without trailing blank lines.
fn excerpt<'s>(source: &'s str, previews: &[Preview], index: usize) -> &'s str {
    let start = line_offset(source, previews[index].line);
    let end = previews
        .get(index + 1)
        .map_or(source.len(), |next| line_offset(source, next.line));
    source.get(start..end).unwrap_or("").trim_end()
}

/// The byte offset where the 1-based `line` of `source` starts, or the end of `source` past its last line.
fn line_offset(source: &str, line: usize) -> usize {
    if line <= 1 {
        return 0;
    }
    source
        .match_indices('\n')
        .nth(line - 2)
        .map_or(source.len(), |(at, _)| at + 1)
}

/// The Rust a declared arg starts from: a quoted default is a string, a hex color a `Color`, and anything else the expression as written, mapped back to where it was written.
fn arg_default_expr(arg: &ArgDecl) -> String {
    match &arg.default {
        Value::Quoted(text) => format!("{:?}", text.as_str()),
        Value::Flag => "true".to_string(),
        Value::Expr(text) | Value::Directive(text) => {
            let text = text.trim();
            if text.starts_with('#') && geometry_core::parse_hex(text).is_some() {
                return hex_to_color_expr(text);
            }
            format!("{}{text}", expr_marker(arg.default_start, text.len()))
        }
    }
}

/// Whether a root attribute's value is a literal, which a preview reads as an arg: a string, a flag, a bool, a number, a hex color or a path to a constant such as `Variant::Primary`.
pub(crate) fn is_literal(value: &Value) -> bool {
    match value {
        Value::Flag | Value::Quoted(_) => true,
        Value::Expr(text) => literal_expr(text.trim()).is_some(),
        Value::Directive(_) => false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Literal {
    Bool,
    Number,
    Color,
    Path,
}

fn literal_expr(text: &str) -> Option<Literal> {
    if text == "true" || text == "false" {
        return Some(Literal::Bool);
    }
    if text.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.'))
        && (text.parse::<f32>().is_ok_and(f32::is_finite) || arg_number(text).is_some())
    {
        return Some(Literal::Number);
    }
    if text.starts_with('#') {
        return geometry_core::parse_hex(text).map(|_| Literal::Color);
    }
    let mut segments = text.split("::");
    let is_path = segments.clone().count() > 1 && segments.all(is_ident);
    is_path.then_some(Literal::Path)
}

/// How a number reaches the arg it is the default of: as written, for a `signals(…)` default, which is a Rust expression; or as an `f32` literal, the way a component attribute's number is emitted.
#[derive(Clone, Copy)]
enum Numbers {
    AsWritten,
    AsFloat,
}

/// The arg value a literal starts as, in the text form a control, a link and a hot reload carry, or `None` where only the arg's type can say: a path to a constant, or an expression.
fn arg_value_text(value: &Value, numbers: Numbers) -> Option<String> {
    let text = match value {
        Value::Flag => return Some("true".to_string()),
        Value::Quoted(text) => return Some(quoted_arg_text(text.as_str())),
        Value::Expr(text) => text.trim(),
        Value::Directive(_) => return None,
    };
    match literal_expr(text)? {
        Literal::Bool => Some(text.to_string()),
        Literal::Color => {
            let [r, g, b, a] = geometry_core::parse_hex(text)?;
            Some(match a {
                255 => format!("#{r:02x}{g:02x}{b:02x}"),
                _ => format!("#{r:02x}{g:02x}{b:02x}{a:02x}"),
            })
        }
        Literal::Number => match (numbers, text.parse::<f32>()) {
            (Numbers::AsFloat, Ok(number)) => Some(format_f32(number)),
            _ => arg_number(text),
        },
        Literal::Path => None,
    }
}

/// `text` quoted the way the arg value text form writes a string.
fn quoted_arg_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

const NUMBER_SUFFIXES: &[&str] = &[
    "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "f32",
    "f64",
];

/// The Rust number literal `text` in the arg value text form, its type suffix dropped: `3u32` is `3`.
fn arg_number(text: &str) -> Option<String> {
    let number = NUMBER_SUFFIXES
        .iter()
        .find_map(|suffix| text.strip_suffix(suffix))
        .unwrap_or(text);
    is_arg_number(number).then(|| number.to_string())
}

/// Whether `text` is a number as the arg value text form writes one: an integer, or a float carrying a `.` or an exponent, with neither a suffix nor a `_`.
fn is_arg_number(text: &str) -> bool {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    if digits.is_empty() {
        return false;
    }
    if digits.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    digits.starts_with(|c: char| c.is_ascii_digit())
        && digits.contains(['.', 'e', 'E'])
        && text.parse::<f64>().is_ok()
}

/// An explicit arg that a literal attribute of the root also sets, which would give one control two values.
fn arg_conflicts(header: &str, args: &[ArgDecl], implicit: &[&Attr]) -> Vec<String> {
    args.iter()
        .filter(|arg| implicit.iter().any(|attr| attr.key == arg.name))
        .map(|arg| {
            format!(
                "{header} declares `{name}` in its header and also sets it as a literal on its root: bind the root to it with `{name}:${name}`, or leave it out of the header",
                name = arg.name
            )
        })
        .collect()
}

/// Each `$name` the preview, as `written`, for a name that holds a plain value, an `args(…)` arg or the action log: `$` reads a signal, so it would ask the value for a read it has none of.
fn signal_reads_of_plain(header: &str, written: &str, plain: &[String]) -> Vec<String> {
    plain
        .iter()
        .filter(|name| reads_as_signal(written, name))
        .map(|name| {
            let or_declare = match name.as_str() {
                ACTIONS => "",
                _ => ", or declare it in `signals(…)` for one",
            };
            format!(
                "{header} reads `${name}`, but `{name}` holds a plain value rather than a signal: write it bare, `{name}`{or_declare}"
            )
        })
        .collect()
}

fn reads_as_signal(body: &str, name: &str) -> bool {
    body.match_indices('$').any(|(at, _)| {
        let rest = &body[at + 1..];
        rest.starts_with(name)
            && !rest[name.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_')
    })
}

/// A matrix's arg axis that names no arg of the preview, so its cells would differ in nothing.
fn unknown_arg_axes(
    header: &str,
    axes: &[&MatrixAxis],
    explicit: &[String],
    implicit: &[&Attr],
) -> Vec<String> {
    axes.iter()
        .filter_map(|axis| match axis {
            MatrixAxis::Arg { name, .. } | MatrixAxis::ArgValues { name } => Some(name),
            _ => None,
        })
        .filter(|name| {
            !explicit.contains(name) && !implicit.iter().any(|attr| &attr.key == *name)
        })
        .map(|name| {
            format!(
                "{header} `matrix:` varies `{name}`, which is neither one of {} nor an arg of this preview: declare it in `signals(…)` or `args(…)`, or write it as a literal attribute of the root component",
                MATRIX_GLOBAL_AXES.join(", ")
            )
        })
        .collect()
}

/// The header options of a `[previews]` meta section or a `[preview]` variant, read and checked. A variant's own options stand over the meta section's, which every variant shares.
#[derive(Clone, Default)]
struct Options {
    layout: Option<&'static str>,
    viewport: Option<(f32, f32)>,
    bg: Option<String>,
    mode: Option<String>,
    locale: Option<LocaleTag>,
    dir: Option<&'static str>,
    safe_area: Option<[f32; 4]>,
    tags: Vec<String>,
    matrix: Option<Matrix>,
    decorator: Option<String>,
    fixture: Option<String>,
    snapshot: Option<&'static str>,
    surface: Option<(f32, f32)>,
    animate: bool,
    /// `false` when the header says `args:none`.
    implicit_args: bool,
    /// Whether `args:` was written, so a variant's says more than the meta section's.
    args_written: bool,
    /// The props type `props:(…)` names, for a component whose props are generic over a type its call infers.
    props: Option<String>,
}

/// A matrix a header names or writes out.
#[derive(Clone)]
enum Matrix {
    One(Grid),
    /// Several grids, `[(mode size) (mode tone)]`, each expanded on its own.
    Grids(Vec<Grid>),
}

/// One grid of a matrix: a matrix's name, or its axes written out.
#[derive(Clone)]
enum Grid {
    Named(String),
    Axes(Vec<MatrixAxis>),
}

/// An option a preview header takes: `key:value`, or for [`Animate`](Self::Animate) a bare flag. `signals(name:default …)` is the one declaration that is not an option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewOption {
    /// Sets the layout: `padded`, `centered` or `fullscreen`.
    Layout,
    /// Sets the viewport size, `WIDTHxHEIGHT` in logical pixels.
    Viewport,
    /// Sets the background color, in hex.
    Bg,
    /// Sets the theme mode, such as `dark`.
    Mode,
    /// Sets the locale as a language tag.
    Locale,
    /// Sets the text direction, `ltr` or `rtl`.
    Dir,
    /// Sets how far in from each edge the system keeps the canvas, `TOP,RIGHT,BOTTOM,LEFT` in logical pixels.
    SafeArea,
    /// Tags the preview with a bracketed list of names for filtering.
    Tags,
    /// Names the matrix of variants the preview is rendered across.
    Matrix,
    /// Names a decorator that wraps the preview's view.
    Decorator,
    /// Names a fixture function that seeds state before the preview renders.
    Fixture,
    /// Renders the preview on a surface of the given `WIDTHxHEIGHT`, in logical pixels.
    Surface,
    /// Marks a surface preview as animated; the only option written bare.
    Animate,
    /// Picks which moment of a `[play]` is snapshotted: `start`, `end` or `both`.
    Snapshot,
    /// `args:none` keeps the root's literals fixed instead of exposing them as args.
    Args,
    /// Names the props type of a component the preview builds.
    Props,
}

impl PreviewOption {
    /// Every option, in the order a message lists them.
    pub const ALL: [PreviewOption; 16] = [
        Self::Layout,
        Self::Viewport,
        Self::Bg,
        Self::Mode,
        Self::Locale,
        Self::Dir,
        Self::SafeArea,
        Self::Tags,
        Self::Matrix,
        Self::Decorator,
        Self::Fixture,
        Self::Surface,
        Self::Animate,
        Self::Snapshot,
        Self::Args,
        Self::Props,
    ];

    /// What the option does.
    pub fn doc(self) -> &'static str {
        match self {
            Self::Layout => {
                "How the canvas places the preview: `padded`, `centered` or `fullscreen`."
            }
            Self::Viewport => "The canvas size in logical px, `WIDTHxHEIGHT`.",
            Self::Bg => "The canvas background, a hex color.",
            Self::Mode => "The theme mode the canvas renders in, by the id it is registered under.",
            Self::Locale => "The locale the canvas renders in, a BCP 47 language tag.",
            Self::Dir => {
                "The canvas's writing direction, `ltr` or `rtl`, whatever the locale's own."
            }
            Self::SafeArea => {
                "How far in from each edge the system keeps the canvas for itself, as a device's notch and home indicator do: `TOP,RIGHT,BOTTOM,LEFT` in logical px. A device the workshop shows the canvas as brings its own."
            }
            Self::Tags => "Free-form labels the workshop filters by: `tags:[stateful slow]`.",
            Self::Matrix => {
                "Renders the preview once per cell: a matrix named in `[telar.previews.matrices]` or the built-in `themes`, or its axes written out, `matrix:(mode:[light dark] size:[12 16])`."
            }
            Self::Decorator => {
                "A fn that wraps the preview's tree, by its path: `decorator:frames::card`."
            }
            Self::Fixture => {
                "A fn called before the preview builds, by its path: `fixture:seed_state`."
            }
            Self::Surface => {
                "Mounts the preview as a surface of this size, `WIDTHxHEIGHT`, the way a compositor would."
            }
            Self::Animate => "A flag beside `surface:`: plays the root's enter transition.",
            Self::Snapshot => {
                "Which moments of the preview's play its snapshots keep: `end`, as the play leaves the canvas (the default), `start`, as it opens, or `both`."
            }
            Self::Args => {
                "`args:none` keeps the root's literal attributes fixed rather than turning each into an arg."
            }
            Self::Props => {
                "The props type the docs describe, for a component generic over a type its call infers: `props:(SelectProps<&'static str>)`."
            }
        }
    }

    /// How a header writes the option.
    pub fn key(self) -> &'static str {
        match self {
            Self::Layout => "layout",
            Self::Viewport => "viewport",
            Self::Bg => "bg",
            Self::Mode => "mode",
            Self::Locale => "locale",
            Self::Dir => "dir",
            Self::SafeArea => "safe_area",
            Self::Tags => "tags",
            Self::Matrix => "matrix",
            Self::Decorator => "decorator",
            Self::Fixture => "fixture",
            Self::Surface => "surface",
            Self::Animate => "animate",
            Self::Snapshot => "snapshot",
            Self::Args => "args",
            Self::Props => "props",
        }
    }

    /// The option a header writes as `key`, or why there is none: the error names `key` and lists the options there are.
    pub fn parse(key: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|option| option.key() == key)
            .ok_or_else(|| {
                let keys: Vec<&str> = Self::ALL.into_iter().map(Self::key).collect();
                format!(
                    "has no option `{key}`: a preview header takes {}",
                    keys.join(", ")
                )
            })
    }

    /// The option as a header writes it.
    pub fn example(self) -> &'static str {
        match self {
            Self::Layout => "layout:centered",
            Self::Viewport => "viewport:390x844",
            Self::Bg => "bg:#202020",
            Self::Mode => "mode:dark",
            Self::Locale => "locale:ar",
            Self::Dir => "dir:rtl",
            Self::SafeArea => "safe_area:47,0,34,0",
            Self::Tags => "tags:[stateful]",
            Self::Matrix => "matrix:themes",
            Self::Decorator => "decorator:frames::card",
            Self::Fixture => "fixture:seed_state",
            Self::Surface => "surface:360x240",
            Self::Animate => "animate",
            Self::Snapshot => "snapshot:both",
            Self::Args => "args:none",
            Self::Props => "props:(SelectProps<&'static str>)",
        }
    }
}

impl Options {
    fn parse(options: &[StyleProp], header: &str) -> (Self, Vec<String>) {
        let mut parsed = Options {
            implicit_args: true,
            ..Options::default()
        };
        let mut errors = Vec::new();
        for (index, option) in options.iter().enumerate() {
            let key = option.key.as_str();
            if options[..index].iter().any(|earlier| earlier.key == key) {
                errors.push(format!("{header} sets `{key}` twice"));
                continue;
            }
            if let Err(message) = parsed.read(key, option.value.trim()) {
                errors.push(format!("{header} {message}"));
            }
        }
        (parsed, errors)
    }

    /// Reads one option into `self`, or says why it cannot be read.
    fn read(&mut self, key: &str, value: &str) -> Result<(), String> {
        let option = PreviewOption::parse(key)?;
        if value.is_empty() && option != PreviewOption::Animate {
            return Err(format!(
                "`{key}` needs a value, like `{}`",
                option.example()
            ));
        }
        let text = unquoted(value);
        match option {
            PreviewOption::Animate => {
                if !value.is_empty() {
                    return Err(
                        "`animate` is a flag: write it bare, beside `surface:WIDTHxHEIGHT`".into(),
                    );
                }
                self.animate = true;
            }
            PreviewOption::Layout => {
                self.layout = Some(match text {
                    "padded" => "Padded",
                    "centered" => "Centered",
                    "fullscreen" => "Fullscreen",
                    _ => {
                        return Err(format!(
                            "`layout:{text}` is not a layout: write padded, centered or fullscreen"
                        ));
                    }
                })
            }
            PreviewOption::Viewport => {
                let size = Viewport::parse(text).ok_or_else(|| {
                    format!("`viewport:{text}` is not a size: write it WIDTHxHEIGHT, like viewport:390x844")
                })?;
                self.viewport = Some((size.width as f32, size.height as f32));
            }
            PreviewOption::Bg => {
                if geometry_core::parse_hex(text).is_none() || !text.starts_with('#') {
                    return Err(format!(
                        "`bg:{text}` is not a color: write it in hex, like bg:#202020"
                    ));
                }
                self.bg = Some(hex_to_color_expr(text));
            }
            PreviewOption::Mode => self.mode = Some(text.to_string()),
            PreviewOption::Locale => {
                self.locale = Some(
                    LocaleTag::parse(text).map_err(|error| format!("`locale:{text}`: {error}"))?,
                )
            }
            PreviewOption::Dir => {
                self.dir = Some(match MatrixDirection::parse(text) {
                    Some(MatrixDirection::Ltr) => "Ltr",
                    Some(MatrixDirection::Rtl) => "Rtl",
                    None => {
                        return Err(format!("`dir:{text}` is not a direction: write ltr or rtl"));
                    }
                })
            }
            PreviewOption::SafeArea => {
                self.safe_area = Some(safe_area(text).ok_or_else(|| {
                    format!(
                        "`safe_area:{text}` is not a safe area: write the four edges TOP,RIGHT,BOTTOM,LEFT in logical px, none below zero, like safe_area:47,0,34,0"
                    )
                })?)
            }
            PreviewOption::Tags => {
                let tags = list(value);
                if tags.iter().any(String::is_empty) || tags.is_empty() {
                    return Err("`tags:` lists names, like tags:[stateful slow]".into());
                }
                self.tags = tags;
            }
            PreviewOption::Matrix => self.matrix = Some(Matrix::parse(value)?),
            PreviewOption::Decorator => self.decorator = Some(text.to_string()),
            PreviewOption::Fixture => self.fixture = Some(text.to_string()),
            PreviewOption::Snapshot => {
                self.snapshot = Some(match text {
                    "start" => "Start",
                    "end" => "End",
                    "both" => "Both",
                    _ => {
                        return Err(format!(
                            "`snapshot:{text}` is not a moment of a play: write start, end or both"
                        ));
                    }
                })
            }
            PreviewOption::Surface => {
                let size = text.split_once(['x', 'X']).and_then(|(w, h)| {
                    Some((w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?))
                });
                self.surface = Some(size.ok_or_else(|| {
                    format!("surface: expects WIDTHxHEIGHT, e.g. surface:360x240 (got {text})")
                })?);
            }
            PreviewOption::Props => {
                let written = value
                    .trim()
                    .strip_prefix('(')
                    .and_then(|inner| inner.strip_suffix(')'))
                    .unwrap_or(value)
                    .trim();
                if written.is_empty() {
                    return Err(
                        "`props:` names a type, like `props:(SelectProps<&'static str>)`".into(),
                    );
                }
                self.props = Some(written.to_string());
            }
            PreviewOption::Args => {
                if text != "none" {
                    return Err(format!(
                        "`args:{text}` is not an option: `args:none` keeps the root's literals fixed, and `args(name:default …)` declares args"
                    ));
                }
                self.implicit_args = false;
                self.args_written = true;
            }
        }
        Ok(())
    }

    /// These options over `base`'s, each one set here winning; tags add up, and a surface brings its own `animate`.
    fn over(&self, base: &Options) -> Options {
        let (surface, animate) = match self.surface {
            Some(surface) => (Some(surface), self.animate),
            None => (base.surface, base.animate || self.animate),
        };
        let mut tags = base.tags.clone();
        tags.extend(
            self.tags
                .iter()
                .filter(|tag| !base.tags.contains(tag))
                .cloned(),
        );
        Options {
            layout: self.layout.or(base.layout),
            viewport: self.viewport.or(base.viewport),
            bg: self.bg.clone().or_else(|| base.bg.clone()),
            mode: self.mode.clone().or_else(|| base.mode.clone()),
            locale: self.locale.clone().or_else(|| base.locale.clone()),
            dir: self.dir.or(base.dir),
            safe_area: self.safe_area.or(base.safe_area),
            tags,
            matrix: self.matrix.clone().or_else(|| base.matrix.clone()),
            decorator: self.decorator.clone().or_else(|| base.decorator.clone()),
            fixture: self.fixture.clone().or_else(|| base.fixture.clone()),
            snapshot: self.snapshot.or(base.snapshot),
            surface,
            animate,
            implicit_args: match self.args_written {
                true => self.implicit_args,
                false => base.implicit_args,
            },
            args_written: self.args_written || base.args_written,
            props: self.props.clone().or_else(|| base.props.clone()),
        }
    }

    /// What the options get wrong together.
    fn errors(&self, header: &str) -> Vec<String> {
        match self.animate && self.surface.is_none() {
            true => vec![format!(
                "{header} `animate` plays a surface's enter transition, so it goes with `surface:WIDTHxHEIGHT`"
            )],
            false => Vec::new(),
        }
    }

    /// Hands `push` each entry setter the options ask for.
    fn push_setters(&self, push: &mut impl FnMut(String)) {
        if let Some(layout) = self.layout {
            push(format!("layout(::telar::preview::Layout::{layout})"));
        }
        if let Some((width, height)) = self.viewport {
            push(format!("viewport({width:?}, {height:?})"));
        }
        if let Some(color) = &self.bg {
            push(format!("bg({color})"));
        }
        if let Some(mode) = &self.mode {
            push(format!("mode({mode:?})"));
        }
        if let Some(locale) = &self.locale {
            push(format!(
                "locale(const {{ &::telar::i18n::locale_tag!({:?}) }})",
                locale.to_string()
            ));
        }
        if let Some(dir) = self.dir {
            push(format!("dir(::telar::Direction::{dir})"));
        }
        if let Some([top, right, bottom, left]) = self.safe_area {
            push(format!(
                "safe_area(::telar::Insets::new({top:?}, {right:?}, {bottom:?}, {left:?}))"
            ));
        }
        if !self.tags.is_empty() {
            push(format!("tags(&{:?})", self.tags));
        }
        if let Some((width, height)) = self.surface {
            let surface = format!("::telar::preview::PreviewSurface::new({width:?}, {height:?})");
            push(match self.animate {
                true => format!("surface({surface}.animate())"),
                false => format!("surface({surface})"),
            });
        }
        if let Some(decorator) = &self.decorator {
            push(format!("decorator({decorator})"));
        }
        if let Some(matrix) = &self.matrix {
            push(format!("matrix({})", matrix.expr()));
        }
        if let Some(snapshot) = self.snapshot {
            push(format!(
                "snapshot(::telar::preview::SnapshotAt::{snapshot})"
            ));
        }
    }
}

/// The four edges `TOP,RIGHT,BOTTOM,LEFT` of a `safe_area:` value, each a finite number of logical px, none below zero.
fn safe_area(text: &str) -> Option<[f32; 4]> {
    let edges: Vec<f32> = text
        .split(',')
        .map(|edge| edge.trim().parse::<f32>().ok())
        .collect::<Option<_>>()?;
    let edges: [f32; 4] = edges.try_into().ok()?;
    edges
        .iter()
        .all(|edge| edge.is_finite() && *edge >= 0.0)
        .then_some(edges)
}

/// `value` without the quotes around it, if it is quoted.
fn unquoted(value: &str) -> &str {
    let value = value.trim();
    value
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(value)
}

/// The items of `[a b "c d"]` as written, or the one item of a value written bare.
fn items(value: &str) -> Vec<&str> {
    let value = value.trim();
    match value
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
    {
        Some(inner) => split_top_level(inner, char::is_whitespace, false),
        None => vec![value],
    }
}

/// [`items`], each unquoted.
fn list(value: &str) -> Vec<String> {
    items(value)
        .into_iter()
        .map(|item| unquoted(item).to_string())
        .collect()
}

impl Matrix {
    /// One grid, or several in brackets, `[(mode size) (mode variant tone)]`, each expanded on its own. See [`Grid::parse`].
    fn parse(value: &str) -> Result<Self, String> {
        let value = value.trim();
        let Some(inner) = value
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'))
        else {
            return Grid::parse(value).map(Matrix::One);
        };
        let grids = split_top_level(inner, char::is_whitespace, false)
            .into_iter()
            .map(Grid::parse)
            .collect::<Result<Vec<_>, _>>()?;
        match grids.is_empty() {
            true => Err("`matrix:[]` lists no grid: give it one or more, like matrix:[(mode size) (mode tone)]".into()),
            false => Ok(Matrix::Grids(grids)),
        }
    }

    /// Every axis the matrix varies, across its grids.
    fn axes(&self) -> Vec<&MatrixAxis> {
        match self {
            Matrix::One(grid) => grid.axes(),
            Matrix::Grids(grids) => grids.iter().flat_map(Grid::axes).collect(),
        }
    }

    fn expr(&self) -> String {
        match self {
            Matrix::One(grid) => grid.expr("Matrix"),
            Matrix::Grids(grids) => {
                let grids: Vec<String> = grids.iter().map(|grid| grid.expr("Grid")).collect();
                format!("::telar::preview::Matrix::Grids(&[{}])", grids.join(", "))
            }
        }
    }
}

impl Grid {
    /// `themes`, a matrix named in `[telar.previews.matrices]` or built in, or `(mode:[light dark] size:[12 16])`, its axes written out, the first outermost; an axis written alone, `(mode variant)`, takes every value it has.
    fn parse(value: &str) -> Result<Self, String> {
        let value = value.trim();
        let Some(inner) = value
            .strip_prefix('(')
            .and_then(|inner| inner.strip_suffix(')'))
        else {
            let name = unquoted(value);
            return match is_preview_name(name) {
                true => Ok(Grid::Named(name.to_string())),
                false => Err(format!(
                    "`matrix:{value}` is neither a matrix's name, like matrix:themes, nor its axes, like matrix:(mode:[light dark] size:[12 16])"
                )),
            };
        };
        let mut axes: Vec<MatrixAxis> = Vec::new();
        for token in split_top_level(inner, char::is_whitespace, false) {
            let parsed = match token.split_once(':') {
                _ if token.starts_with('(') => together(token)?,
                Some((name, values)) => axis(name, &items(values))?,
                None => every_value_axis(token)?,
            };
            let held: Vec<&str> = axes.iter().flat_map(MatrixAxis::names).collect();
            if let Some(twice) = parsed.names().into_iter().find(|name| held.contains(name)) {
                return Err(format!("`matrix:` varies `{twice}` twice"));
            }
            axes.push(parsed);
        }
        match axes.is_empty() {
            true => Err(
                "`matrix:()` varies nothing: give it an axis, like matrix:(mode:[light dark])"
                    .into(),
            ),
            false => Ok(Grid::Axes(axes)),
        }
    }

    /// Each axis the grid varies, those varying together one by one.
    fn axes(&self) -> Vec<&MatrixAxis> {
        match self {
            Grid::Named(_) => Vec::new(),
            Grid::Axes(axes) => axes
                .iter()
                .flat_map(|axis| match axis {
                    MatrixAxis::Together(together) => together.iter().collect(),
                    single => vec![single],
                })
                .collect(),
        }
    }

    /// The grid as the `kind` it is written as: a one-grid `Matrix`, or a `Grid` of a `Matrix::Grids`.
    fn expr(&self, kind: &str) -> String {
        match self {
            Grid::Named(name) => format!("::telar::preview::{kind}::Named({name:?})"),
            Grid::Axes(axes) => {
                let axes: Vec<String> = axes.iter().map(axis_expr).collect();
                format!("::telar::preview::{kind}::Axes(&[{}])", axes.join(", "))
            }
        }
    }
}

/// Axes written to vary together, `(dir locale):[(ltr en) (rtl ar)]`: each value a parenthesized list of one value for each axis, in the order the names list them, so a cell takes the first of each, the next the second of each.
fn together(token: &str) -> Result<MatrixAxis, String> {
    let written = token
        .strip_prefix('(')
        .and_then(|rest| rest.split_once(')'))
        .and_then(|(names, rest)| Some((names, rest.strip_prefix(':')?)));
    let Some((names, values)) = written else {
        return Err(format!(
            "`matrix:` axes `{token}` vary together only with their values, like (dir locale):[(ltr en) (rtl ar)]"
        ));
    };
    let names: Vec<&str> = names.split_whitespace().collect();
    let at = format!("`matrix:` axes `({})`", names.join(" "));
    if names.len() < 2 {
        return Err(format!(
            "{at} name fewer than two axes: axes vary together two or more at a time, like (dir locale):[(ltr en) (rtl ar)]"
        ));
    }
    if let Some(twice) = names
        .iter()
        .enumerate()
        .find_map(|(index, name)| names[..index].contains(name).then_some(name))
    {
        return Err(format!("{at} name `{twice}` twice"));
    }
    let tuples = items(values);
    if tuples.is_empty() {
        return Err(format!("{at} list no values"));
    }
    let mut columns: Vec<Vec<&str>> = vec![Vec::new(); names.len()];
    for (index, tuple) in tuples.iter().enumerate() {
        let parts = tuple
            .strip_prefix('(')
            .and_then(|inner| inner.strip_suffix(')'))
            .map(|inner| split_top_level(inner, char::is_whitespace, false))
            .filter(|parts| parts.len() == names.len())
            .ok_or_else(|| {
                format!(
                    "{at}: `{tuple}` is not one value for each of them in parentheses, like (rtl ar)"
                )
            })?;
        if tuples[..index].contains(tuple) {
            return Err(format!("{at} list `{tuple}` more than once"));
        }
        for (column, part) in columns.iter_mut().zip(parts) {
            column.push(part);
        }
    }
    let axes = names
        .iter()
        .zip(&columns)
        .map(|(name, column)| axis_values(name, column))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(MatrixAxis::Together(axes))
}

/// One axis of an inline matrix, read and checked. A viewport name is left for the package's `[telar.previews.viewports]` to resolve as the matrix expands, since a file transpiles knowing nothing of its package's manifest.
fn axis(name: &str, written: &[&str]) -> Result<MatrixAxis, String> {
    let read: Vec<&str> = match MATRIX_GLOBAL_AXES.contains(&name) {
        true => written.iter().map(|value| unquoted(value)).collect(),
        false => written.to_vec(),
    };
    if let Some(repeated) = read
        .iter()
        .enumerate()
        .find_map(|(index, value)| read[..index].contains(value).then_some(value))
    {
        return Err(format!(
            "`matrix:` axis `{name}` lists `{repeated}` more than once"
        ));
    }
    axis_values(name, written)
}

/// [`axis`] with its values read and checked one by one, which may repeat where it varies together with others.
fn axis_values(name: &str, written: &[&str]) -> Result<MatrixAxis, String> {
    let at = format!("`matrix:` axis `{name}`");
    let is_arg = !MATRIX_GLOBAL_AXES.contains(&name);
    // An arg's values are arg value text, where the quotes are what make `"Save"` text rather than the variant `Save`.
    let values: Vec<String> = written
        .iter()
        .map(|value| match is_arg {
            true => value.to_string(),
            false => unquoted(value).to_string(),
        })
        .collect();
    if values.is_empty() || values.iter().any(String::is_empty) {
        return Err(format!("{at} lists no values"));
    }
    let each = |read: fn(&str) -> bool, expected: &str| {
        values
            .iter()
            .map(|value| match read(value.as_str()) {
                true => Ok(value.clone()),
                false => Err(format!("{at}: `{value}` is not {expected}")),
            })
            .collect::<Result<Vec<String>, String>>()
    };
    Ok(match name {
        "mode" => MatrixAxis::Mode(values),
        "locale" => MatrixAxis::Locale(
            values
                .iter()
                .map(|value| LocaleTag::parse(value).map_err(|error| format!("{at}: {error}")))
                .collect::<Result<_, _>>()?,
        ),
        "dir" => MatrixAxis::Dir(
            values
                .iter()
                .map(|value| {
                    MatrixDirection::parse(value)
                        .ok_or_else(|| format!("{at}: `{value}` is not ltr or rtl"))
                })
                .collect::<Result<_, _>>()?,
        ),
        "viewport" => MatrixAxis::Viewport(each(
            |value| Viewport::parse(value).is_some() || is_preview_name(value),
            "a size like 390x844 nor a name in `[telar.previews.viewports]`",
        )?),
        "control_size" => {
            return Err(format!(
                "{at} no longer exists: a component takes its own `size` arg rather than inheriting one, so vary that, as `size:[small regular large]`"
            ));
        }
        _ if is_ident(name) => MatrixAxis::Arg {
            name: name.to_string(),
            values: each(
                is_arg_value_text,
                "an arg value: a bool, a number, a hex color, a word such as `small`, a variant name or text in quotes",
            )?,
        },
        _ => {
            return Err(format!(
                "{at} is neither one of {} nor an arg name",
                MATRIX_GLOBAL_AXES.join(", ")
            ));
        }
    })
}

/// An axis written without values, which takes every value it has: the registered modes, the catalog's locales, both directions, the package's viewports, or every value an arg's control picks among.
fn every_value_axis(name: &str) -> Result<MatrixAxis, String> {
    Ok(match name {
        "mode" => MatrixAxis::RegisteredModes,
        "locale" => MatrixAxis::CatalogLocales,
        "dir" => MatrixAxis::Dir(vec![MatrixDirection::Ltr, MatrixDirection::Rtl]),
        "viewport" => MatrixAxis::ProjectViewports,
        _ if is_ident(name) => MatrixAxis::ArgValues {
            name: name.to_string(),
        },
        _ => {
            return Err(format!(
                "`matrix:` axis `{name}` is neither one of {} nor an arg name",
                MATRIX_GLOBAL_AXES.join(", ")
            ));
        }
    })
}

/// Whether `text` is an arg value as a matrix writes one: `true`, `none`, `12`, `1.5`, `#ff8800`, a word such as `small`, a variant name such as `Primary`, or `"Save"`.
fn is_arg_value_text(text: &str) -> bool {
    match text {
        "true" | "false" | "none" => true,
        _ if text.starts_with('"') => text.len() > 1 && text.ends_with('"'),
        _ if text.starts_with('#') => geometry_core::parse_hex(text).is_some(),
        _ if text.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+') => {
            is_arg_number(text)
        }
        _ => is_ident(text),
    }
}

fn axis_expr(axis: &MatrixAxis) -> String {
    let path = "::telar::preview::Axis";
    match axis {
        MatrixAxis::Mode(modes) => format!("{path}::Mode(&{modes:?})"),
        MatrixAxis::RegisteredModes => format!("{path}::RegisteredModes"),
        MatrixAxis::CatalogLocales => format!("{path}::CatalogLocales"),
        MatrixAxis::ProjectViewports => format!("{path}::ProjectViewports"),
        MatrixAxis::ArgValues { name } => format!("{path}::ArgValues({name:?})"),
        MatrixAxis::Locale(locales) => {
            let locales: Vec<String> = locales
                .iter()
                .map(|locale| format!("::telar::i18n::locale_tag!({:?})", locale.to_string()))
                .collect();
            format!("{path}::Locale(const {{ &[{}] }})", locales.join(", "))
        }
        MatrixAxis::Dir(directions) => {
            let directions: Vec<&str> = directions
                .iter()
                .map(|direction| match direction {
                    MatrixDirection::Ltr => "::telar::Direction::Ltr",
                    MatrixDirection::Rtl => "::telar::Direction::Rtl",
                })
                .collect();
            format!("{path}::Dir(&[{}])", directions.join(", "))
        }
        MatrixAxis::Viewport(viewports) => format!("{path}::Viewport(&{viewports:?})"),
        MatrixAxis::Arg { name, values } => format!("{path}::Arg({name:?}, &{values:?})"),
        MatrixAxis::Together(axes) => {
            let axes: Vec<String> = axes.iter().map(axis_expr).collect();
            format!("{path}::Together(&[{}])", axes.join(", "))
        }
    }
}

#[cfg(test)]
#[path = "preview.test.rs"]
mod tests;

const CONTROLS: &str = "the controls are `range(min, max)`, `step(step)`, `slider`, `multiline` and `read_only`, and the first four chain: `range(0, 1).step(0.01).slider`";

/// What each `controls(…)` declaration gets wrong: a name that is no arg of the preview, or a refinement outside the vocabulary of `#[props(control = …)]`.
fn control_errors(
    header: &str,
    controls: &[ControlDecl],
    explicit: &[String],
    implicit: &[&Attr],
) -> Vec<String> {
    controls
        .iter()
        .filter_map(|control| {
            let name = &control.name;
            if !explicit.contains(name) && !implicit.iter().any(|attr| &attr.key == name) {
                return Some(format!(
                    "{header} `controls(…)` refines `{name}`, which is no arg of this preview: declare it in `signals(…)` or `args(…)`, or write it as a literal attribute of the root component"
                ));
            }
            refinement_fn(&control.refinement)
                .err()
                .map(|message| format!("{header} `controls(…)` `{name}:` {message}"))
        })
        .collect()
}

/// The `fn(ControlKind) -> ControlKind` a refinement written as `range(0, 1).step(0.01)` stands for.
fn refinement_fn(refinement: &str) -> Result<String, String> {
    let expr: syn::Expr = syn::parse_str(refinement).map_err(|_| CONTROLS.to_string())?;
    if let syn::Expr::Path(path) = &expr
        && path.path.is_ident("read_only")
    {
        return Ok("|_| ::telar::preview::ControlKind::ReadOnly".to_string());
    }
    let mut calls = Vec::new();
    refinement_chain(&expr, &mut calls)?;
    Ok(format!("|control| control{}", calls.concat()))
}

fn refinement_chain(expr: &syn::Expr, out: &mut Vec<String>) -> Result<(), String> {
    match expr {
        syn::Expr::MethodCall(call) => {
            refinement_chain(&call.receiver, out)?;
            out.push(refinement_call(&call.method.to_string(), Some(&call.args))?);
        }
        syn::Expr::Call(call) => {
            let syn::Expr::Path(path) = call.func.as_ref() else {
                return Err(CONTROLS.to_string());
            };
            let name = path.path.get_ident().ok_or_else(|| CONTROLS.to_string())?;
            out.push(refinement_call(&name.to_string(), Some(&call.args))?);
        }
        syn::Expr::Path(path) => {
            let name = path.path.get_ident().ok_or_else(|| CONTROLS.to_string())?;
            out.push(refinement_call(&name.to_string(), None)?);
        }
        syn::Expr::Field(field) => {
            let syn::Member::Named(name) = &field.member else {
                return Err(CONTROLS.to_string());
            };
            refinement_chain(&field.base, out)?;
            out.push(refinement_call(&name.to_string(), None)?);
        }
        _ => return Err(CONTROLS.to_string()),
    }
    Ok(())
}

fn refinement_call(
    name: &str,
    args: Option<&syn::punctuated::Punctuated<syn::Expr, syn::Token![,]>>,
) -> Result<String, String> {
    let numbers = |count: usize| -> Result<Vec<f64>, String> {
        let args = args.filter(|args| args.len() == count).ok_or_else(|| {
            format!(
                "`{name}` takes {count} number{}",
                if count == 1 { "" } else { "s" }
            )
        })?;
        args.iter().map(refinement_number).collect()
    };
    match name {
        "range" => {
            let bounds = numbers(2)?;
            match bounds[0] <= bounds[1] {
                true => Ok(format!(".range({:?}f64, {:?}f64)", bounds[0], bounds[1])),
                false => Err("a range's min is above its max".to_string()),
            }
        }
        "step" => {
            let step = numbers(1)?[0];
            match step > 0.0 {
                true => Ok(format!(".step({step:?}f64)")),
                false => Err("a step is above zero".to_string()),
            }
        }
        "slider" if args.is_none_or(|args| args.is_empty()) => Ok(".slider()".to_string()),
        "slider" => Err("`slider` takes nothing".to_string()),
        "multiline" if args.is_none_or(|args| args.is_empty()) => Ok(".multiline()".to_string()),
        "multiline" => Err("`multiline` takes nothing".to_string()),
        "read_only" => Err("`read_only` replaces the control, so it stands alone".to_string()),
        _ => Err(format!("unknown control `{name}`: {CONTROLS}")),
    }
}

fn refinement_number(expr: &syn::Expr) -> Result<f64, String> {
    let (negative, expr) = match expr {
        syn::Expr::Unary(unary) if matches!(unary.op, syn::UnOp::Neg(_)) => {
            (true, unary.expr.as_ref())
        }
        other => (false, other),
    };
    let value = match expr {
        syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Int(int),
            ..
        }) => int.base10_parse::<f64>().ok(),
        syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Float(float),
            ..
        }) => float.base10_parse::<f64>().ok(),
        _ => None,
    }
    .ok_or_else(|| "takes numbers written out, as `range(0, 1)`".to_string())?;
    Ok(if negative { -value } else { value })
}
