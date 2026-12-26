//! File-discovery utilities: walking a source tree for `.rsx`/`.rs` files and deriving their output stems and mirrored `.rs` paths.

use std::collections::HashSet;
use std::fmt::Write;
use std::path::{Component, Path, PathBuf};

use crate::prelude::{is_keyword, is_plain_identifier};
use crate::rust_source::{self, Token};

/// Recursively collects files with any of `extensions` under `root`, descending into a subdirectory only when `keep_dir` returns true for its name. The result is sorted.
///
/// A `root` that names a file is that file, if it matches — so a caller taking paths from a command line does not need a second walk for the case where the user pointed at one thing.
pub fn collect_files_by_ext(
    root: &Path,
    extensions: &[&str],
    keep_dir: &dyn Fn(&str) -> bool,
) -> Vec<PathBuf> {
    fn matches(path: &Path, extensions: &[&str]) -> bool {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| extensions.contains(&ext))
    }
    fn walk(
        dir: &Path,
        extensions: &[&str],
        keep_dir: &dyn Fn(&str) -> bool,
        result: &mut Vec<PathBuf>,
    ) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let skip = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| !keep_dir(name));
                if !skip {
                    walk(&path, extensions, keep_dir, result);
                }
            } else if matches(&path, extensions) {
                result.push(path);
            }
        }
    }

    if root.is_file() {
        return match matches(root, extensions) {
            true => vec![root.to_path_buf()],
            false => Vec::new(),
        };
    }
    let mut result = Vec::new();
    walk(root, extensions, keep_dir, &mut result);
    result.sort();
    result
}

/// Every `.rsx` under `dir`, recursively.
pub fn find_rsx_files(dir: &Path) -> Vec<PathBuf> {
    collect_files_by_ext(dir, &["rsx"], &|_| true)
}

/// Every `.rsx` under a whole workspace, skipping what a build produced rather than a person: `target/` and any dot-directory (which is where the generated `.telar/` tree lives). [`find_rsx_files`] descends into everything, which is right for one crate's `src/` and ruinous one directory up — a workspace root holds a `target/` that dwarfs the sources, and this runs on every completion request.
pub fn find_rsx_files_in_tree(root: &Path) -> Vec<PathBuf> {
    collect_files_by_ext(root, &["rsx"], &|name| {
        name != "target" && !name.starts_with('.')
    })
}

/// The directory that baked `src:"..."` asset paths resolve against: `[telar] assets` in `telar.toml` (default `"assets"`), joined onto the package root — so assets live in one place (e.g. `./assets`) regardless of which `.rsx` references them, instead of being tied to each `.rsx`'s own directory.
pub fn assets_root(package_root: &Path) -> Result<PathBuf, crate::ManifestError> {
    Ok(crate::TelarManifest::load(package_root)?
        .telar
        .assets_root(package_root))
}

/// The directory under a flavor's generated directory holding one file per discovered subdirectory of `src/`.
pub const MODULE_TREE_DIR: &str = "__modules";

/// How far a discovered module reaches, the same for every module of one package's tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleVisibility {
    /// `pub mod`: an application's benches and integration tests reach its modules by path.
    Public,
    /// `pub(crate) mod`: a library's API is what its root re-exports, so where a file sits in `src/` never becomes a path its dependents can name.
    Crate,
}

impl ModuleVisibility {
    fn keyword(self) -> &'static str {
        match self {
            Self::Public => "pub",
            Self::Crate => "pub(crate)",
        }
    }
}

/// One file of a package's module tree: a site's declarations, a directory's children, or the children a `mod.rsx` includes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ModuleTreeFile {
    pub(crate) path: PathBuf,
    pub(crate) content: String,
}

/// Every file a package's placement sites `include!` or declare, for one flavor: derived from the source tree alone, written by `cargo telar transpile`, and compared by the macro, which writes nothing.
///
/// Each `#[path]` and `include!` in it is relative to the file holding it, which is how rustc and rust-analyzer resolve both — a module declared in an `include!`d file resolves against that file's directory, and so does a `#[path]` module's own children. So the tree stays valid wherever the package is unpacked, and the content is the same on every machine, which is what lets a published library be checked against the copy it ships.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModuleTree {
    files: Vec<ModuleTreeFile>,
    problems: Vec<String>,
}

impl ModuleTree {
    /// The tree every placement site under `src_dir` wires, declaring the `.rsx` output under `generated_dir`, with each site's declarations in `<site>/.telar/<site_file_name>` and every module at `visibility`.
    pub fn discover(
        src_dir: &Path,
        generated_dir: &Path,
        site_file_name: &str,
        visibility: ModuleVisibility,
    ) -> Self {
        let mut files = Vec::new();
        let mut problems = Vec::new();
        for site in placement_sites(src_dir) {
            let holder = site.join(SITE_DIR);
            let walk = discover_rust_modules(src_dir, &site, generated_dir, visibility);
            files.extend(walk.files);
            problems.extend(walk.problems);
            files.push(ModuleTreeFile {
                path: holder.join(site_file_name),
                content: walk.declarations,
            });
        }
        Self { files, problems }
    }

    /// What the tree cannot place, each said as the `compile_error!` it writes says it, so the CLI can report it before a build reaches the error.
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    /// Writes every file whose content differs, returning every path the tree holds for the caller's stale-output sweep.
    pub fn write(&self) -> std::io::Result<Vec<PathBuf>> {
        for file in &self.files {
            if let Some(parent) = file.path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            crate::write_if_changed_atomic(&file.path, &file.content)?;
        }
        Ok(self.files.iter().map(|file| file.path.clone()).collect())
    }

    /// The first file that is missing on disk or holds something else, which is a tree written before the source tree last changed.
    pub fn first_difference(&self) -> Option<&Path> {
        self.files
            .iter()
            .find(|file| {
                std::fs::read_to_string(&file.path).ok().as_deref() != Some(file.content.as_str())
            })
            .map(|file| file.path.as_path())
    }
}

/// Declares a module at `visibility` for every `.rsx` and every hand-written `.rs` module mirroring the `src_dir` tree, so a package needs no `mod` statements of its own. Returns the declarations for the site at `from_dir` and, for each discovered subdirectory, a generated file under the flavor's [`MODULE_TREE_DIR`] holding that directory's children. Skips the crate roots (`lib.rs`, `main.rs`), directories with no `.rs` under them (asset- or markup-only dirs), and any name the site declares itself. A directory that has its own `mod.rs` is declared but not descended into, so it stays hand-managed — the escape hatch for opting a subtree out of discovery. A directory beside a `foo.rs` or `foo.rsx` is that file's module and is not declared either; nothing can place a `.rsx` in it, so each one is reported rather than left out.
///
/// Every module — top-level file, subdirectory, and the children inside each generated file — is a *file-based* `#[path] mod` (the exact shape the `.rsx` build files use). It deliberately never emits an inline `mod dir { … }` block: rust-analyzer mis-resolves a `#[path]` attribute on a module nested inside an inline block produced by a proc macro, string-joining the inline module's name onto the child's path and failing to find it (E0583), while rustc joins those pieces with real path semantics. Routing every directory through a real generated file (`#[path = "…/core.rs"] pub mod core;`, its children flat inside that file) keeps the analyzer and the compiler in step.
///
/// **`from_dir` is where the macro was invoked, which is not always `src_dir`.** A module declares its own children, so `rsx_modules!()` in `app/editor/mod.rs` places the `.rsx` files of `app/editor` — declaring `pub mod app;` there instead would name an ancestor of the file doing the declaring, which is a cycle. The generated `.rs` a `.rsx` compiles to still mirrors the whole `src` tree, so the walk carries the prefix from `src_dir` even when it starts below it.
pub(crate) fn discover_rust_modules(
    src_dir: &Path,
    from_dir: &Path,
    generated_dir: &Path,
    visibility: ModuleVisibility,
) -> SiteWalk {
    let package_dir = src_dir.parent().unwrap_or(src_dir);
    let site = from_dir.strip_prefix(src_dir).unwrap_or(Path::new(""));
    let prefix = match crate::utf8_components(site) {
        Ok(names) => names.join("__"),
        Err(error) => {
            let message = not_utf8_message(package_dir, &src_dir.join(error.path));
            return SiteWalk {
                declarations: format!("compile_error!({message:?});\n"),
                files: Vec::new(),
                problems: vec![message],
            };
        }
    };
    let mut reserved = hand_written_modules(from_dir);
    if from_dir == src_dir {
        // `src/bin/` is cargo's: every file in it is a crate root of its own. Declared as a module here, each binary's `fn main` would be compiled into the library that declared it.
        reserved.insert("bin".to_owned());
    }
    let mut walk = TreeWalk {
        package_dir,
        modtree_dir: generated_dir.join(MODULE_TREE_DIR),
        generated_dir,
        visibility,
        files: Vec::new(),
        problems: Vec::new(),
    };
    let mut out = String::new();
    walk.emit_children(
        from_dir,
        &prefix,
        &from_dir.join(SITE_DIR),
        &reserved,
        &mut out,
    );
    SiteWalk {
        declarations: out,
        files: walk.files,
        problems: walk.problems,
    }
}

/// What [`discover_rust_modules`] produces for one site: its declarations, the module-tree files they point at, and what it could not place.
pub(crate) struct SiteWalk {
    pub(crate) declarations: String,
    pub(crate) files: Vec<ModuleTreeFile>,
    pub(crate) problems: Vec<String>,
}

/// What one walk over the source tree is writing into, and the files it has produced so far.
struct TreeWalk<'a> {
    /// What a path in a diagnostic is said relative to, so the tree reads the same wherever the package sits.
    package_dir: &'a Path,
    modtree_dir: PathBuf,
    generated_dir: &'a Path,
    visibility: ModuleVisibility,
    files: Vec<ModuleTreeFile>,
    problems: Vec<String>,
}

/// The module names the site's own file already declares, which the discovered tree leaves alone. Redeclaring one is `E0428`, and `mod menu;` written by hand next to a `pub mod menu;` written here would also be a visibility the author did not ask for.
///
/// Only the site's own file is read, and only the names at its top level: everything below is written into generated files, where nothing of the author's can collide. An inline `mod tests { … }` reserves its own name, not the names declared inside it, while a `mod` written in the braces of a macro invocation is an item of the module itself.
fn hand_written_modules(site_dir: &Path) -> HashSet<String> {
    ["lib.rs", "main.rs", "mod.rs"]
        .iter()
        .filter_map(|name| std::fs::read_to_string(site_dir.join(name)).ok())
        .flat_map(|source| declared_module_names(&source))
        .collect()
}

fn declared_module_names(source: &str) -> Vec<String> {
    let tokens = rust_source::tokens(source);
    let mut names = Vec::new();
    let mut macro_depth = 0;
    for (at, token) in tokens.iter().enumerate() {
        if token.is_punct('{')
            && token.depth == macro_depth
            && at > 0
            && tokens[at - 1].is_punct('!')
        {
            macro_depth += 1;
        } else if token.is_punct('}') && token.depth < macro_depth {
            macro_depth = token.depth;
        } else if token.is_word("mod")
            && token.depth == macro_depth
            && let Some(name) = tokens.get(at + 1).and_then(Token::ident)
        {
            names.push(name.to_owned());
        }
    }
    names
}

impl TreeWalk<'_> {
    /// Appends the `#[path] mod` declarations for the direct children of `dir` to `out`, the content of a file in `holder`. A subdirectory's own children go into a generated file under the module tree directory (named by the flattened module path, e.g. `core__widgets.rs`, so sibling directories never collide) that the emitted module then points at.
    fn emit_children(
        &mut self,
        dir: &Path,
        flat_prefix: &str,
        holder: &Path,
        hand_written: &HashSet<String>,
        out: &mut String,
    ) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                if holds_markup(&path) {
                    self.refuse(crate::NotUtf8Path { path }, out);
                }
                continue;
            };
            if file_name.starts_with('.') {
                continue;
            }
            if !hand_written.contains(stem_of(file_name))
                && let Some(message) = unusable_module_name(self.package_dir, &path, file_name)
            {
                self.report(message, out);
                continue;
            }
            let stem = stem_of(file_name);
            let module = module_of(file_name);
            let name = match names_preview_file(file_name) {
                true => module.as_str(),
                false => stem,
            };
            if !crate::naming::is_ident(name) {
                continue;
            }
            // A name the site declares itself keeps the author's declaration, visibility included; the diagnostics below still run, because a `mod.rs` sitting on unplaced `.rsx` is a problem whoever declared the module.
            let declared_here = !hand_written.contains(name);
            if path.is_dir() {
                let mod_rs = path.join("mod.rs");
                let flat = match flat_prefix.is_empty() {
                    true => name.to_string(),
                    false => format!("{flat_prefix}__{name}"),
                };
                if let Some(message) = doubled_directory_message(self.package_dir, &path, name) {
                    self.report(message, out);
                    continue;
                }
                if path.join(MODULE_ROOT_FILENAME).is_file() {
                    if declared_here {
                        self.module_root(&path, &flat, holder, out);
                    }
                } else if mod_rs.exists() {
                    // A `mod.rs` places its own `.rsx` children by invoking `rsx_modules!()`, the only place they can be declared from — an outside module cannot add items to one. Saying so beats a "cannot find" about a file that is plainly there.
                    if dir_has_rsx(&path) && !file_places_its_own(&mod_rs) {
                        let message = format!(
                            "{} holds `.rsx` files and a `mod.rs`, so only that file can place them: add `telar::rsx_modules!();` to it, or give the directory a `mod.rsx` and let telar own the module",
                            self.shown(&path)
                        );
                        self.report(message, out);
                    }
                    if declared_here {
                        self.declare(name, &mod_rs, holder, dir, out);
                    }
                } else if let Some(owner) = module_file_beside(&path) {
                    // The directory is the module of the file beside it, which declares what is in it; declaring it here as well would be a second module of one name.
                    let unplaced = unplaced_rsx(&path);
                    if !unplaced.is_empty() {
                        let message = self.orphans_message(&unplaced, &path, &owner);
                        self.report(message, out);
                    }
                    let markup_owner = owner.extension().is_some_and(|e| e == "rsx");
                    if dir_has_rust_file(&path) && (markup_owner || declared_here) {
                        let (owner, dir) = (self.shown(&owner), self.shown(&path));
                        let message = match markup_owner {
                            true => format!(
                                "{dir} holds Rust modules nothing declares: it is the directory of {owner}, and only a `mod.rsx` declares the modules beside it. Move {owner} to {dir}/mod.rsx"
                            ),
                            false => format!(
                                "{owner} keeps its modules in {dir}, where rustc looks only for a `mod {name};` written by hand beside it: declared from the module tree through a `#[path]`, its `mod` items are looked for beside it instead. Move it to {dir}/mod.rs, or write `mod {name};` in the crate root or `mod.rs` that places it"
                            ),
                        };
                        self.report(message, out);
                    }
                } else if declared_here && dir_has_rust_module(&path) {
                    let gen_file = self.modtree_dir.join(format!("{flat}.rs"));
                    let gen_holder = self.modtree_dir.clone();
                    let mut body = String::new();
                    self.emit_children(&path, &flat, &gen_holder, &HashSet::new(), &mut body);
                    self.declare(name, &gen_file, holder, dir, out);
                    self.files.push(ModuleTreeFile {
                        path: gen_file,
                        content: body,
                    });
                }
            } else if is_rust_module_file(&path) {
                if declared_here {
                    self.declare(name, &path, holder, dir, out);
                }
            } else if is_module_root(&path) {
                // Its own directory's module, declared by the parent and generated with the children included; as a sibling here it would be `pub mod mod;`.
            } else if let Some(message) = doubled_file_message(self.package_dir, &path, name) {
                self.report(message, out);
            } else if declared_here && path.extension().and_then(|e| e.to_str()) == Some("rsx") {
                // A `.rsx` is a module where the file sits, so `shared/components/card.rsx` is `crate::shared::components::card`. Flattening to the crate root meant two files could not share a basename.
                self.declare(
                    name,
                    &rsx_output(self.generated_dir, flat_prefix, stem),
                    holder,
                    dir,
                    out,
                );
            }
        }
    }

    /// Declares a directory whose `mod.rsx` makes it telar's, and produces the file that module's `include!` reads: its children, plus the hand-written `mod.rs` when the directory keeps one.
    ///
    /// The children cannot come from the transpiler — a `.rsx` is transpiled knowing nothing but itself — and they cannot be added from outside either, since a module takes items only from its own file. The generated module leaves an `include!` and this fills it.
    fn module_root(&mut self, dir: &Path, flat: &str, holder: &Path, out: &mut String) {
        let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
            return;
        };
        let module_file = rsx_output(self.generated_dir, flat, "mod");
        let children_file = module_file.with_file_name(MODULE_CHILDREN_FILENAME);
        let children_holder = children_file
            .parent()
            .unwrap_or(self.generated_dir)
            .to_path_buf();
        let mut body = String::new();
        self.emit_children(
            dir,
            flat,
            &children_holder,
            &hand_written_modules(dir),
            &mut body,
        );
        let mod_rs = dir.join("mod.rs");
        if mod_rs.is_file() {
            if file_places_its_own(&mod_rs) {
                let message = format!(
                    "{} has a `mod.rsx`, so telar places this directory: remove the `telar::rsx_modules!()` from its `mod.rs`",
                    self.shown(dir)
                );
                let _ = writeln!(body, "compile_error!({message:?});");
            }
            match leading_inner_attribute(&mod_rs) {
                Some(attr) => {
                    let message = format!(
                        "{} starts with `{attr}`, and an included file cannot carry an inner attribute: move it to the `[logic]` of this directory's `mod.rsx`",
                        self.shown(&mod_rs)
                    );
                    let _ = writeln!(body, "compile_error!({message:?});");
                }
                // `include!` rather than a `#[path] mod`, because the two files are one module: the `mod.rsx` holds what only a module's own file can hold, and this holds the Rust the author kept in `mod.rs`.
                None => match relative_path(&children_holder, &mod_rs) {
                    Ok(path) => {
                        let _ = writeln!(body, "include!({path:?});");
                    }
                    Err(error) => self.refuse(error, &mut body),
                },
            }
        }
        self.files.push(ModuleTreeFile {
            path: children_file,
            content: body,
        });
        self.declare(name, &module_file, holder, dir.parent().unwrap_or(dir), out);
    }

    /// Writes to `out` a module declaration of `dir`'s module pinned to `file` by a `#[path]` relative to `holder`, the directory of the file the declaration is written into, or reports why no `#[path]` can name `file`. `{:?}` renders the path as an escaped Rust string literal.
    ///
    /// A file named as its directory, `kbd/kbd.rsx`, is how a component keeps a directory of its own, since the component takes its file's name: the module named as the one holding it is the layout, not the slip clippy's `module_inception` looks for.
    fn declare(&mut self, name: &str, file: &Path, holder: &Path, dir: &Path, out: &mut String) {
        let path = match relative_path(holder, file) {
            Ok(path) => path,
            Err(error) => return self.refuse(error, out),
        };
        let inception = match dir.file_name().and_then(|n| n.to_str()) == Some(name) {
            true => "#[allow(clippy::module_inception)] ",
            false => "",
        };
        let _ = writeln!(
            out,
            "{inception}#[path = {path:?}] {} mod {name};",
            self.visibility.keyword()
        );
    }

    fn refuse(&mut self, error: crate::NotUtf8Path, out: &mut String) {
        let message = not_utf8_message(self.package_dir, &error.path);
        self.report(message, out);
    }

    /// Writes `message` where the build reads it, as a `compile_error!` in the file being produced, and keeps it for the CLI to report before any build does.
    fn report(&mut self, message: String, out: &mut String) {
        let _ = writeln!(out, "compile_error!({message:?});");
        self.problems.push(message);
    }

    /// Why the `.rsx` under a directory that is the module of the file beside it are never compiled, naming each one.
    ///
    /// Only a crate root, a `mod.rs` and a `mod.rsx` can place the markup beside them, because the placement macro reaches its declarations through an `include!` resolved against the file holding the call: in `keymap.rs` that is the directory `keymap.rs` sits in, which is its parent's, not `keymap/`. A proc macro cannot see which file it was written in under rust-analyzer, so it cannot tell `keymap.rs` from the crate root beside it.
    fn orphans_message(&self, unplaced: &[PathBuf], dir: &Path, owner: &Path) -> String {
        let files = unplaced
            .iter()
            .map(|path| self.shown(path))
            .collect::<Vec<_>>()
            .join(", ");
        let (dir, owner_shown) = (self.shown(dir), self.shown(owner));
        let fix = match owner.extension().and_then(|e| e.to_str()) {
            Some("rsx") => format!("move {owner_shown} to {dir}/mod.rsx"),
            _ => format!(
                "move {owner_shown} to {dir}/mod.rs and add `telar::rsx_modules!();` to it, or give {dir} a `mod.rsx`"
            ),
        };
        format!(
            "{files} cannot be placed: {dir} is the directory of {owner_shown}, and only a crate root, a `mod.rs` or a `mod.rsx` places the `.rsx` beside it. To place them, {fix}"
        )
    }

    /// `path` as a diagnostic names it: from the package root, `/`-separated, so the same tree is generated on every machine.
    fn shown(&self, path: &Path) -> String {
        shown_from(self.package_dir, path)
    }
}

fn shown_from(package_dir: &Path, path: &Path) -> String {
    crate::relative_slashed(path, package_dir).unwrap_or_else(|| path.display().to_string())
}

/// Why the tree cannot name `path`, said from the package root like every other diagnostic of the tree.
fn not_utf8_message(package_dir: &Path, path: &Path) -> String {
    let path = path.strip_prefix(package_dir).unwrap_or(path).to_path_buf();
    crate::NotUtf8Path { path }.to_string()
}

/// Whether `path` is a `.rsx` or a directory holding one, outside the dot-directories discovery never enters: a module the tree has to declare.
fn holds_markup(path: &Path) -> bool {
    let hidden = path
        .file_name()
        .is_some_and(|name| name.as_encoded_bytes().starts_with(b"."));
    !hidden && (path.extension().is_some_and(|e| e == "rsx") || path.is_dir() && dir_has_rsx(path))
}

/// Why the entry cannot be a module, when its name is no plain identifier: left out it would vanish without a word, and declared, rustc would only suggest `r#type`. `None` for what discovery skips by design: a `.rs` or a directory of them named with no identifier, which only a `#[path]` reaches, and a directory holding no module at all.
fn unusable_module_name(package_dir: &Path, path: &Path, file_name: &str) -> Option<String> {
    let (base, subject) = if path.is_dir() {
        if dir_has_rsx(path) {
            (
                file_name.to_owned(),
                "holds `.rsx` files, which are Rust modules placed inside it",
            )
        } else if is_keyword_in_every_edition(file_name) && dir_has_rust_file(path) {
            (file_name.to_owned(), "holds Rust modules placed inside it")
        } else {
            return None;
        }
    } else if path.extension().and_then(|e| e.to_str()) == Some("rsx") && !is_module_root(path) {
        (
            component_of(file_name).to_owned(),
            "is a `.rsx`, which is a Rust module",
        )
    } else if is_rust_module_file(path) && is_keyword_in_every_edition(stem_of(file_name)) {
        (stem_of(file_name).to_owned(), "is a Rust module")
    } else {
        return None;
    };
    // The previews of `box` are the module `box_preview`, so a keyword names them well.
    let is_module = is_plain_identifier(&base)
        || names_preview_file(file_name) && is_plain_identifier(&module_of(file_name));
    if is_module {
        return None;
    }
    let reason = match is_keyword(&base) {
        true => format!("`{base}` is a Rust keyword"),
        false => format!(
            "`{base}` is not an identifier: only ASCII letters, digits and `_` are allowed, and not first a digit"
        ),
    };
    let renamed = format!("{}{}", valid_name_for(&base), &file_name[base.len()..]);
    let shown = shown_from(package_dir, path);
    let target = match shown.rsplit_once('/') {
        Some((parent, _)) => format!("{parent}/{renamed}"),
        None => renamed,
    };
    Some(format!(
        "{shown} {subject}, so its name has to be an identifier: {reason}. Rename it to {target}"
    ))
}

/// `gen` is left out because a hand-written `gen.rs` is a legal module in a package on an edition before it was reserved.
fn is_keyword_in_every_edition(name: &str) -> bool {
    is_keyword(name) && name != "gen"
}

/// A `foo.rs` and a `foo.rsx` side by side are two modules named `foo`.
fn doubled_file_message(package_dir: &Path, path: &Path, name: &str) -> Option<String> {
    let is_markup = path.extension().is_some_and(|e| e == "rsx") && !is_preview_file(path);
    let rust = path.with_extension("rs");
    (is_markup && rust.is_file() && is_rust_module_file(&rust)).then(|| {
        format!(
            "{} and {} are both the module `{name}`: rename one of them",
            shown_from(package_dir, &rust),
            shown_from(package_dir, path)
        )
    })
}

/// A directory with its own `mod.rs` or `mod.rsx` beside a `foo.rs` or `foo.rsx` is the module `foo` twice.
fn doubled_directory_message(package_dir: &Path, path: &Path, name: &str) -> Option<String> {
    let owner = module_file_beside(path)?;
    let root = [MODULE_ROOT_FILENAME, "mod.rs"]
        .iter()
        .map(|file| path.join(file))
        .find(|file| file.is_file())?;
    let (owner, root) = (
        shown_from(package_dir, &owner),
        shown_from(package_dir, &root),
    );
    Some(format!(
        "{owner} and {root} are both the module `{name}`: keep one, or move {owner} to {root}"
    ))
}

/// What the build reports about the name of the `.rsx` at `rsx_path` and of the directories holding it, for an editor to show on that file without walking the package. Empty for a file outside `src/` or under a dot-directory, which discovery does not reach.
pub fn rsx_module_name_problems(rsx_path: &Path, package_dir: &Path) -> Vec<String> {
    let Ok(relative) = rsx_path.strip_prefix(package_dir.join("src")) else {
        return Vec::new();
    };
    if relative
        .iter()
        .any(|part| part.as_encoded_bytes().starts_with(b"."))
    {
        return Vec::new();
    }
    let names = match crate::utf8_components(relative) {
        Ok(names) => names,
        Err(error) => {
            let path = package_dir.join("src").join(error.path);
            return vec![not_utf8_message(package_dir, &path)];
        }
    };
    let mut problems = Vec::new();
    let mut dir = package_dir.join("src");
    for name in &names[..names.len().saturating_sub(1)] {
        dir.push(name);
        problems.extend(unusable_module_name(package_dir, &dir, name));
        problems.extend(doubled_directory_message(package_dir, &dir, name));
    }
    let Some(file_name) = names.last() else {
        return problems;
    };
    if let Some(problem) = unusable_module_name(package_dir, rsx_path, file_name) {
        problems.push(problem);
        return problems;
    }
    let module = module_of(file_name);
    problems.extend(doubled_file_message(package_dir, rsx_path, &module));
    problems.extend(doubled_directory_message(
        package_dir,
        &rsx_path.with_extension(""),
        &module,
    ));
    problems
}

/// `name` with every character an identifier cannot hold replaced by `_`, a leading digit prefixed with `_`, and a keyword suffixed with `_`.
fn valid_name_for(name: &str) -> String {
    let mut valid: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if valid.is_empty() || valid.starts_with(|c: char| c.is_ascii_digit()) {
        valid.insert(0, '_');
    }
    if valid == "_" || is_keyword(&valid) {
        valid.push('_');
    }
    valid
}

/// Deletes every `.rs` file under `output_dir` that `written` does not list — the leftovers of a renamed or deleted `.rsx`, a directory that lost its last hand-written `.rs`, or a dropped i18n catalog. Also deletes any `.rs.map` sidecar whose `.rs` is not in the written set. Only ever recurses through real subdirectories reached from `output_dir` itself (a symlink is skipped, not followed), so every path it can act on is provably inside the generated tree; it never removes a directory or a non-`.rs`/`.rs.map` file. Best-effort: a removal failure just leaves that orphan for next time.
pub fn prune_stale_generated(output_dir: &Path, written: &HashSet<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(output_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            prune_stale_generated(&path, written);
        } else if file_type.is_file() {
            let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if file_name.ends_with(".rs") && !file_name.ends_with(".rs.map") {
                if !written.contains(&path) {
                    let _ = std::fs::remove_file(&path);
                    let map_path = path.with_extension("rs.map");
                    let _ = std::fs::remove_file(&map_path);
                }
            } else if file_name.ends_with(".rs.map") {
                let rs_path = path.with_file_name(
                    file_name
                        .strip_suffix(".map")
                        .map(|s| s.to_string())
                        .unwrap_or_default(),
                );
                if !written.contains(&rs_path) {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
    }
}

/// `to` relative to `from_dir`, `/`-separated whatever the platform, as rustc reads a `#[path]` or an `include!` in a file in `from_dir`. Absolute only when the two share no root at all, which is two drives on Windows. Refused when a component it has to spell is not valid UTF-8.
pub(crate) fn relative_path(from_dir: &Path, to: &Path) -> Result<String, crate::NotUtf8Path> {
    let from: Vec<Component> = from_dir.components().collect();
    let target: Vec<Component> = to.components().collect();
    let common = from.iter().zip(&target).take_while(|(a, b)| a == b).count();
    if common == 0 && to.is_absolute() {
        return crate::relative::utf8_path(to).map(str::to_owned);
    }
    let shared: PathBuf = target[..common].iter().collect();
    let rest: PathBuf = target[common..].iter().collect();
    let names = crate::utf8_components(&rest).map_err(|error| crate::NotUtf8Path {
        path: shared.join(error.path),
    })?;
    Ok(std::iter::repeat_n("..", from.len() - common)
        .chain(names)
        .collect::<Vec<_>>()
        .join("/"))
}

/// A `.rs` file that is a declarable module: not a crate root, not a `mod.rs` (the latter is the module root of its own directory, not a sibling child), and named by an identifier.
///
/// A name that is no identifier, `badge.test.rs` or `badge.preview.rs`, is never one. A `*.test.rs` holds the `#[cfg(test)]` body of the module it sits beside, which declares it itself with `#[path]`. Declaring it here too would make it a *sibling* of that module rather than a child, so its `use super::*` would reach the parent directory and every private item it tests would read as inaccessible.
fn is_rust_module_file(path: &Path) -> bool {
    if path.extension().and_then(|e| e.to_str()) != Some("rs") {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let stem = name.trim_end_matches(".rs");
    !matches!(stem, "lib" | "main" | "mod") && crate::naming::is_ident(stem)
}

/// Whether a directory earns a module node: it holds a declarable `.rs`, a `mod.rs`, or a `.rsx` — a directory of nothing but markup is still a module once its `.rsx` files live where they sit.
fn dir_has_rust_module(dir: &Path) -> bool {
    collect_files_by_ext(dir, &["rs"], &|_| true)
        .iter()
        .any(|p| is_rust_module_file(p) || p.file_name().and_then(|n| n.to_str()) == Some("mod.rs"))
        || !collect_files_by_ext(dir, &["rsx"], &|_| true).is_empty()
}

/// The file whose module `dir` is, Rust 2018 style: `keymap.rs` or `keymap.rsx` beside `keymap/`.
fn module_file_beside(dir: &Path) -> Option<PathBuf> {
    let name = dir.file_name()?.to_str()?;
    let parent = dir.parent()?;
    let rust = parent.join(format!("{name}.rs"));
    let markup = parent.join(format!("{name}.rsx"));
    match (
        rust.is_file() && is_rust_module_file(&rust),
        markup.is_file(),
    ) {
        (true, _) => Some(rust),
        (false, true) => Some(markup),
        (false, false) => None,
    }
}

/// Every `.rsx` under `dir` that nothing places: all of them, except those under a directory that places its own, through a `mod.rsx` or a `mod.rs` invoking the macro.
fn unplaced_rsx(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    paths
        .into_iter()
        .filter(|path| {
            !path
                .file_name()
                .is_some_and(|n| n.as_encoded_bytes().starts_with(b"."))
        })
        .flat_map(|path| {
            if path.is_dir() {
                let places_itself = path.join(MODULE_ROOT_FILENAME).is_file()
                    || file_places_its_own(&path.join("mod.rs"));
                match places_itself {
                    true => Vec::new(),
                    false => unplaced_rsx(&path),
                }
            } else if path.extension().and_then(|e| e.to_str()) == Some("rsx") {
                vec![path]
            } else {
                Vec::new()
            }
        })
        .collect()
}

/// Whether any Rust module source sits under `dir`: a declarable `.rs` or a `mod.rs`.
fn dir_has_rust_file(dir: &Path) -> bool {
    collect_files_by_ext(dir, &["rs"], &|name| !name.starts_with('.'))
        .iter()
        .any(|p| is_rust_module_file(p) || p.file_name().and_then(|n| n.to_str()) == Some("mod.rs"))
}

/// Whether the file — a crate root or a `mod.rs` — invokes the macro that places its own directory.
fn file_places_its_own(file: &Path) -> bool {
    std::fs::read_to_string(file).is_ok_and(|src| places_its_own_rsx(&src))
}

/// Whether `source` invokes the placement macro, rather than naming it in prose or a string. It decides which directories are placement sites, and telar's own sandbox has files whose comments mention `app!`.
fn places_its_own_rsx(source: &str) -> bool {
    rust_source::tokens(source).windows(3).any(|call| {
        (call[0].is_word("rsx_modules") || call[0].is_word("app"))
            && call[1].is_punct('!')
            && ['(', '[', '{'].iter().any(|open| call[2].is_punct(*open))
    })
}

/// Whether any `.rsx` sits under `dir`, which is what makes a directory with no `mod.rs` worth declaring even when hand-written modules are the crate's own business.
fn dir_has_rsx(dir: &Path) -> bool {
    !collect_files_by_ext(dir, &["rsx"], &|_| true).is_empty()
}

/// Where the transpiler wrote a `.rsx`'s Rust. The generated tree mirrors the source tree, and `flat_prefix` is that same path with `__` between the segments, so the two agree by construction.
fn rsx_output(generated_dir: &Path, flat_prefix: &str, name: &str) -> PathBuf {
    let mut out = generated_dir.to_path_buf();
    for segment in flat_prefix.split("__").filter(|s| !s.is_empty()) {
        out.push(segment);
    }
    out.join(format!("{name}.rs"))
}

/// The name the component in `path` is generated under: its file stem. A preview file names the component it previews, so `checkbox.preview.rsx` is `checkbox`, and its previews get the ids and the entry table a `[preview]` in `checkbox.rsx` would.
///
/// A `.rsx` is a module where its file sits, so two files may share a basename — they are different modules, which is what a path-flattened name existed to work around. One function rather than each caller taking the stem itself: the editor and the golden harness both have to agree with the macro on this exactly, and they silently drifted apart when the flattening went.
pub fn component_name(path: &Path) -> Result<String, crate::NotUtf8Path> {
    Ok(component_of(utf8_file_name(path)?).to_owned())
}

/// The module the `.rsx` at `path` is declared as, where its file sits: its stem, or for a preview file, whose stem is no identifier, the component's name and `_preview`, so `checkbox.preview.rsx` is `checkbox_preview` beside `checkbox`.
pub fn module_name(path: &Path) -> Result<String, crate::NotUtf8Path> {
    Ok(module_of(utf8_file_name(path)?))
}

fn component_of(file_name: &str) -> &str {
    let stem = stem_of(file_name);
    match names_preview_file(file_name) {
        true => stem.strip_suffix(PREVIEW_STEM_SUFFIX).unwrap_or(stem),
        false => stem,
    }
}

fn module_of(file_name: &str) -> String {
    match names_preview_file(file_name) {
        true => format!("{}_preview", component_of(file_name)),
        false => stem_of(file_name).to_owned(),
    }
}

/// The last component of `path` as text; empty for a path that ends in none, such as `..`.
fn utf8_file_name(path: &Path) -> Result<&str, crate::NotUtf8Path> {
    let name = path.file_name().unwrap_or_default();
    name.to_str().ok_or_else(|| crate::NotUtf8Path {
        path: path.to_path_buf(),
    })
}

/// The file name without its last extension, as [`Path::file_stem`] answers for a name already known to be text.
fn stem_of(file_name: &str) -> &str {
    match file_name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => file_name,
    }
}

/// Derives the output `.rs` path (relative to the output root) for a `.rsx` file by mirroring its location under `src_dir`, so files in different directories never collide (e.g. `src/components/button.rsx` -> `components/button.rs`). Used for the transpiler's `.telar/build/` output. Returns `None` for files outside `src_dir`: those are never transpiled, so they have no place in the build tree — and flattening their absolute path would escape the output root entirely.
pub fn relative_output_path(path: &Path, src_dir: &Path) -> Option<PathBuf> {
    let rel = path.strip_prefix(src_dir).ok()?;
    if rel.as_os_str().is_empty() {
        return None;
    }
    Some(rel.with_extension("rs"))
}

/// The `.rsx` a generated `.rs` came from: `<crate>/.telar/<flavor>/<rel>.rs` → `<crate>/src/<rel>.rsx`, the inverse of [`relative_output_path`] and [`generated_dir`](crate::generated_dir) together.
///
/// Beside the forward mapping because it *is* the forward mapping read backwards, and because it was written twice: `cargo-telar` projects a rustc diagnostic onto the line an author wrote, and the language server classifies a go-to-definition target the same way. The second copy recognized only `build`, so a session whose last build was `cargo telar dev` — writing `build-hot` — had every jump into generated code land there instead of on the `.rsx`.
///
/// Component-based rather than string matching, so a Windows path with mixed separators still classifies.
pub fn source_for_generated(generated: &Path) -> Option<PathBuf> {
    let (package_root, rel) = split_at_generated_dir(generated)?;
    Some(package_root.join("src").join(rel.with_extension("rsx")))
}

/// Whether `path` is generated output rather than something a person wrote.
pub fn is_generated_output(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()) == Some("rs")
        && split_at_generated_dir(path).is_some()
}

/// Splits `<crate>/.telar/<flavor>/<rel>.rs` into its package root and the path under the flavor directory.
///
/// Every flavor, from [`BuildFlavor::DIR_NAMES`](crate::BuildFlavor::DIR_NAMES) — one added there is recognized here without being told. Read with each `..` taken back off the name before it: rustc names a module the way the `#[path]` that reached it was written, `src/.telar/../../.telar/build/__modules/../ui/home.rs`.
fn split_at_generated_dir(path: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut parts: Vec<Component> = Vec::new();
    for part in path.components() {
        match (part, parts.last()) {
            (Component::ParentDir, Some(Component::Normal(_))) => {
                parts.pop();
            }
            (Component::CurDir, _) => {}
            (part, _) => parts.push(part),
        }
    }
    let at = parts.windows(2).position(|pair| {
        pair[0].as_os_str() == ".telar"
            && crate::BuildFlavor::DIR_NAMES
                .iter()
                .any(|name| pair[1].as_os_str() == *name)
    })?;
    let rel: PathBuf = parts[at + 2..].iter().collect();
    if rel.as_os_str().is_empty() {
        return None;
    }
    Some((parts[..at].iter().collect(), rel))
}

/// The directory a placement site's generated declarations live in, inside the source directory that holds the invocation. Named like the package-level one, and already covered by the `.telar/` line every telar project has in its `.gitignore`.
pub const SITE_DIR: &str = ".telar";

/// What an invocation of the placement macro expands to, whichever module it was written in.
///
/// This is what tells the sites apart, and it has to be the compiler's job rather than the macro's: a proc macro cannot see where it was invoked. `Span::local_file()` answers under rustc and returns `None` under rust-analyzer — whose proc-macro bridge only carries that callback over a protocol no released toolchain speaks — so a macro that guesses the crate root there makes a `mod.rs` declare a module whose file is itself, and the analyzer walks that until the machine is out of memory. A relative `include!` is resolved against the file holding the call by both, without either being asked to know anything.
pub fn site_include_path(flavor: crate::BuildFlavor) -> String {
    format!("{SITE_DIR}/{}", flavor.site_file_name())
}

/// Every directory a crate places `.rsx` from: `src_dir`, plus each directory whose `mod.rs` invokes the placement macro — the only file that can declare that directory's children.
pub fn placement_sites(src_dir: &Path) -> Vec<PathBuf> {
    let mut sites = vec![src_dir.to_path_buf()];
    collect_placement_sites(src_dir, &mut sites);
    sites
}

fn collect_placement_sites(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if !path.is_dir()
            || path
                .file_name()
                .is_some_and(|n| n.as_encoded_bytes().starts_with(b"."))
        {
            continue;
        }
        let mod_rs = path.join("mod.rs");
        // A `mod.rsx` makes the directory telar's, placed from the generated module: an invocation here would be a second placer, which is what `write_module_root` refuses.
        if mod_rs.is_file()
            && file_places_its_own(&mod_rs)
            && !path.join(MODULE_ROOT_FILENAME).is_file()
        {
            out.push(path.clone());
        }
        collect_placement_sites(&path, out);
    }
}

/// Files that invoke the placement macro from where it cannot place. A module declares its children relative to the directory named after its own file, and an `include!` resolves relative to the file itself; the two agree only for a crate root and a `mod.rs`, so anywhere else the invocation would pull in its parent's declarations.
pub fn stray_placement_files(src_dir: &Path) -> Vec<PathBuf> {
    collect_files_by_ext(src_dir, &["rs"], &|name| !name.starts_with('.'))
        .into_iter()
        .filter(|path| {
            !matches!(
                path.file_name().and_then(|n| n.to_str()),
                Some("lib.rs" | "main.rs" | "mod.rs")
            ) && std::fs::read_to_string(path).is_ok_and(|src| places_its_own_rsx(&src))
        })
        .collect()
}

/// Whether anything in the package invokes the placement macro — a crate root, or a `mod.rs` placing its own directory — which is what decides whether it needs a module tree at all.
pub fn invokes_placement_macro(src_dir: &Path) -> bool {
    ["lib.rs", "main.rs"]
        .iter()
        .any(|root| file_places_its_own(&src_dir.join(root)))
        || placement_sites(src_dir).len() > 1
}

/// Deletes the site files of directories that no longer place their own `.rsx` — a `mod.rs` that dropped its invocation, or a directory that lost its last `.rsx`. Only ever removes a `.rs` inside a `.telar/` directory that no live site owns, and only under `src_dir`.
pub fn prune_stale_sites(src_dir: &Path, sites: &HashSet<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(src_dir) else {
        return;
    };
    if !sites.contains(src_dir) {
        let site_dir = src_dir.join(SITE_DIR);
        if let Ok(files) = std::fs::read_dir(&site_dir) {
            for file in files.flatten() {
                let path = file.path();
                if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                    let _ = std::fs::remove_file(path);
                }
            }
            let _ = std::fs::remove_dir(&site_dir);
        }
    }
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir()
            && !path
                .file_name()
                .is_some_and(|n| n.as_encoded_bytes().starts_with(b"."))
        {
            prune_stale_sites(&path, sites);
        }
    }
}
#[cfg(test)]
#[path = "discovery.test.rs"]
mod tests;

/// The `.rsx` that is a directory's module rather than a component in it.
pub const MODULE_ROOT_FILENAME: &str = "mod.rsx";

/// The file a module root's `include!` pulls its children from, written beside the generated module by whoever knows the directory — which the transpiler deliberately does not.
pub const MODULE_CHILDREN_FILENAME: &str = "__children.rs";

/// Whether `path` is a directory's `mod.rsx`. Its stem is `mod`, which [`crate::naming::is_ident`] accepts and rustc does not, so every caller that turns a `.rsx` into a module name has to ask this first.
pub fn is_module_root(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name == MODULE_ROOT_FILENAME)
}

/// The suffix of a `.rsx` that holds only previews of a component written elsewhere: `checkbox.preview.rsx`.
const PREVIEW_FILE_SUFFIX: &str = ".preview.rsx";

const PREVIEW_STEM_SUFFIX: &str = ".preview";

/// Whether `path` holds only previews: `[previews]` and `[preview]` sections, and no `[view]` of its own. Its stem is no identifier, so the module tree declares it under [`module_name`].
pub fn is_preview_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(names_preview_file)
}

fn names_preview_file(file_name: &str) -> bool {
    file_name.len() > PREVIEW_FILE_SUFFIX.len() && file_name.ends_with(PREVIEW_FILE_SUFFIX)
}

/// The first `//!` or `#![…]` of a file that is about to be `include!`d, which rustc refuses there (`E0753`, and "an inner attribute is not permitted in this context"). Reported before the include is written, so the message names the file and the move instead of landing on generated code.
fn leading_inner_attribute(path: &Path) -> Option<String> {
    let source = std::fs::read_to_string(path).ok()?;
    source
        .lines()
        .map(str::trim_start)
        .find(|line| line.starts_with("//!") || line.starts_with("#!["))
        .map(str::to_owned)
}
