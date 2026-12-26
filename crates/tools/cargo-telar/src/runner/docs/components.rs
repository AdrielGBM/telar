//! The components a package can call, read from the Rust each source is.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use syn::ext::IdentExt;
use syn::{Fields, FnArg, Item, Pat, Type, UseTree, Visibility};
use telar_project::props::{
    Doc, PropDeclaration, argument_of, draws_on_a_layer, expr_text, type_text,
};
use telar_project::{BuildFlavor, CargoManifest, ResolvedFeatures, TelarManifest};
use telar_transpiler::PackageOptions;

/// The prop a call hands its bare children through.
const BARE_CHILDREN: &str = "children";

/// A component as a call sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct ComponentDoc {
    pub(super) name: String,
    /// The path a `use` in `[logic]` names it by. A crate in the package's `prelude` needs none.
    pub(super) path: String,
    pub(super) doc: String,
    /// Whether it draws on a layer of its own, so a call places nothing.
    pub(super) layer: bool,
    pub(super) props: Vec<PropDoc>,
    /// What a call nests under it.
    pub(super) slots: Vec<SlotDoc>,
    /// The parts a call hands a class to, as `<part>_style:@class`.
    pub(super) parts: Vec<PartDoc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct PropDoc {
    pub(super) name: String,
    pub(super) takes: String,
    pub(super) required: bool,
    /// The default as it is written, or `None` for a required prop and for one whose default is its type's.
    pub(super) default: Option<String>,
    /// The props it cannot be written with.
    pub(super) excludes: Vec<String>,
    pub(super) doc: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct SlotDoc {
    /// `None` for the bare children, or the name a child writes in `slot:"…"`.
    pub(super) slot: Option<String>,
    /// What a child is built from, named with `with:`, for one built once for each value.
    pub(super) with: Option<String>,
    pub(super) doc: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct PartDoc {
    pub(super) name: String,
    pub(super) doc: String,
}

#[derive(Default)]
pub(super) struct Found {
    pub(super) components: Vec<ComponentDoc>,
    /// Why something the project has could not be described.
    pub(super) problems: Vec<String>,
}

/// Every component of the package at `package_dir`, then what each crate of its `prelude` and of its `[telar.previews] include` exports.
pub(super) fn components_of(package_dir: &Path) -> Found {
    let mut found = Found::default();
    read_package(package_dir, Reader::Itself, &mut found);
    let root = telar_project::find_workspace_root(package_dir)
        .unwrap_or_else(|| package_dir.to_path_buf());
    let crates = crates_named_by(package_dir, &mut found);
    read_crates(&root, crates, &mut found);
    found
}

/// Every component of each package of the workspace at `root` that writes `.rsx`, then what the other crates they name export, each once however many of them name it.
pub(super) fn components_of_workspace(root: &Path) -> Found {
    let mut found = Found::default();
    let mut members = Vec::new();
    let mut crates = Vec::new();
    for member in telar_project::workspace_member_dirs(root) {
        if telar_project::find_rsx_files(&member.join("src")).is_empty() {
            continue;
        }
        let Some(name) = CargoManifest::read(&member)
            .and_then(|manifest| Some(manifest.package_name()?.replace('-', "_")))
        else {
            continue;
        };
        read_package(&member, Reader::Workspace(&name), &mut found);
        crates.extend(crates_named_by(&member, &mut found));
        members.push(name);
    }
    crates.retain(|name| !members.contains(name));
    read_crates(root, crates, &mut found);
    found
}

/// The crates the package takes components from without a `use`, or shows the previews of.
fn crates_named_by(package_dir: &Path, found: &mut Found) -> Vec<String> {
    let telar = match TelarManifest::load(package_dir) {
        Ok(manifest) => manifest.telar,
        Err(error) => {
            found.problems.push(error.to_string());
            return Vec::new();
        }
    };
    let taken = telar.prelude().iter().map(|entry| entry.root_crate());
    let shown = telar.previews.include().iter();
    taken
        .chain(shown.map(|entry| entry.crate_name()))
        .map(str::to_string)
        .collect()
}

/// Adds what each of `crates` exports, once each.
fn read_crates(root: &Path, crates: Vec<String>, found: &mut Found) {
    if crates.is_empty() {
        return;
    }
    let Some(metadata) = telar_project::cargo_metadata(root, ResolvedFeatures::All) else {
        found.problems.push(
            "`cargo metadata` failed, so only the project's own components are described"
                .to_string(),
        );
        return;
    };
    let mut read = Vec::new();
    for name in crates {
        if read.contains(&name) {
            continue;
        }
        match crate_dir(&metadata, &name) {
            Some(dir) => read_package(&dir, Reader::Dependent(&name), found),
            None => found
                .problems
                .push(format!("`{name}` is not among the crates cargo resolves")),
        }
        read.push(name);
    }
}

fn crate_dir(metadata: &serde_json::Value, crate_name: &str) -> Option<PathBuf> {
    metadata["packages"].as_array()?.iter().find(|package| {
        package["name"]
            .as_str()
            .is_some_and(|name| name.replace('-', "_") == crate_name)
    })?["manifest_path"]
        .as_str()
        .and_then(|manifest| Path::new(manifest).parent())
        .map(Path::to_path_buf)
}

/// Who a package's components are told to, which decides the ones there are and the path of each.
#[derive(Clone, Copy)]
enum Reader<'a> {
    /// The package itself, which reaches all it has.
    Itself,
    /// The workspace the crate of this name is in: all it has, each named as another package would, by the module it is in where the root does not export it.
    Workspace(&'a str),
    /// A package that depends on the crate of this name, which reaches what its root exports.
    Dependent(&'a str),
}

/// Adds the components of the package at `package_dir` that `reader` is told.
fn read_package(package_dir: &Path, reader: Reader<'_>, found: &mut Found) {
    let src_dir = package_dir.join("src");
    let telar = TelarManifest::load(package_dir)
        .map(|manifest| manifest.telar)
        .unwrap_or_default();
    let theme = telar_transpiler::resolve_theme_type(package_dir, &telar);
    let prelude = telar_project::resolve_prelude(package_dir).unwrap_or_default();
    let options = PackageOptions {
        src_dir: &src_dir,
        theme_type: theme.as_deref(),
        assets: None,
        prelude: &prelude,
        library: telar.library,
        flavor: BuildFlavor::Plain,
    };
    let mut sources = Sources::default();
    for path in telar_project::find_rsx_files(&src_dir) {
        if telar_project::is_preview_file(&path) || telar_project::is_module_root(&path) {
            continue;
        }
        let transpiled = std::fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| {
                telar_transpiler::transpile_buffer(&path, &text, &options)
                    .map_err(|error| error.to_string())
            });
        match transpiled {
            Ok(source) => sources.read(&path, &source.rust_code),
            Err(error) => found
                .problems
                .push(format!("{} is left out: {error}", path.display())),
        }
    }
    let mut rust =
        telar_project::collect_files_by_ext(&src_dir, &["rs"], &|name| !name.starts_with('.'));
    rust.retain(|path| !is_test(path) && !telar_project::is_generated_output(path));
    for path in rust {
        if let Ok(text) = std::fs::read_to_string(&path) {
            sources.read(&path, &text);
        }
    }
    let exports = Exports::of(&src_dir);
    let reaches =
        |function: &Function| exports.reach(&module_of(&function.path, &src_dir), &function.name);
    let shares_its_name = |function: &Function| {
        sources.functions.iter().any(|other| {
            other.name == function.name && other.path != function.path && reaches(other)
        })
    };
    let mut components: Vec<ComponentDoc> = sources
        .functions
        .iter()
        .filter_map(|function| {
            let props = function.props(&sources.structs)?;
            let (module, name) = (module_of(&function.path, &src_dir), &function.name);
            let exported = reaches(function);
            let path = match reader {
                Reader::Itself => path_in("crate", &module, name),
                Reader::Dependent(root) if exported => path_in(root, &[], name),
                Reader::Workspace(root) if exported && !shares_its_name(function) => {
                    path_in(root, &[], name)
                }
                Reader::Workspace(root) => path_in(root, &module, name),
                Reader::Dependent(_) => return None,
            };
            Some(props.component(function, path))
        })
        .collect();
    components.sort_by(|a, b| (&a.name, &a.path).cmp(&(&b.name, &b.path)));
    components.dedup_by(|a, b| a.path == b.path);
    found.components.extend(components);
}

fn is_test(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".test.rs"))
}

/// The module a source is, below the crate's root.
fn module_of(path: &Path, src_dir: &Path) -> Vec<String> {
    let relative = path
        .strip_prefix(src_dir)
        .unwrap_or(path)
        .with_extension("");
    let mut module: Vec<String> = relative
        .components()
        .filter_map(|part| part.as_os_str().to_str())
        .map(str::to_string)
        .collect();
    if module
        .last()
        .is_some_and(|last| matches!(last.as_str(), "mod" | "lib" | "main"))
    {
        module.pop();
    }
    module
}

fn path_in(root: &str, module: &[String], name: &str) -> String {
    let within = module.iter().map(String::as_str);
    let segments: Vec<&str> = [root].into_iter().chain(within).chain([name]).collect();
    segments.join("::")
}

/// What a crate's root lets another one name: the items it exports one by one, and the modules it opens whole.
#[derive(Default)]
struct Exports {
    names: Vec<String>,
    modules: Vec<Vec<String>>,
}

impl Exports {
    fn of(src_dir: &Path) -> Self {
        let mut exports = Self::default();
        let root = std::fs::read_to_string(src_dir.join("lib.rs")).unwrap_or_default();
        let items = syn::parse_file(&root)
            .map(|file| file.items)
            .unwrap_or_default();
        for item in &items {
            match item {
                Item::Use(used) if is_public(&used.vis) => exports.add(&used.tree, Vec::new()),
                Item::Mod(module) if is_public(&module.vis) => {
                    exports.modules.push(vec![module.ident.to_string()]);
                }
                Item::Fn(function) if is_public(&function.vis) => {
                    exports.names.push(function.sig.ident.to_string());
                }
                _ => {}
            }
        }
        exports
    }

    fn add(&mut self, tree: &UseTree, mut path: Vec<String>) {
        match tree {
            UseTree::Path(under) => {
                if under.ident != "crate" && under.ident != "self" {
                    path.push(under.ident.to_string());
                }
                self.add(&under.tree, path);
            }
            UseTree::Name(name) => self.names.push(name.ident.to_string()),
            UseTree::Rename(renamed) => self.names.push(renamed.ident.to_string()),
            UseTree::Glob(_) => self.modules.push(path),
            UseTree::Group(group) => {
                for item in &group.items {
                    self.add(item, path.clone());
                }
            }
        }
    }

    fn reach(&self, module: &[String], name: &str) -> bool {
        self.names.iter().any(|exported| exported == name)
            || self.modules.iter().any(|opened| module.starts_with(opened))
    }
}

fn is_public(visibility: &Visibility) -> bool {
    matches!(visibility, Visibility::Public(_))
}

/// The functions and the props structs of a package, before either is matched to the other.
#[derive(Default)]
struct Sources {
    functions: Vec<Function>,
    structs: BTreeMap<String, Declared>,
}

struct Function {
    path: PathBuf,
    name: String,
    doc: Doc,
    takes: Takes,
}

enum Takes {
    /// `fn card(props: CardProps)`.
    Struct(String),
    /// A `#[component]`, whose arguments are its props.
    Arguments(Declared),
}

#[derive(Clone)]
struct Declared {
    doc: Doc,
    layer: bool,
    props: Vec<(PropDoc, Type)>,
}

impl Sources {
    fn read(&mut self, path: &Path, source: &str) {
        let Ok(file) = syn::parse_file(source) else {
            return;
        };
        for item in &file.items {
            match item {
                Item::Struct(declared) if derives_props(&declared.attrs) => {
                    if let Fields::Named(fields) = &declared.fields {
                        let props = fields.named.iter().filter_map(|field| {
                            let name = field.ident.as_ref()?;
                            PropDeclaration::read(name, &field.ty, &field.attrs).ok()
                        });
                        self.structs.insert(
                            declared.ident.to_string(),
                            Declared::of(
                                Doc::of(&declared.attrs),
                                draws_on_a_layer(&declared.attrs).unwrap_or(false),
                                props,
                            ),
                        );
                    }
                }
                Item::Fn(function) if !matches!(function.vis, Visibility::Inherited) => {
                    let Some(takes) = Takes::of(function) else {
                        continue;
                    };
                    self.functions.push(Function {
                        path: path.to_path_buf(),
                        name: function.sig.ident.unraw().to_string(),
                        doc: Doc::of(&function.attrs),
                        takes,
                    });
                }
                _ => {}
            }
        }
    }
}

fn derives_props(attrs: &[syn::Attribute]) -> bool {
    attrs
        .iter()
        .filter(|attr| attr.path().is_ident("derive"))
        .any(|attr| {
            let mut derives = false;
            let _ = attr.parse_nested_meta(|meta| {
                derives |= last_is(&meta.path, "Props");
                Ok(())
            });
            derives
        })
}

fn last_is(path: &syn::Path, name: &str) -> bool {
    path.segments.last().is_some_and(|last| last.ident == name)
}

impl Takes {
    fn of(function: &syn::ItemFn) -> Option<Self> {
        let arguments = &function.sig.inputs;
        if function
            .attrs
            .iter()
            .any(|attr| last_is(attr.path(), "component"))
        {
            let props = arguments.iter().filter_map(|argument| match argument {
                FnArg::Typed(typed) => match typed.pat.as_ref() {
                    Pat::Ident(name) => {
                        PropDeclaration::read(&name.ident, &typed.ty, &typed.attrs).ok()
                    }
                    _ => None,
                },
                FnArg::Receiver(_) => None,
            });
            return Some(Self::Arguments(Declared::of(Doc::default(), false, props)));
        }
        let (Some(FnArg::Typed(only)), 1) = (arguments.first(), arguments.len()) else {
            return None;
        };
        let Type::Path(path) = only.ty.as_ref() else {
            return None;
        };
        Some(Self::Struct(path.path.segments.last()?.ident.to_string()))
    }
}

impl Function {
    fn props<'a>(&'a self, structs: &'a BTreeMap<String, Declared>) -> Option<&'a Declared> {
        match &self.takes {
            Takes::Struct(name) => structs.get(name),
            Takes::Arguments(declared) => Some(declared),
        }
    }

    /// What the function says of itself, a prop it links to named alone.
    fn told(&self) -> String {
        let doc = told(&self.doc);
        match &self.takes {
            Takes::Struct(name) => doc.replace(&format!("`{name}::"), "`"),
            Takes::Arguments(_) => doc,
        }
    }
}

impl Declared {
    fn of(doc: Doc, layer: bool, props: impl Iterator<Item = PropDeclaration>) -> Self {
        let props = props
            .map(|prop| {
                let described = PropDoc {
                    name: prop.name.unraw().to_string(),
                    takes: type_text(&prop.ty),
                    required: prop.is_required(),
                    default: prop.default.iter().flatten().map(expr_text).next(),
                    excludes: prop
                        .excludes
                        .iter()
                        .map(|name| name.unraw().to_string())
                        .collect(),
                    doc: told(&prop.doc),
                };
                (described, prop.ty)
            })
            .collect();
        Self { doc, layer, props }
    }

    fn component(&self, function: &Function, path: String) -> ComponentDoc {
        let mut component = ComponentDoc {
            name: function.name.clone(),
            path,
            doc: match function.told() {
                doc if doc.is_empty() => told(&self.doc),
                doc => doc,
            },
            layer: self.layer,
            props: Vec::new(),
            slots: Vec::new(),
            parts: Vec::new(),
        };
        for (prop, ty) in &self.props {
            let doc = prop.doc.clone();
            let template = argument_of(ty, "Template");
            let part = prop
                .name
                .strip_suffix("_style")
                .filter(|_| is_amendment(ty));
            if template.is_some() || is_children(ty) {
                component.slots.push(SlotDoc {
                    slot: (prop.name != BARE_CHILDREN).then(|| prop.name.clone()),
                    with: template.map(type_text),
                    doc,
                });
            } else if let Some(part) = part {
                component.parts.push(PartDoc {
                    name: part.to_string(),
                    doc,
                });
            } else {
                component.props.push(prop.clone());
            }
        }
        component
    }
}

/// A doc as words. A link to another item of its crate leads nowhere outside the crate's own reference, so only its label is left, a prop of its own named alone.
fn told(doc: &Doc) -> String {
    let text = doc.text();
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find("[`") {
        let (before, link) = rest.split_at(start);
        out.push_str(before);
        let Some(end) = link.find("`]") else {
            rest = link;
            break;
        };
        let (label, after) = link.split_at(end + 2);
        let target = after
            .strip_prefix('(')
            .and_then(|target| target.split_once(')'));
        let leads_out = target.is_some_and(|(target, _)| target.contains("://"));
        out.push_str(if leads_out { label } else { &label[1..=end] });
        rest = match target {
            Some((_, after)) if !leads_out => after,
            _ => after,
        };
    }
    (out + rest).replace("`Self::", "`")
}

fn is_children(ty: &Type) -> bool {
    matches!(ty, Type::Path(path) if last_is(&path.path, "Children"))
}

/// Whether a class can be handed to a prop of this type: a closure over the paint of a part.
fn is_amendment(ty: &Type) -> bool {
    argument_of(argument_of(ty, "Option").unwrap_or(ty), "Handler").is_some()
}

#[cfg(test)]
#[path = "components.test.rs"]
mod tests;
