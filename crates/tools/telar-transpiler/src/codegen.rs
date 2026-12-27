//! The codegen engine: turns a parsed [`RsxDocument`] into compilable Rust source, wiring the `[logic]`, `[style]`, `[view]`, and `[preview]` zones together with a per-line source map.

use syn::spanned::Spanned;
use telar_parser::RsxDocument;

use crate::declaration::{
    AttributeKind, FieldDeclaration, StructBody, StructDeclaration, WrittenAttribute, line_of,
    start_of_line, struct_declaration,
};
use crate::error::TranspileError;
use crate::lexer::{
    bracket_delta_and_last_byte, code_bytes, contains_ident, on_one_line, statement_end,
};
use crate::logic::{logic_bindings, with_kept_signals};
use crate::rust::Fallback;
use crate::source_map::{ExprSpan, ShadowBinding};
use crate::style::{class_errors, component_scope};
use crate::style_import::ResolvedImports;
use crate::tag_errors::{MARKUP_TRAITS, glob_import};
use crate::theme_access::ThemeAccess;
use crate::view::ViewGen;
use telar_parser::StyleClass;
use telar_project::naming::{to_pascal_case, to_snake_case};
use telar_project::{AssetContext, PreludeEntry};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemKind {
    Use,
    Macro,
    Other,
}

/// A top-level `[logic]` item lifted out of the component function to module level: lines `start..end`, its attributes and the comments directly above it included.
struct HoistedItem {
    start: usize,
    end: usize,
    kind: ItemKind,
}

/// The kind of item `line` declares, or `None` for a statement. Only column 0 is asked, so an item nested in a `fn` or a block stays where its author put it.
fn item_kind(line: &str) -> Option<ItemKind> {
    let line = after_attributes(line);
    if line.starts_with("macro_rules!") {
        return Some(ItemKind::Macro);
    }
    let mut rest = line;
    if let Some(after) = rest.strip_prefix("pub") {
        rest = match after.strip_prefix('(') {
            Some(scoped) => &scoped[scoped.find(')')? + 1..],
            None if after.starts_with(char::is_whitespace) => after,
            None => return None,
        };
    }
    let mut words = rest.split_whitespace().peekable();
    loop {
        let word = words.next()?;
        let head = word.split(['<', '(', '{', ':', ';']).next().unwrap_or("");
        match head {
            "use" => return Some(ItemKind::Use),
            "fn" | "const" | "static" | "struct" | "enum" | "impl" | "trait" | "type" | "mod"
            | "extern" => return Some(ItemKind::Other),
            "unsafe" | "async" => {}
            _ => return None,
        }
        let next = words.peek()?;
        if !["fn", "impl", "trait", "extern", "unsafe"]
            .iter()
            .any(|keyword| next.starts_with(keyword))
        {
            return None;
        }
    }
}

/// `line` past the attributes it opens with, empty where one of them goes on to the next line.
fn after_attributes(line: &str) -> &str {
    let mut rest = line;
    while rest.starts_with("#[") {
        let mut depth = 0;
        let closing = code_bytes(rest, 1).find(|&(_, byte)| {
            depth += i32::from(byte == b'[') - i32::from(byte == b']');
            depth == 0
        });
        let Some((at, _)) = closing else {
            return "";
        };
        rest = rest[at + 1..].trim_start();
    }
    rest
}

/// The names the logic zone's top-level items declare as values, which a sibling of the component fn sees as well as its body.
fn logic_item_names(logic: &str) -> Vec<String> {
    let lines: Vec<&str> = logic.lines().collect();
    let items: String = hoisted_items(logic)
        .iter()
        .flat_map(|item| &lines[item.start..item.end])
        .map(|line| format!("{line}\n"))
        .collect();
    crate::rust::item_value_names(&items)
}

/// Every top-level item of the logic zone, in source order. An item that never ends stays in the function rather than being guessed at, so a malformed one fails where it was written.
fn hoisted_items(logic: &str) -> Vec<HoistedItem> {
    let lines: Vec<&str> = logic.lines().collect();
    let mut items = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() || line.starts_with(char::is_whitespace) {
            i += 1;
            continue;
        }
        let mut head = i;
        while head < lines.len() && is_item_preamble(lines[head]) {
            head = attribute_end(&lines, head);
        }
        let Some(kind) = lines.get(head).and_then(|line| item_kind(line)) else {
            i = match head > i {
                true => head,
                false => statement_end(&lines, i),
            };
            continue;
        };
        let end = statement_end(&lines, head);
        let (_, last) = bracket_delta_and_last_byte(lines[end - 1]);
        if !matches!(last, Some(b';' | b'}')) {
            i = end;
            continue;
        }
        items.push(HoistedItem {
            start: i,
            end,
            kind,
        });
        i = end;
    }
    items
}

fn is_item_preamble(line: &str) -> bool {
    let rest = after_attributes(line);
    match line.starts_with("#[") {
        true => rest.is_empty() || rest.starts_with("//"),
        false => line.starts_with("//") && !line.starts_with("//!"),
    }
}

fn attribute_end(lines: &[&str], start: usize) -> usize {
    if !lines[start].starts_with("#[") {
        return start + 1;
    }
    let mut depth = 0;
    for (k, line) in lines.iter().enumerate().skip(start) {
        depth += bracket_delta_and_last_byte(line).0;
        if depth <= 0 {
            return k + 1;
        }
    }
    lines.len()
}

/// Writes `field` as the derive reads it: its doc, its attributes with an inline `= expr` made the `default` of its `#[props(…)]`, its name and its type. With `is_defaulted` a field that says nothing of its own may be left out.
fn write_field(
    lifted: &mut LiftedStruct,
    logic: &str,
    field: &FieldDeclaration,
    is_defaulted: bool,
) {
    let written = |attribute: &WrittenAttribute| format!("    {}", &logic[attribute.at.clone()]);
    let (docs, attributes): (Vec<_>, Vec<_>) = field
        .attributes
        .iter()
        .partition(|attribute| attribute.kind == AttributeKind::Doc);
    for doc in docs {
        lifted.injected(&written(doc), None);
    }
    let has_options = attributes
        .iter()
        .any(|attribute| matches!(attribute.kind, AttributeKind::Props { .. }));
    let field_line = line_of(logic, field.at);
    match &field.default {
        _ if has_options => {}
        Some(value) => lifted.line(
            &format!("    #[props(default = {value})]"),
            Some(field_line),
        ),
        None if is_defaulted => lifted.line("    #[props(default)]", None),
        None => {}
    }
    for attribute in attributes {
        // The derive reads one `#[props]` of a field, so a prop with both keeps one, which holds its default.
        let text = match (&attribute.kind, &field.default) {
            (
                AttributeKind::Props {
                    options,
                    has_default: false,
                },
                Some(value),
            ) => {
                let (opening, rest) = (attribute.at.start..*options, *options..attribute.at.end);
                format!("    {}default = {value}, {}", &logic[opening], &logic[rest])
            }
            _ => written(attribute),
        };
        lifted.injected(&text, Some(line_of(logic, attribute.at.start)));
    }
    lifted.line(
        &format!("    pub {}: {},", field.name, field.ty),
        Some(field_line),
    );
}

/// Input to a single transpilation: the parsed document plus the desired component function name (typically derived from the source file stem).
pub(crate) struct TranspileInput<'a> {
    pub document: &'a RsxDocument,
    /// The `.rsx` text the document was parsed from, which each preview's source is cut from.
    pub source: &'a str,
    pub component_name: &'a str,
    /// Concrete theme type path (e.g. `SandboxTheme`). When set, the generated view binds `theme` as a `telar::Theme<Type>` handle, which `$theme.field` reads.
    pub theme_type: Option<&'a str>,
    /// The package's baked asset artifact, which static `svg`/`image` paths (`src:"path"`) resolve against. `None` when no package anchors this transpile (e.g. some analyzer/test paths), in which case a static asset yields a `compile_error!`.
    pub assets: Option<&'a AssetContext>,
    /// The package's `[telar] prelude`: each entry is glob-imported between `telar`'s glob and the crate's own, so its items can be named as tags.
    pub prelude: &'a [PreludeEntry],
    /// Whether the package is a `[telar] library`, which cannot name the theme type of the application it is compiled into: `$theme.x` reads the shared `ThemeTokens` as `::telar::use_theme_tokens().x()`, and [`Self::theme_type`] is not consulted.
    pub library: bool,
    /// Emit signal declarations in the keyed form the dev host restores across a dylib swap. An argument rather than an ambient one: this was read from the environment, which made the generated code depend on who ran the process — the editor mirror, the golden snapshots and the build could each produce a different file from the same source and none of them was wrong to.
    pub hot_reload: bool,
    /// The `.rsx` file's path relative to its package root, `/`-separated, which each preview entry records as where it is written. `None` when no package anchors this transpile.
    pub rsx_path: Option<&'a str>,
    /// What the file's `[style]` imports resolved to, read from the package's other modules: see [`ResolvedImports::unresolvable`] for a transpile no package anchors.
    pub imports: &'a ResolvedImports,
}

/// The generated Rust source for one `.rsx` file.
#[derive(Debug)]
pub struct TranspiledSource {
    /// The generated Rust, ready to write to the `.rs` file.
    pub rust_code: String,
    /// The names of the file's `[preview]` sections, in source order.
    pub preview_names: Vec<String>,
    /// Per generated line (0-based), the 0-based `.rsx` line it originated from, or `None` for boilerplate and transpiler-injected lines. Lets the analyzer map rust-analyzer's diagnostics on the generated code back onto the `.rsx` source.
    pub source_map: Vec<Option<u32>>,
    /// Byte spans of verbatim `[view]` Rust expressions, mapping a `.rsx` source range to the generated Rust. The half of the map that makes a *column* mean something; persisted into the `.rs.map` beside [`Self::source_map`]. See [`ExprSpan`].
    pub expr_spans: Vec<ExprSpan>,
    /// The bindings the clone pass introduced that stand for source ones. See `ShadowBinding`.
    pub shadows: Vec<ShadowBinding>,
}

/// Parses `source` and generates Rust for `component_name`, resolving `[style]` colors through `theme_type` when provided so theme switching at runtime takes effect. `assets` is the package's baked artifact, against which static `svg`/`image` `src:"path"` references are resolved.
///
/// Against no `[telar] prelude`: a file that belongs to a package is transpiled through [`crate::transpile_buffer`], which reads everything the package declares.
///
/// **It takes no registry, and that is the point.** Every component takes the same two arguments, and the props builder answers the rest in the callee's own type, so a file transpiles knowing nothing but itself rather than after a scan of every `.rsx` in the workspace.
pub fn transpile_source(
    source: &str,
    component_name: &str,
    theme_type: Option<&str>,
    assets: Option<&AssetContext>,
) -> Result<TranspiledSource, TranspileError> {
    let document = telar_parser::parse(source)?;
    let imports = ResolvedImports::unresolvable(&document.style);
    transpile(TranspileInput {
        document: &document,
        source,
        component_name,
        theme_type,
        assets,
        prelude: &[],
        library: false,
        hot_reload: false,
        rsx_path: None,
        imports: &imports,
    })
}

/// Accumulates generated code together with a per-line origin map. Each completed line (terminated by `\n`) records the `.rsx` source line passed when its newline was appended, so callers tag a line by emitting its content and the closing newline with the same `src`.
#[derive(Default)]
pub(crate) struct Code {
    pub(crate) out: String,
    map: Vec<Option<u32>>,
}

impl Code {
    pub(crate) fn push(&mut self, text: &str, src: Option<u32>) {
        for ch in text.chars() {
            self.out.push(ch);
            if ch == '\n' {
                self.map.push(src);
            }
        }
    }
}

/// Binds the `theme` handle an application's `$theme` reads go through, or nothing when there is no theme type, as in a library, whose reads name no binding.
///
/// Inside the fn so multiple `include!`-ed files don't conflict at crate scope. `theme` is a handle, not a value: the read must happen inside the closure that asks, or it freezes at build time.
pub(crate) fn push_theme_binding(code: &mut Code, theme_type: Option<&str>) {
    let Some(theme_type) = theme_type else {
        return;
    };
    code.push("    #[allow(unused_imports)] use telar::use_theme;\n", None);
    code.push(
        &format!(
            "    #[allow(unused_variables)] let theme = telar::Theme::<{theme_type}>::default();\n"
        ),
        None,
    );
}

pub(crate) fn transpile(input: TranspileInput<'_>) -> Result<TranspiledSource, TranspileError> {
    let expanded = telar_parser::RsxDocument {
        view: telar_parser::ViewSection {
            nodes: crate::view::named::expand(
                &input.document.view.nodes,
                &input.document.named_views,
            )
            .map_err(TranspileError::Codegen)?,
        },
        named_views: Vec::new(),
        ..input.document.clone()
    };
    let doc = &expanded;
    let fn_name = to_snake_case(input.component_name);
    if fn_name.is_empty() {
        return Err(TranspileError::Codegen(
            "component name is empty or has no valid identifier characters".into(),
        ));
    }

    let props_type = to_pascal_case(&fn_name) + "Props";
    let props = struct_declaration(&doc.logic.source, "Props")
        .map(|declared| LiftedStruct::props(&doc.logic.source, &declared, &props_type));
    let context = struct_declaration(&doc.logic.source, "Context").map(|declared| {
        LiftedStruct::context(&doc.logic.source, &declared, &context_type_name(&fn_name))
    });
    // Ascending, because the line-number reconstruction below restores them one after another.
    let mut lifted: Vec<&LiftedFrom> = props
        .iter()
        .chain(&context)
        .map(|lifted| &lifted.from)
        .collect();
    lifted.sort_by_key(|from| from.first);
    // The body is emitted byte for byte and the lifted type comes back as an alias: renaming it in place would shift every column rustc reports for the line.
    let logic_lifted = without_lifted(&doc.logic.source, &lifted);
    let logic_source = if lifted.is_empty() {
        &doc.logic.source
    } else {
        &logic_lifted
    };

    let theme = ThemeAccess::for_library(input.library);
    let theme_type = match theme {
        ThemeAccess::Tokens => None,
        ThemeAccess::Handle => input.theme_type,
    };
    let imports = input.imports;
    let imported = imports.class_list();
    let classes: Vec<StyleClass> = doc.style.classes.iter().chain(&imported).cloned().collect();
    let style_module = is_style_module(doc, props.is_some());
    if doc.view.nodes.is_empty() && !style_module {
        return Err(TranspileError::Codegen(format!(
            "`{0}.rsx` has no `[view]`, so it would be a component that draws nothing: add a `[view]`, or, if this file holds only previews of a component written elsewhere, name it `{0}.preview.rsx`",
            input.component_name
        )));
    }
    let scope = component_scope(doc);

    let locals = logic_bindings(logic_source);
    let view_locals_bind_scheme = locals.iter().any(|name| name == "scheme");
    let items = logic_item_names(logic_source);
    let mut view_gen = ViewGen::new(&classes, input.assets)
        .with_source(input.source)
        .with_theme_access(theme)
        .with_locals(locals)
        .with_file_bindings(
            items
                .iter()
                .cloned()
                .chain(crate::view::view_let_names(&doc.view.nodes))
                .collect(),
        );
    let view_body = view_gen.generate_root(&doc.view.nodes);
    let scheme_line = scheme_binding(&view_body, view_locals_bind_scheme);

    let ret = "Result<Box<dyn LayoutItem>, LayoutError>";
    // One signature for every component removes the need for a registry describing each callee's arity: whatever a caller hands it, children included, is a prop.
    let (declared, named, bounds) = props
        .as_ref()
        .map(|props| (&*props.declared, &*props.named, &*props.bounds))
        .unwrap_or_default();
    let signature =
        format!("pub fn {fn_name}{declared}(props: {props_type}{named}) -> {ret} {bounds}{{\n");

    let logic_start0 = doc.logic.start_line.saturating_sub(1) as u32;
    let logic_line_src = |j: usize| -> u32 {
        let mut orig = j;
        for from in &lifted {
            if orig >= from.first {
                orig += from.lines_gone();
            }
        }
        logic_start0 + orig as u32
    };

    let mut code = Code::default();
    code.push(
        "// Generated by telar-transpiler — do not edit manually\n",
        None,
    );
    // Machine-emitted code nobody can edit, so clippy lints here reach no one who could act on them. Only clippy is suppressed; rustc diagnostics still map back onto the `.rsx`.
    code.push("#![allow(clippy::all)]\n", None);
    // The clone emitter cannot tell `&[T]` from an owned value, and cloning a reference is a no-op rustc warns about.
    code.push("#![allow(noop_method_call)]\n", None);
    code.push(&format!("{}\n", glob_import("telar")), None);
    code.push(&format!("{MARKUP_TRAITS}\n"), None);
    for entry in input.prelude {
        code.push(&format!("{}\n", glob_import(entry.path())), None);
    }
    // The crate root's own items, so a `[logic]` line can name `core::theme::SandboxTheme`. Deliberately not `use super::*` too, which would make a `.rsx` named after anything in the prelude ambiguous in its siblings.
    code.push(&format!("{}\n", glob_import("crate")), None);

    // `Props`, the `[style]` classes and each `[preview]` are siblings of the component fn, so an item left in its body would be out of their reach — and out of a test's.
    let hoisted = hoisted_items(logic_source);
    let hoisted_lines: Vec<usize> = hoisted
        .iter()
        .flat_map(|item| item.start..item.end)
        .collect();
    let signal_key = input.hot_reload.then_some(fn_name.as_str());
    let logic = with_kept_signals(logic_source.trim_end(), signal_key);
    let logic_lines: Vec<&str> = logic.lines().collect();
    let push_logic_line = |code: &mut Code, j: usize| {
        let src = Some(logic_line_src(j));
        code.push(logic_lines[j], src);
        code.push("\n", src);
    };
    for item in hoisted.iter().filter(|item| item.kind == ItemKind::Use) {
        for (j, line) in logic_lines
            .iter()
            .enumerate()
            .take(item.end)
            .skip(item.start)
        {
            // Only the line the `use` keyword opens takes the attribute; a `use foo::{` spanning lines would otherwise get one per continuation, inside the braced list.
            if item_kind(line) == Some(ItemKind::Use) {
                code.push("#[allow(unused_imports)] ", Some(logic_line_src(j)));
            }
            push_logic_line(&mut code, j);
        }
    }
    push_import_errors(&mut code, imports);
    code.push("\n", None);

    let push_items = |code: &mut Code| {
        for item in hoisted.iter().filter(|item| item.kind != ItemKind::Use) {
            // An item only a `[preview]` or a test names is dead in every other build.
            let lint = match item.kind {
                ItemKind::Macro => "#[allow(unused_macros)]\n",
                _ => "#[allow(dead_code)]\n",
            };
            code.push(lint, None);
            for j in item.start..item.end {
                push_logic_line(code, j);
            }
            code.push("\n", None);
        }
    };

    if style_module {
        push_items(&mut code);
        let mut j = 0;
        while j < logic_lines.len() {
            let line = logic_lines[j].trim_start();
            if hoisted_lines.contains(&j) || line.is_empty() || line.starts_with("//") {
                j += 1;
                continue;
            }
            code.push(
                "compile_error!(\"a `.rsx` with no `[view]` is a module of classes, with nothing to run a statement in: `[logic]` here holds items, such as `use` and `const`\");\n",
                Some(logic_line_src(j)),
            );
            j = statement_end(&logic_lines, j);
        }
        push_class_errors(&mut code, &doc.style.classes, &scope, theme);
        return Ok(TranspiledSource {
            rust_code: code.out,
            preview_names: Vec::new(),
            source_map: code.map,
            expr_spans: Vec::new(),
            shadows: Vec::new(),
        });
    }

    // At file scope, because a compound component's children name this type from other files.
    if let Some(context) = &context {
        context.push(&mut code, logic_start0);
    }

    // At file scope, so the type is reachable from the signature and from other crate files.
    match &props {
        Some(props) => props.push(&mut code, logic_start0),
        // A view declaring no props still gets an empty props type, so every call site can write `XProps::props().build()` unconditionally.
        None => code.push(
            &format!("#[derive(::telar::Props)]\npub struct {props_type} {{}}\n\n"),
            None,
        ),
    }

    if context.is_some() {
        code.push(
            &format!(
                "#[allow(unused_imports)] use {} as Context;\n\n",
                context_type_name(&fn_name)
            ),
            None,
        );
    }

    push_items(&mut code);

    if push_class_errors(&mut code, &doc.style.classes, &scope, theme) {
        code.push("\n", None);
    }

    // The component is called by its function, so the function carries the doc its props struct was given.
    for line in props.iter().flat_map(|props| &props.docs) {
        // A `Self::` link names a prop of the struct, and the function has no `Self`.
        code.push(&line.replace("Self::", &format!("{props_type}::")), None);
        code.push("\n", None);
    }
    code.push("#[allow(dead_code, unused_variables, unused_mut)]\n", None);
    code.push(&signature, None);
    // One owner per instance, so `provide` means "for my subtree": siblings sharing a parent scope would make the second a repeat that reads the first's value.
    code.push("    let __owner = telar::owner_scope();\n", None);
    push_theme_binding(&mut code, theme_type);
    if let Some(binding) = scheme_line {
        code.push(binding, None);
    }
    if !logic.is_empty() {
        let mut after_hoisted = false;
        for (j, line) in logic.lines().enumerate() {
            if hoisted_lines.contains(&j) {
                after_hoisted = true;
            } else if !line.is_empty() {
                after_hoisted = false;
                code.push(&format!("    {line}\n"), Some(logic_line_src(j)));
            } else if !after_hoisted {
                code.push("\n", Some(logic_line_src(j)));
            }
        }
        code.push("\n", None);
    }

    let view_prefix_len = code.out.len();
    let resolved = crate::view::resolve_source_map(&view_body);
    for (line, src) in &resolved.lines {
        code.push(line, *src);
        code.push("\n", *src);
    }
    let mut shadows: Vec<ShadowBinding> = resolved
        .shadows
        .iter()
        .map(|(rel, name)| ShadowBinding {
            gen_decl: (view_prefix_len + rel) as u32,
            name: name.clone(),
        })
        .collect();
    let mut expr_spans: Vec<ExprSpan> = resolved
        .expr_spans
        .iter()
        .map(|&(rel, rsx_start, len)| ExprSpan {
            rsx_start,
            len,
            gen_start: (view_prefix_len + rel) as u32,
        })
        .collect();
    if !code.out.ends_with('\n') {
        code.push("\n", None);
    }
    code.push("}\n", None);

    if !doc.previews.is_empty() || doc.previews_meta.is_some() {
        code.push("\n", None);
        code.push(crate::preview::OPEN, None);
        let mapped = crate::preview::emit_variants(
            &mut code,
            &crate::preview::Previews {
                document: doc,
                component: &fn_name,
                props_type: Some(&props_type),
                source: input.source,
                assets: input.assets,
                theme,
                theme_type,
                rsx_path: input.rsx_path,
                classes: &classes,
                bindings: &items,
            },
        );
        expr_spans.extend(mapped.expr_spans);
        shadows.extend(mapped.shadows);
        code.push(crate::preview::CLOSE, None);
    }

    expr_spans.retain(|span| span.is_verbatim(&code.out, input.source));
    Ok(TranspiledSource {
        rust_code: code.out,
        preview_names: doc.previews.iter().map(|p| p.name.clone()).collect(),
        source_map: code.map,
        expr_spans,
        shadows,
    })
}

/// A struct of `[logic]` lifted to file scope under the component's own name for it.
struct LiftedStruct {
    code: String,
    /// The line of `[logic]` each line of `code` came from, `None` for one the author did not write.
    origins: Vec<Option<usize>>,
    from: LiftedFrom,
    /// Its type parameters, as the component fn declares them.
    declared: String,
    /// Its type parameters, as the component fn names them.
    named: String,
    /// Its `where` clause, which the component fn repeats.
    bounds: String,
    /// The lines of its doc comment.
    docs: Vec<String>,
}

/// The lines of `[logic]` a lifted struct stood on.
struct LiftedFrom {
    first: usize,
    last: usize,
    /// The code after it on its last line, which stays, at its own column.
    rest: Option<String>,
}

impl LiftedFrom {
    fn of(logic: &str, declared: &StructDeclaration) -> Self {
        let (first, last) = declared.lines;
        let after = logic[declared.end..].lines().next().unwrap_or_default();
        let column = declared.end - logic[..declared.end].rfind('\n').map_or(0, |at| at + 1);
        let is_code = code_bytes(after, 0).any(|(_, byte)| !byte.is_ascii_whitespace());
        Self {
            first,
            last,
            rest: is_code.then(|| format!("{}{after}", " ".repeat(column))),
        }
    }

    fn lines_gone(&self) -> usize {
        self.last - self.first + usize::from(self.rest.is_none())
    }
}

impl LiftedStruct {
    /// The `Context` of a compound component, renamed and derived.
    ///
    /// A type declared inside the function body is not nameable from outside it, and a compound component's context exists precisely to be named by the children, which live in other files. The rename keeps two compound components in one crate from both exporting a type called `Context`.
    fn context(logic: &str, declared: &StructDeclaration, renamed: &str) -> Self {
        Self::derived(logic, declared, renamed, "Context")
    }

    /// The component's `Props`, renamed, with the inline defaults of its fields made attributes and the builder every call site writes derived.
    fn props(logic: &str, declared: &StructDeclaration, renamed: &str) -> Self {
        match &declared.body {
            StructBody::Named(body) => Self::props_with(logic, declared, renamed, body.start - 1),
            StructBody::Unit => Self::props_with(logic, declared, renamed, declared.end - 1),
            StructBody::Tuple => Self::derived(logic, declared, renamed, "Props"),
        }
    }

    fn new(logic: &str, declared: &StructDeclaration) -> Self {
        let generics = declared.generics.clone().map(|inside| &logic[inside]);
        let (params, names) = generics.map(type_parameters).unwrap_or_default();
        Self {
            code: String::new(),
            origins: Vec::new(),
            from: LiftedFrom::of(logic, declared),
            declared: params,
            named: names,
            bounds: declared
                .where_clause
                .clone()
                .map(|bounds| format!("{} ", &logic[bounds]))
                .unwrap_or_default(),
            docs: declared
                .attributes
                .iter()
                .filter(|attribute| attribute.kind == AttributeKind::Doc)
                .flat_map(|doc| logic[doc.at.clone()].lines().map(str::to_string))
                .collect(),
        }
    }

    /// The struct as written, under `renamed` and with `derive` above it.
    fn derived(logic: &str, declared: &StructDeclaration, renamed: &str, derive: &str) -> Self {
        let mut lifted = Self::new(logic, declared);
        let above = &logic[start_of_line(logic, declared.lines.0)..declared.name];
        let code = renamed_struct(above, logic, declared, renamed, declared.end);
        let derive_at = derive_line(logic, declared);
        for (line, text) in (declared.lines.0..).zip(code.lines()) {
            if line == derive_at {
                lifted.line(&format!("#[derive(::telar::{derive})]"), None);
            }
            lifted.line(text, Some(line));
        }
        lifted
    }

    /// The `Props` whose fields, if it has any, open at `opens`.
    fn props_with(logic: &str, declared: &StructDeclaration, renamed: &str, opens: usize) -> Self {
        let mut lifted = Self::new(logic, declared);
        let (start, end) = declared.lines;
        // A derived `Default` meant "every prop may be omitted", which `#[props(default)]` now says per field. Keeping it would demand a `Default` of every field type the builder does not need.
        let (above, is_defaulted) = without_derived_default(logic, declared);
        let header = renamed_struct(&above, logic, declared, renamed, opens);
        let derive_at = derive_line(logic, declared);
        for (at, line) in (start..).zip(header.lines()) {
            if at == derive_at {
                lifted.line("#[derive(::telar::Props)]", None);
            }
            if !line.trim().is_empty() {
                lifted.line(line.trim_end(), Some(at));
            }
        }
        // On a line of its own where the author put it on one, since what stands before it there may end in a comment.
        match logic[declared.name..opens].contains('\n') {
            true => lifted.line("{", None),
            false => lifted.code.insert_str(lifted.code.len() - 1, " {"),
        }
        for field in declared.fields(logic) {
            write_field(&mut lifted, logic, &field, is_defaulted);
        }
        lifted.line("}", Some(end));
        lifted
    }

    fn line(&mut self, text: &str, origin: Option<usize>) {
        self.code.push_str(text);
        self.code.push('\n');
        self.origins.push(origin);
    }

    fn injected(&mut self, text: &str, origin: Option<usize>) {
        for (offset, line) in text.lines().enumerate() {
            self.line(line, origin.map(|first| first + offset));
        }
    }

    fn push(&self, code: &mut Code, logic_start0: u32) {
        for (line, origin) in self.code.lines().zip(&self.origins) {
            let src = origin.map(|line| logic_start0 + line as u32);
            code.push(line, src);
            code.push("\n", src);
        }
        code.push("\n", None);
    }
}

/// The line of `declared` its derive goes above: below the author's doc comment, and above any `#[props(…)]` of its own, which the derive has to be in scope for.
fn derive_line(logic: &str, declared: &StructDeclaration) -> usize {
    let mut attributes = declared.attributes.iter();
    let first = attributes.find(|attribute| attribute.kind != AttributeKind::Doc);
    line_of(logic, first.map_or(declared.name, |it| it.at.start))
}

/// The declaration up to `until`, under the name `renamed`, with `above` for what is written before its name.
fn renamed_struct(
    above: &str,
    logic: &str,
    declared: &StructDeclaration,
    renamed: &str,
    until: usize,
) -> String {
    let after_name = logic[declared.name..]
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .map_or(logic.len(), |len| declared.name + len);
    format!("{above}{renamed}{}", &logic[after_name..until])
}

/// What is written before the name of `declared` with no `Default` among what it derives, each line where it was, and whether there was one.
fn without_derived_default(logic: &str, declared: &StructDeclaration) -> (String, bool) {
    let first = start_of_line(logic, declared.lines.0);
    let mut above = logic[first..declared.name].to_string();
    let mut is_defaulted = false;
    for attribute in declared.attributes.iter().rev() {
        let AttributeKind::Derive(traits) = &attribute.kind else {
            continue;
        };
        let kept: Vec<&str> = traits
            .iter()
            .map(String::as_str)
            .filter(|path| path.rsplit("::").next() != Some("Default"))
            .collect();
        if kept.len() == traits.len() {
            continue;
        }
        is_defaulted = true;
        let derive = match kept.is_empty() {
            true => String::new(),
            false => format!("#[derive({})]", kept.join(", ")),
        };
        let lines = logic[attribute.at.clone()].matches('\n').count();
        above.replace_range(
            attribute.at.start - first..attribute.at.end - first,
            &(derive + &"\n".repeat(lines)),
        );
    }
    (above, is_defaulted)
}

fn context_type_name(fn_name: &str) -> String {
    to_pascal_case(fn_name) + "Context"
}

/// `logic` without the structs lifted out of it, every other line untouched.
fn without_lifted(logic: &str, lifted: &[&LiftedFrom]) -> String {
    logic
        .lines()
        .enumerate()
        .filter_map(|(i, line)| {
            match lifted
                .iter()
                .find(|from| (from.first..=from.last).contains(&i))
            {
                Some(from) if i == from.last => from.rest.as_deref(),
                Some(_) => None,
                None => Some(line),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The type parameters written between the `<` and the `>` of `Props`, as the component fn takes them: `("<T: Clone + 'static>", "<T>")`. The bounds stay inline on the struct, which the fn repeats, so a call infers `T` from the props it sets; a default stays on the struct alone, where the builder starts at it, since a function takes none.
fn type_parameters(generics: &str) -> (String, String) {
    let written = format!("<{generics}>");
    let read = Fallback::forced(|| {
        let generics = syn::parse_str::<syn::Generics>(&written).ok()?;
        let parameter = |parameter: &syn::GenericParam| {
            let mut at = parameter.span().byte_range();
            let (name, default) = match parameter {
                syn::GenericParam::Type(ty) => {
                    (ty.ident.to_string(), ty.default.as_ref().map(|it| it.0))
                }
                syn::GenericParam::Const(value) => (
                    value.ident.to_string(),
                    value.default.as_ref().map(|it| it.0),
                ),
                syn::GenericParam::Lifetime(life) => (life.lifetime.to_string(), None),
            };
            if let Some(default) = default {
                at.end = default.span().byte_range().start;
            }
            (on_one_line(&written[at]), name)
        };
        let (declared, names): (Vec<String>, Vec<String>) =
            generics.params.iter().map(parameter).unzip();
        Some((
            format!("<{}>", declared.join(", ")),
            format!("<{}>", names.join(", ")),
        ))
    });
    read.unwrap_or_else(|| (written.clone(), written))
}

/// The module a `*.preview.rsx` compiles to: previews of a component written elsewhere, beside it, under the component's name.
///
/// Everything in it exists for its previews, so its `[logic]` — the `use` lines and the items its previews name, such as a `fixture:` or a `decorator:` — and its `[style]` sit inside the same `::telar::__previews!` as the previews. In a build without `telar/previews` the module is empty. A `[view]` is refused rather than compiled into a component nothing calls.
pub(crate) fn preview_file(input: TranspileInput<'_>) -> Result<TranspiledSource, TranspileError> {
    let doc = input.document;
    if !doc.view.nodes.is_empty() {
        return Err(TranspileError::Codegen(
            "a `.preview.rsx` holds previews of components written elsewhere, so it has no `[view]`: move the view to a `.rsx` of its own".into(),
        ));
    }
    let mut code = Code::default();
    code.push(
        "// Generated by telar-transpiler — do not edit manually\n",
        None,
    );
    let mut mapped = crate::preview::Mapped::default();
    if !doc.previews.is_empty() || doc.previews_meta.is_some() {
        let fn_name = to_snake_case(input.component_name);
        let theme = ThemeAccess::for_library(input.library);
        let theme_type = match theme {
            ThemeAccess::Tokens => None,
            ThemeAccess::Handle => input.theme_type,
        };
        code.push("#![allow(clippy::all)]\n", None);
        code.push("#![allow(noop_method_call)]\n", None);
        code.push(&format!("{}\n", glob_import("telar")), None);
        code.push(&format!("{MARKUP_TRAITS}\n"), None);
        for entry in input.prelude {
            code.push(&format!("{}\n", glob_import(entry.path())), None);
        }
        code.push(&format!("{}\n", glob_import("crate")), None);
        code.push("\n", None);
        code.push(crate::preview::OPEN, None);
        let logic_start0 = doc.logic.start_line.saturating_sub(1) as u32;
        for (j, line) in doc.logic.source.trim_end().lines().enumerate() {
            let src = Some(logic_start0 + j as u32);
            if line.starts_with("use ") {
                code.push("#[allow(unused_imports)] ", src);
            }
            code.push(line, src);
            code.push("\n", src);
        }
        push_import_errors(&mut code, input.imports);
        let imported = input.imports.class_list();
        let classes: Vec<StyleClass> = doc.style.classes.iter().chain(&imported).cloned().collect();
        push_class_errors(&mut code, &doc.style.classes, &component_scope(doc), theme);
        mapped = crate::preview::emit_variants(
            &mut code,
            &crate::preview::Previews {
                document: doc,
                component: &fn_name,
                props_type: None,
                source: input.source,
                assets: input.assets,
                theme,
                theme_type,
                rsx_path: input.rsx_path,
                classes: &classes,
                bindings: &crate::rust::item_value_names(&doc.logic.source),
            },
        );
        code.push(crate::preview::CLOSE, None);
    }
    let mut expr_spans = mapped.expr_spans;
    expr_spans.retain(|span| span.is_verbatim(&code.out, input.source));
    Ok(TranspiledSource {
        rust_code: code.out,
        preview_names: doc.previews.iter().map(|p| p.name.clone()).collect(),
        source_map: code.map,
        expr_spans,
        shadows: mapped.shadows,
    })
}

/// The file a directory's `mod.rsx` compiles to: the module itself, not a component in it.
///
/// `[logic]` lands at module level rather than inside a function, which is what gives a `//!` and a `#![…]` somewhere to live — a module is the one place in a `.rsx` where Rust items, not statements, are what belongs. A `[view]`, a `[preview]` or a class only this file could use is refused rather than ignored: a module is not callable, so markup here has no caller and silently dropping it would be the surprise. A `pub @class` is the one exception, since the modules under it `use` it.
///
/// The children of the directory are not known here — a file transpiles knowing nothing but itself — so the module ends with an `include!` of the file `cargo telar transpile` writes beside it.
pub fn transpile_module_root(
    source: &str,
    children_file: &str,
) -> Result<TranspiledSource, TranspileError> {
    module_root(&telar_parser::parse(source)?, children_file)
}

/// The same, for a caller that has already parsed.
pub(crate) fn module_root(
    doc: &telar_parser::RsxDocument,
    children_file: &str,
) -> Result<TranspiledSource, TranspileError> {
    if !doc.view.nodes.is_empty() {
        return Err(TranspileError::Codegen(
            "a `mod.rsx` is the directory's module, and a module is not callable: move the `[view]` to a `.rsx` of its own".into(),
        ));
    }
    if !doc.previews.is_empty() || doc.previews_meta.is_some() {
        return Err(TranspileError::Codegen(
            "a `mod.rsx` has no view, so a `[preview]` or `[previews]` here previews nothing: move it beside the component it renders".into(),
        ));
    }
    if let Some(class) = doc.style.classes.iter().find(|class| !class.public) {
        return Err(TranspileError::Codegen(format!(
            "`@{0}` is reached only by a view in this file, and a `mod.rsx` has none: write it `pub @{0}` for the modules that `use` it, or move it to the component's own `.rsx`",
            class.name
        )));
    }
    if !doc.style.imports.is_empty() {
        return Err(TranspileError::Codegen(
            "a `mod.rsx` has no view to name an imported class in: `use` it in the `.rsx` whose view does".into(),
        ));
    }

    let logic_start0 = doc.logic.start_line.saturating_sub(1) as u32;
    let lines: Vec<&str> = doc.logic.source.trim_end().lines().collect();
    // Everything the author wrote before their first item, which is where rustc requires an inner attribute to be. Emitted with telar's own, above the `use` lines below: a `//!` that landed after one is `E0753`, and it is the reason this mode exists at all.
    let inner_attrs = lines
        .iter()
        .take_while(|line| {
            let code = line.trim_start();
            code.is_empty() || code.starts_with("//!") || code.starts_with("#![")
        })
        .count();

    let mut code = Code::default();
    code.push(
        "// Generated by telar-transpiler — do not edit manually\n",
        None,
    );
    for (j, line) in lines.iter().take(inner_attrs).enumerate() {
        let src = Some(logic_start0 + j as u32);
        code.push(line, src);
        code.push("\n", src);
    }
    code.push("#![allow(clippy::all)]\n", None);
    // No prelude, unlike a component's file: this module hosts Rust the author wrote against their own imports, and a glob here makes a plain `use config::…` ambiguous with whatever the crate root happens to hold (`E0659`). A `mod.rsx` that wants telar's names asks for them.
    for (j, line) in lines.iter().enumerate().skip(inner_attrs) {
        let src = Some(logic_start0 + j as u32);
        code.push(line, src);
        code.push("\n", src);
    }
    push_class_errors(
        &mut code,
        &doc.style.classes,
        &component_scope(doc),
        ThemeAccess::Handle,
    );
    code.push(&format!("include!({children_file:?});\n"), None);

    Ok(TranspiledSource {
        rust_code: code.out,
        preview_names: Vec::new(),
        source_map: code.map,
        expr_spans: Vec::new(),
        shadows: Vec::new(),
    })
}

/// The binding behind `$scheme`, for a view that reads it and whose `[logic]` does not bind a `scheme` of its own. A declared `scheme` wins outright, so a component written before the built-in existed keeps meaning what it says.
pub(crate) fn scheme_binding(view_body: &str, shadowed: bool) -> Option<&'static str> {
    (!shadowed && contains_ident(view_body, "scheme"))
        .then_some("    #[allow(unused_variables)] let scheme = telar::ResolvedScheme;\n")
}

#[cfg(test)]
#[path = "codegen.test.rs"]
mod tests;

/// Whether `doc` is a module of classes for other `.rsx` to `use`, rather than a component: it declares classes, and no `[view]`, preview or props to call it with.
fn is_style_module(doc: &RsxDocument, has_props: bool) -> bool {
    doc.view.nodes.is_empty()
        && doc.previews.is_empty()
        && doc.previews_meta.is_none()
        && !has_props
        && !doc.style.classes.is_empty()
}

/// The errors each of `classes` earns where it is declared, on the class's own line; whether there were any.
fn push_class_errors(
    code: &mut Code,
    classes: &[StyleClass],
    scope: &[String],
    theme: ThemeAccess,
) -> bool {
    let mut any = false;
    for class in classes {
        let errors = class_errors(class, scope, theme);
        any |= !errors.is_empty();
        code.push(&errors, Some(class.line.saturating_sub(1) as u32));
    }
    any
}

fn push_import_errors(code: &mut Code, imports: &ResolvedImports) {
    for error in &imports.errors {
        code.push(
            &format!("compile_error!({:?});\n", error.message),
            Some(error.line.saturating_sub(1) as u32),
        );
    }
}
