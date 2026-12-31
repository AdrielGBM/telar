//! The proc macros: `app!` and `rsx_modules!`, which transpile a project's `.rsx` at build time, `library_previews!`, which tests a library's previews, plus the `Props`, `Commands`, `PreviewArg`, `Context`, `Membership`, `Service`, `Route`, `RouteParams`, `RouteValue`, `ComponentTokens` and `ThemeTokens` derives, the `t!` catalog lookup, the `keys!` a shortcut is written with, the baked id behind a plugin's `icon!`, and the names and location behind `telar::preview::preview!`.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

use proc_macro::TokenStream;
use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::{ToTokens, quote};
use std::path::{Path, PathBuf};

mod app_input;
mod baked_id;
mod commands;
mod component;
mod component_tokens;
mod key_text;
mod preview_arg;
mod preview_id;
mod preview_matrices;
mod preview_source;
mod props;
mod props_schema;
mod provided;
mod route;
mod route_params;
mod route_pattern;
mod route_value;
mod rsx_source;
mod t_macro;
mod theme_tokens;
mod vocabulary;
use app_input::{AppInput, preview_const_ident};

/// Reads a function of named arguments as a tag: the arguments are the props, and the body is what the component builds.
///
/// ```ignore
/// #[telar::component]
/// pub fn glyph(rows: &'static [&'static str], #[props(into)] color: Reactive<Color>) -> Result<Box<dyn LayoutItem>, LayoutError> {
///     chrome::mark(rows, move || color.get())
/// }
/// ```
///
/// **For the widget a `[view]` cannot build itself** — one that owns a canvas, a register, a document — which reaches the markup as a component with named props, the shape the child position took when the `widget` escape went. Written out by hand that is a struct, a `derive`, a destructuring `let` and a signature nobody reads; the arguments already say all four, and saying them twice is how the two drift apart.
///
/// Each argument carries the same `#[props(…)]` attributes a field of the struct would, and its doc comment. A prop of type `Children` takes content: `children` is what the call site nested inside the tag, and any other name, such as `header`, a named place the call site fills with a setter of that name. A prop of type `Template<T>` takes content built from a value of `T`, which the call site names with `with:`. A component without a `children` prop takes no nested content.
#[proc_macro_attribute]
pub fn component(_attr: TokenStream, item: TokenStream) -> TokenStream {
    match component::expand(item.into()) {
        Ok(tokens) => tokens.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// Generates a typed builder for a component's props: `Props::props()`, one setter per prop, `.build()`.
///
/// A call site needs no description of the callee — which props exist, which are optional, which take a closure — that could drift from the struct: it spells the prop names it was given and rustc answers everything else.
///
/// A prop with no attribute is **required**: its setter must be called or `.build()` does not exist, so forgetting one is a compile error rather than a default that looks like a value at runtime.
///
/// - `#[props(default)]` — omitting it yields `Default::default()`.
/// - `#[props(default = expr)]` — omitting it yields `expr`.
///
/// - `#[props(into)]` — the setter takes `impl Into<T>` instead of `T`, which is what lets a prop declared `Reactive<T>` accept a literal, a signal or a memo. Opt-in, because a generic parameter leaves a literal's type unconstrained: `.size(20.0)` would infer `f64` and ask for `f32: From<f64>`.
/// - `#[props(some)]` — the field is an `Option` and the setter takes what it holds; an optional one also has `maybe_<name>`, which takes an `Option` held already and leaves the prop as it was for `None`, so a component hands its own optional prop on with `.maybe_title(props.title)`, and a `[view]` call with `title:props.title`.
/// - `#[props(excludes(a, b))]` — props that cannot be set together with this one, for a pair that has no meaning at once, such as a link's `to` and a toggle's `selected`: `#[props(some, into, default, excludes(selected, on_toggle))] to: Option<LinkTarget>`. Both sides must have a default, and the exclusion holds both ways, so setting `selected` and then `to` fails as `to` and then `selected` does; props of the same side may be set together, in any order, and again. It is checked where the call is compiled, as a required prop is: setting the other side finds no setter, and the error names both sides, as in ``the method `selected` exists for struct `LinkPropsBuilder<…, LinkPropsToExcludesSelectedAndOnToggle>`, but its trait bounds were not satisfied``. Every way of setting a prop counts, `maybe_<name>` and the `.rsx` call's setters too, and `maybe_<name>(None)` as well: whether it holds a value is not known when the call is compiled, so it takes the prop's place and leaves the prop as it was. The builder carries one type parameter per `excludes`. `Props::props()` returns the alias `<Name>Start` (`LinkPropsStart`), the builder with every required prop missing and every exclusion open, which is the name to use for code that holds a builder before any prop is set.
///
/// - `#[props(fills(label))]` — a required prop that takes its value from this one where a call sets this one and not that, by `From<&T>` of what this one holds: `#[props(some, into, default, fills(label))] command: Option<AnyCommand>` gives a button the label of its command. The required prop stays one: setting neither is refused as ever, and setting both, in either order, keeps what was written for it. This one is an `Option` with a default, and at most one prop fills another. `maybe_<name>` fills nothing, since whether it holds a value is not known when the call is compiled; a `.rsx` call that hands on an `Option` does, and a `None` there with nothing else for the required prop stops the program where the call is written.
///
/// A **callback prop** holds an `Option<Handler<fn(…)>>`, declared `#[props(some, default)]` so it stays unset until a caller sets it, its type written that way since its arguments are read from the `fn(…)`. Its setter takes a closure of those arguments, `impl Fn(…) + 'static`, so `.on_toggle(|on| …)` needs no type on `on`; `maybe_<name>` takes a handler held already, as an `Option<Handler<…>>`, and leaves the prop as it was for `None`, which is how a component hands its own callback prop on: `.maybe_on_toggle(props.on_toggle)`. A `Handler<fn(…)>` held bare is a callback too, for a component that does something of its own when the call sets none, which its `default = expr` says, as a window's close button closes the window: `#[props(default = Handler::from(telar::window::close))]`. Either needs a default and takes no `into`.
///
/// In a build with previews it also implements `telar::preview::HasPropsSchema`, inside `telar::__previews!`: the doc comment of the component's function, or the struct's where it has none, and each field's doc comment, type, default and setter flags, and the control a preview arg feeding the prop gets — its type's, unless the field says otherwise:
///
/// - `#[props(doc = "…")]` — the prop's doc in the workshop, in place of its doc comment.
/// - `#[props(control = …)]` — `range(min, max)` keeps a number within its ends, `step(step)` sets its increment, `slider` draws a ranged number as a slider, `multiline` grows a text field, and those four chain (`range(0, 1).step(0.01).slider`); they reach through an `Option` to the control it wraps and leave a control they do not fit as it was. `read_only` shows the value without a control.
///
/// A props struct may take type parameters, such as the key a tree names its nodes by, which a call infers from the props it sets. One with a default, `struct RowProps<K: Clone = Unkeyed>`, is set by a prop marked `#[props(retypes)]` whose value says what it is: the key itself (`key: K`), or a callback the key is handed to or answered by (`on_pick: Option<Handler<fn(K)>>`, `groups: Option<Handler<fn(Book) -> Vec<K>>>`). `props()` starts the builder at the default, so a call that sets no prop naming `K` needs nothing to infer it from. While `K` stands there, a prop that retypes it takes a value of any type the bounds admit and returns the builder holding that type, so `RowProps::props().key(Fruit::Apple)` builds a `RowProps<Fruit>`; every other prop naming `K` (`children: Rows<K>`) follows it, taking a value of the type `K` stands at. Setting any prop naming `K` fixes it, since that prop then holds a value of its type, so a call sets the prop that retypes `K` before those that follow it, as a `.rsx` call does by handing its children last. Every prop naming such a parameter has a default and takes part in no exclusion, and one that retypes it is no `into`, `Reactive`, `Template` or, but for a callback, `some`, whose setters convert what they are handed and could not tell the type from it. A prop whose type names a type parameter names no control, since one schema serves every instance: the preview arg feeding it takes the one its value has. No field is named after a key a component call keeps for itself (`a11y_label`, `lang`, `a11y`, `role`, `slot`, `hover_style` and the other state keys), since a call never hands one to a prop.
///
/// A call that places the item a component returns hands its props through `telar::__markup::in_flow`, which takes only props implementing `telar::__markup::InFlow`: every props struct does but one marked `#[props(layer)]`, whose component draws on a layer of its own, so placing it is refused:
///
/// ```compile_fail,E0277
/// # extern crate self as telar;
/// # #[macro_export] macro_rules! __previews { ($($item:tt)*) => {}; }
/// # pub mod __markup {
/// #     pub trait InFlow {}
/// #     pub fn in_flow<P: InFlow>(props: P) -> P { props }
/// # }
/// use telar_macros::Props;
/// #[derive(Props)]
/// #[props(layer)]
/// struct NoticeProps {
///     #[props(default)]
///     muted: bool,
/// }
/// # fn main() {
/// let _ = telar::__markup::in_flow(NoticeProps::props().build());
/// # }
/// ```
///
/// A prop that was renamed or removed is named by the struct's own `#[props(former(…))]`, so a call still setting it is told what took its place, as the error itself: `former(checked = selected)` for a prop with another name now, which has to be one of the struct's, and `former(rows = "write `table_row` children")` for anything else, told after "`rows` is no prop of `table` any more: ". The former name sets nothing:
///
/// ```compile_fail,E0599
/// # extern crate self as telar;
/// # #[macro_export] macro_rules! __previews { ($($item:tt)*) => {}; }
/// # pub mod __markup {
/// #     pub trait InFlow {}
/// #     pub fn reads_state<R>(read: impl FnOnce() -> R) -> (R, bool) { (read(), false) }
/// # }
/// use telar_macros::Props;
/// #[derive(Props)]
/// #[props(former(checked = selected))]
/// struct SwitchProps {
///     #[props(default)]
///     selected: bool,
/// }
/// # fn main() {
/// // "`checked` of `switch` is spelled `selected`: a prop has one name"
/// let _ = SwitchProps::props().checked(true).build();
/// # }
/// ```
///
/// Forgetting a required prop is caught where it was forgotten:
///
/// ```compile_fail
/// # extern crate self as telar;
/// # #[macro_export] macro_rules! __previews { ($($item:tt)*) => {}; }
/// # pub mod __markup {
/// #     pub trait InFlow {}
/// # }
/// use telar_macros::Props;
/// #[derive(Props)]
/// struct RowProps {
///     label: &'static str,
///     #[props(default)]
///     muted: bool,
/// }
/// # fn main() {
/// // No `.label(…)`, so this builder still holds `RowPropsMissing` and has no `build`.
/// let _ = RowProps::props().muted(true).build();
/// # }
/// ```
///
/// So is setting two props that exclude one another, whichever is set first and however it is set:
///
/// ```compile_fail,E0599
/// # extern crate self as telar;
/// # #[macro_export] macro_rules! __previews { ($($item:tt)*) => {}; }
/// # pub mod __markup {
/// #     pub trait InFlow {}
/// #     pub fn reads_state<R>(read: impl FnOnce() -> R) -> (R, bool) { (read(), false) }
/// #     pub trait PropOption<T, Kind, Shape> { fn into_option(self) -> Option<T>; }
/// #     pub mod prop_kind { pub struct Exact; }
/// # }
/// use telar_macros::Props;
/// #[derive(Props)]
/// struct LinkProps {
///     #[props(some, default, excludes(selected))]
///     to: Option<bool>,
///     #[props(some, default)]
///     selected: Option<bool>,
/// }
/// # fn main() {
/// // `to` was set, so the builder holds `LinkPropsToExcludesSelected`, which has no `selected`.
/// let _ = LinkProps::props().to(true).selected(true);
/// # }
/// ```
///
/// ```compile_fail,E0599
/// # extern crate self as telar;
/// # #[macro_export] macro_rules! __previews { ($($item:tt)*) => {}; }
/// # pub mod __markup {
/// #     pub trait InFlow {}
/// #     pub fn reads_state<R>(read: impl FnOnce() -> R) -> (R, bool) { (read(), false) }
/// #     pub trait PropOption<T, Kind, Shape> { fn into_option(self) -> Option<T>; }
/// #     pub mod prop_kind { pub struct Exact; }
/// # }
/// use telar_macros::Props;
/// #[derive(Props)]
/// struct LinkProps {
///     #[props(some, default, excludes(selected))]
///     to: Option<bool>,
///     #[props(some, default)]
///     selected: Option<bool>,
/// }
/// # fn main() {
/// // Even a `None` holds `selected`'s place, so `to` is refused after it.
/// let _ = LinkProps::props().maybe_selected(None).to(true);
/// # }
/// ```
///
/// A prop that follows a type parameter with a default fixes it where it stands, so the prop that retypes it, set after, takes a value of that type:
///
/// ```compile_fail
/// # extern crate self as telar;
/// # #[macro_export] macro_rules! __previews { ($($item:tt)*) => {}; }
/// # pub mod __markup {
/// #     pub trait InFlow {}
/// #     pub fn reads_state<R>(read: impl FnOnce() -> R) -> (R, bool) { (read(), false) }
/// # }
/// use telar_macros::Props;
/// #[derive(Clone, Default)]
/// struct Unkeyed;
/// #[derive(Props)]
/// struct RowProps<K: Clone = Unkeyed> {
///     #[props(default, retypes)]
///     key: K,
///     #[props(default)]
///     after: Vec<K>,
/// }
/// fn main() {
///     let _ = RowProps::props().after(vec![Unkeyed]).key(7u32);
/// }
/// ```
#[proc_macro_derive(Props, attributes(props))]
pub fn derive_props(input: TokenStream) -> TokenStream {
    let parsed = match syn::parse::<syn::DeriveInput>(input) {
        Ok(parsed) => parsed,
        Err(e) => return e.to_compile_error().into(),
    };
    let function = preview_source::component_of(&parsed.ident);
    match props::expand(parsed, function.as_ref()) {
        Ok(tokens) => tokens.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// Declares the commands of a set as the variants of an enum: implements `telar::DeclaredCommand`, what each is called, shown by and run with, and `telar::CommandSet`, all of them in the order they are written. `telar::commands` binds the set to a box.
///
/// ```
/// # extern crate self as telar;
/// # pub use semantics_core::KeySequence;
/// # pub trait DeclaredCommand {
/// #     fn name(&self) -> std::borrow::Cow<'static, str>;
/// #     fn label(&self) -> String;
/// #     fn group(&self) -> Option<String>;
/// #     fn keys(&self) -> Vec<KeySequence>;
/// #     fn unlisted_keys(&self) -> Vec<KeySequence>;
/// #     fn repeats(&self) -> bool;
/// # }
/// # pub trait CommandSet: DeclaredCommand + Sized { fn all() -> Vec<Self>; }
/// use telar_macros::Commands;
/// #[derive(Commands)]
/// #[commands(name = "editor")]
/// enum Edit {
///     #[command(label = "Save", group = "File", keys("Mod+S"))]
///     Save,
///     #[command(label = "Zoom in", keys("Mod+="), unlisted("Mod+NumAdd"), repeats)]
///     ZoomIn,
/// }
///
/// # fn main() {
/// assert_eq!(Edit::ZoomIn.name(), "editor.zoom_in");
/// assert_eq!(Edit::Save.label(), "Save");
/// assert_eq!(Edit::all().len(), 2);
/// # }
/// ```
///
/// - `#[commands(name = "editor")]` names the set. A command's own name, `editor.zoom_in`, is the set's and its variant's, and stays the same whatever language it is shown in.
/// - `label = …` is what the command is shown and announced by, and `group = …` the heading it is listed under. Each is an expression that gives a `String` or a `&str` and is worked out every time it is read, so `label = t!("save")` follows a change of language.
/// - `keys("Mod+S", "F2")` are the shortcuts that run it, the first the one a control shows. `unlisted(…)` run it too and are shown nowhere: the keypad's twin of a key, say.
/// - `repeats` runs it again for as long as its key is held down. Any other command runs once for each press.
///
/// The keys are checked as this is compiled, on a Mac and everywhere else alike. Keys that name nothing are an error:
///
/// ```compile_fail
/// # extern crate self as telar;
/// # pub use semantics_core::KeySequence;
/// # pub trait DeclaredCommand {
/// #     fn name(&self) -> std::borrow::Cow<'static, str>;
/// #     fn label(&self) -> String;
/// #     fn group(&self) -> Option<String>;
/// #     fn keys(&self) -> Vec<KeySequence>;
/// #     fn unlisted_keys(&self) -> Vec<KeySequence>;
/// #     fn repeats(&self) -> bool;
/// # }
/// # pub trait CommandSet: DeclaredCommand + Sized { fn all() -> Vec<Self>; }
/// use telar_macros::Commands;
/// #[derive(Commands)]
/// #[commands(name = "editor")]
/// enum Edit {
///     #[command(label = "Save", keys("Mod+Shfit+S"))]
///     Save,
/// }
/// # fn main() {}
/// ```
///
/// So are keys another command of the set already has:
///
/// ```compile_fail
/// # extern crate self as telar;
/// # pub use semantics_core::KeySequence;
/// # pub trait DeclaredCommand {
/// #     fn name(&self) -> std::borrow::Cow<'static, str>;
/// #     fn label(&self) -> String;
/// #     fn group(&self) -> Option<String>;
/// #     fn keys(&self) -> Vec<KeySequence>;
/// #     fn unlisted_keys(&self) -> Vec<KeySequence>;
/// #     fn repeats(&self) -> bool;
/// # }
/// # pub trait CommandSet: DeclaredCommand + Sized { fn all() -> Vec<Self>; }
/// use telar_macros::Commands;
/// #[derive(Commands)]
/// #[commands(name = "editor")]
/// enum Edit {
///     #[command(label = "Save", keys("Mod+S"))]
///     Save,
///     #[command(label = "Send", keys("Mod+S"))]
///     Send,
/// }
/// # fn main() {}
/// ```
///
/// And keys that begin another's, which could then never be pressed whole:
///
/// ```compile_fail
/// # extern crate self as telar;
/// # pub use semantics_core::KeySequence;
/// # pub trait DeclaredCommand {
/// #     fn name(&self) -> std::borrow::Cow<'static, str>;
/// #     fn label(&self) -> String;
/// #     fn group(&self) -> Option<String>;
/// #     fn keys(&self) -> Vec<KeySequence>;
/// #     fn unlisted_keys(&self) -> Vec<KeySequence>;
/// #     fn repeats(&self) -> bool;
/// # }
/// # pub trait CommandSet: DeclaredCommand + Sized { fn all() -> Vec<Self>; }
/// use telar_macros::Commands;
/// #[derive(Commands)]
/// #[commands(name = "editor")]
/// enum Edit {
///     #[command(label = "Go to", keys("Mod+K"))]
///     GoTo,
///     #[command(label = "Save all", keys("Mod+K S"))]
///     SaveAll,
/// }
/// # fn main() {}
/// ```
#[proc_macro_derive(Commands, attributes(commands, command))]
pub fn derive_commands(input: TokenStream) -> TokenStream {
    match syn::parse::<syn::DeriveInput>(input).and_then(commands::expand) {
        Ok(tokens) => tokens.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// The `telar::KeySequence` a literal spells, `keys!("Mod+K S")`: how a shortcut that is only shown is written, on a `kbd` or a `tooltip`. Text read as the program runs goes through `KeySequence::parse` instead.
///
/// ```
/// # extern crate self as telar;
/// # pub use semantics_core::KeySequence;
/// use telar_macros::keys;
/// # fn main() {
/// assert_eq!(keys!("Mod+K S").steps().count(), 2);
/// # }
/// ```
///
/// One that names no key is an error where it is written:
///
/// ```compile_fail
/// # extern crate self as telar;
/// # pub use semantics_core::KeySequence;
/// use telar_macros::keys;
/// # fn main() {
/// let save = keys!("Mod+Shfit+S");
/// # }
/// ```
#[proc_macro]
pub fn keys(input: TokenStream) -> TokenStream {
    match syn::parse::<syn::LitStr>(input).and_then(|text| key_text::expand(&text)) {
        Ok(tokens) => tokens.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// Implements `telar::preview::PreviewArg` for an enum whose variants have no fields, so a preview arg of its type is edited with a choice control listing the variants in declaration order (as segments when there are four or fewer).
///
/// The impl is wrapped in `telar::__previews!`, so the derive costs nothing in a build without previews and the enum needs no `cfg` of its own.
///
/// ```ignore
/// #[derive(Clone, Copy, telar::PreviewArg)]
/// pub enum ButtonSize { Small, Medium, Large }
/// ```
#[proc_macro_derive(PreviewArg)]
pub fn derive_preview_arg(input: TokenStream) -> TokenStream {
    let parsed = match syn::parse::<syn::DeriveInput>(input) {
        Ok(parsed) => parsed,
        Err(e) => return e.to_compile_error().into(),
    };
    match preview_arg::expand(parsed) {
        Ok(tokens) => tokens.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// Makes a type an ordinary context, which a parent provides with `Children::build_with` (`in:` in a view) and a child reads with `telar::use_context`, by implementing `telar::Provided` with the kind `telar::AsContext`. The type must be `Clone`, and one deriving `Membership` or `Service` as well fails to compile.
///
/// ```ignore
/// #[derive(Clone, telar::Context)]
/// struct AmongRows;
/// ```
#[proc_macro_derive(Context)]
pub fn derive_context(input: TokenStream) -> TokenStream {
    match syn::parse::<syn::DeriveInput>(input) {
        Ok(parsed) => provided::expand(parsed, "AsContext").into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// Makes a type a membership, which a group provides with `Children::build_with_membership` (`member_of:` in a view) and a member reads with `telar::use_membership`, by implementing `telar::Provided` with the kind `telar::AsMembership`. The type must be `Clone`, and one deriving `Context` or `Service` as well fails to compile.
///
/// ```ignore
/// #[derive(Clone, telar::Membership)]
/// struct ToolbarContext(Rc<Bar>);
/// ```
#[proc_macro_derive(Membership)]
pub fn derive_membership(input: TokenStream) -> TokenStream {
    match syn::parse::<syn::DeriveInput>(input) {
        Ok(parsed) => provided::expand(parsed, "AsMembership").into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// Makes a type a service, which an owner provides with `telar::provide` to everything built under it and each reads with `telar::use_service` or `telar::with_service`, by implementing `telar::Provided` with the kind `telar::AsService`. One deriving `Context` or `Membership` as well fails to compile.
///
/// ```ignore
/// #[derive(Clone, telar::Service)]
/// struct Desk(Rc<RefCell<Layout>>);
/// ```
#[proc_macro_derive(Service)]
pub fn derive_service(input: TokenStream) -> TokenStream {
    match syn::parse::<syn::DeriveInput>(input) {
        Ok(parsed) => provided::expand(parsed, "AsService").into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// Implements `telar::Route` for an enum of an app's pages, each variant saying the pattern of its address.
///
/// ```ignore
/// #[derive(Clone, Debug, PartialEq, telar::Route)]
/// enum Shop {
///     #[route("/")]
///     Home,
///     #[route("/products", title = t!("products.title"))]
///     Products(#[params] Filters),
///     #[route("/products/:id", was = "/item/:id", pages = featured_products)]
///     Product { id: ProductId, #[params] view: ProductView },
///     #[route("/docs/:path..")]
///     Docs { path: Vec<String> },
///     #[route("/account", unlisted)]
///     Account,
///     #[nest("/settings")]
///     Settings(SettingsRoute),
///     #[not_found]
///     Missing(Location),
/// }
/// ```
///
/// - **The pattern** repeats a literal segment and fills a name: `:id` is one segment, a `telar::RouteValue`, and `:path..` every one left, a `Vec` of them. It names every field but the one marked `#[params]`, which holds a `telar::RouteParams` and is what the parameters of the address say, and the one that holds the route of a `#[nest]`.
/// - **Matching** goes segment by segment, a literal before a name, a name before a nested route and that before the rest, in whatever order the variants stand. A segment its type cannot read moves on to the next pattern.
/// - **`#[nest("/settings")]`** puts another route's addresses under a prefix, which may name fields of its own. `params(Theme)` lists a parameter type of the nested route that its pages change.
/// - **`#[not_found]`** is the page for an address no pattern reads, holding that address. A nested route that has one is asked first for what is under its prefix.
/// - **`title = …`** is the page's title, worked out inside `Route::title` with the variant's named fields in scope, by reference, so `t!(…)` follows the locale. A `#[nest]` with none takes its inner route's.
/// - **`was = "/item/:id"`** reads an older address and never writes it, so the address is corrected on arrival. It may be said more than once.
/// - **`Route::pages`** lists every page whose pattern names no field, with default parameters, and a nested route's under its prefix, in the order of the variants. `pages = featured_products` adds the routes that function returns, for a pattern that names one, and `unlisted` leaves a variant out.
///
/// It also implements `telar::HoldsParams` for each type under `#[params]`. Two patterns that read the same addresses, a field no pattern says and a name that is no field are errors where they are written.
#[proc_macro_derive(Route, attributes(route, nest, not_found, params))]
pub fn derive_route(input: TokenStream) -> TokenStream {
    derived(input, route::expand)
}

/// Implements `telar::RouteParams` for a struct with named fields: how a page is shown, as the parameters of its address.
///
/// ```ignore
/// #[derive(Clone, Debug, PartialEq, telar::RouteParams)]
/// struct Filters {
///     #[param("q")]
///     search: String,
///     sort: Sort,
///     page: usize,
///     tags: Vec<String>,
/// }
///
/// impl Default for Filters {
///     fn default() -> Self {
///         Self { search: String::new(), sort: Sort::Newest, page: 1, tags: Vec::new() }
///     }
/// }
/// ```
///
/// A field is a `telar::RouteValue`, an `Option` of one or a `Vec` of one, under its own name or the one `#[param("…")]` gives it. What the struct's `Default` holds is left out of the address, and what cannot be read falls back to it.
#[proc_macro_derive(RouteParams, attributes(param))]
pub fn derive_route_params(input: TokenStream) -> TokenStream {
    derived(input, route_params::expand)
}

/// Implements `telar::RouteValue` for an enum whose variants have no fields, each written in an address as its name in kebab case, `ByPrice` as `by-price`.
///
/// ```ignore
/// #[derive(Clone, Copy, Debug, Default, PartialEq, telar::RouteValue)]
/// enum Sort { #[default] Newest, ByPrice }
/// ```
#[proc_macro_derive(RouteValue)]
pub fn derive_route_value(input: TokenStream) -> TokenStream {
    derived(input, route_value::expand)
}

fn derived(
    input: TokenStream,
    expand: fn(syn::DeriveInput) -> syn::Result<TokenStream2>,
) -> TokenStream {
    syn::parse::<syn::DeriveInput>(input)
        .and_then(expand)
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// An id of a component-named asset kind baked into the calling crate, as the value its component accepts: `__baked_id!(icon, "mdi:home", ::telar)` expands to `("mdi:home", Arc<SvgData>, monochrome)` with the data inlined from `.telar/assets.rs`, or to a `compile_error!` on the literal when the artifact does not hold it. Reached through a naming macro, such as `telar::icon!`, which passes the path its crate reaches `telar` by.
#[doc(hidden)]
#[proc_macro]
pub fn __baked_id(input: TokenStream) -> TokenStream {
    match syn::parse::<baked_id::BakedIdInput>(input).and_then(baked_id::expand) {
        Ok(tokens) => tokens.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// A `.rsx` file of the calling package as an `RsxSource`: its text, and where its markup names a handle bare, for a guide that shows the source of what it draws.
///
/// The file is named by the path of its module, `telar::rsx_source!(crate::features::layout::centered)` for `src/features/layout/centered.rsx`, and read from what `cargo telar transpile` left, so the two cannot disagree.
#[proc_macro]
pub fn rsx_source(input: TokenStream) -> TokenStream {
    match rsx_source::expand(input.into()) {
        Ok(tokens) => tokens.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// The items of `telar::__markup::kw`, the shared vocabulary's words, expanded from the list in `telar-project` so the facade, the transpiler and the editor read one list: `size => ControlSize, …` names the type of each axis, and braces the variants of it no word names. Invoked once, inside the facade.
#[doc(hidden)]
#[proc_macro]
pub fn __vocabulary(input: TokenStream) -> TokenStream {
    match syn::parse::<vocabulary::Axes>(input).and_then(vocabulary::expand) {
        Ok(tokens) => tokens.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// The id and the component name `telar::preview::preview!` gives a Rust preview, both from its tag: `r#type, "Primary"` expands to `(concat!(env!("CARGO_CRATE_NAME"), "--type--primary"), "type")`, slugged as a `.rsx` preview's id is. Reached only through that macro.
#[doc(hidden)]
#[proc_macro]
pub fn __preview_names(input: TokenStream) -> TokenStream {
    match preview_id::expand(input.into()) {
        Ok(tokens) => tokens.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// The absolute path of the file the given tokens are written in, as the same expression a `.rsx` preview records its file with. Reached only through `telar::preview::preview!`, which hands it the preview's name.
#[doc(hidden)]
#[proc_macro]
pub fn __preview_file_of(input: TokenStream) -> TokenStream {
    preview_source::file_of(input).into()
}

/// The source text of a Rust preview's body as written, dedented, or as `stringify!` prints it where the body has no source of its own. Reached only through `telar::preview::preview!`.
#[doc(hidden)]
#[proc_macro]
pub fn __preview_source(input: TokenStream) -> TokenStream {
    match preview_source::written(input.clone()) {
        Some(text) => quote! { #text }.into(),
        None => {
            let input = TokenStream2::from(input);
            quote! { ::core::stringify!(#input) }.into()
        }
    }
}

/// Implements `ThemeTokens` for a theme struct, mapping each token to the field of the same name.
///
/// A token whose built-in is a fixed value has to be answered — silence there is what puts a 4px radius next to bars the user configured to 10, on the same screen, with nothing failing. `radius_sm`/`_md`/`_lg` are exempt: they derive from `radius`, so a theme that moves the base takes the steps with it.
///
/// - `#[token(other)]` on a field: that field also answers `other`.
/// - `#[theme(token = expr)]` on the struct: an expression, which may read `self`.
/// - `#[theme(default(a, b))]` on the struct: keep the built-in, on purpose.
/// - `#[theme(extension)]` on a field: the field's value is a plugin's own tokens, which that plugin reads with `use_theme_extension::<FieldType>()` wherever this theme is in force.
#[proc_macro_derive(ThemeTokens, attributes(token, theme))]
pub fn derive_theme_tokens(input: TokenStream) -> TokenStream {
    let parsed = match syn::parse::<syn::DeriveInput>(input) {
        Ok(parsed) => parsed,
        Err(e) => return e.to_compile_error().into(),
    };
    match theme_tokens::expand(parsed) {
        Ok(tokens) => tokens.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// Reads a plugin's own tokens, the struct a theme supplies through a `#[theme(extension)]` field: generates `current()`, the tokens of the theme in force, and a getter for each field that declares what answers it when the theme left it `None`.
///
/// A field with no attribute is only a field, for a token that takes logic the attribute cannot say: write its method by hand. A getter takes the field's name and doc comment.
///
/// - `#[token(or = fallback)]`: `fn name(&self) -> T`, the field's value, or what `fallback` (a path or closure of no arguments) returns.
/// - `#[token(or = fallback, scaled)]`: `fn name(&self, size: ControlSize) -> T`, the field's value times `size.scale()`, or what `fallback` returns for `size`.
///
/// ```ignore
/// #[derive(Clone, Debug, Default, PartialEq, ComponentTokens)]
/// pub struct TagTokens {
///     #[token(or = shared::radius_item)]
///     pub radius: Option<f32>,
///     #[token(or = shared::gap_md, scaled)]
///     pub pad_x: Option<f32>,
/// }
/// ```
#[proc_macro_derive(ComponentTokens, attributes(token))]
pub fn derive_component_tokens(input: TokenStream) -> TokenStream {
    let parsed = match syn::parse::<syn::DeriveInput>(input) {
        Ok(parsed) => parsed,
        Err(e) => return e.to_compile_error().into(),
    };
    match component_tokens::expand(parsed) {
        Ok(tokens) => tokens.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// Translates a catalog key to a `String`, substituting named arguments: `t!("battery.remaining", time = t)`.
///
/// The key and its arguments are validated against the on-disk `locales/` catalog at compile time (an unknown key or wrong argument is a `compile_error!`). At runtime it reads the active locale reactively, so calling it inside a widget's content closure makes that widget re-render on a language switch.
#[proc_macro]
pub fn t(input: TokenStream) -> TokenStream {
    match syn::parse::<t_macro::TInput>(input) {
        Ok(parsed) => t_macro::expand(parsed).into(),
        Err(e) => e.to_compile_error().into(),
    }
}

/// The [`AppIdentity`](https://docs.rs/telar/latest/telar/struct.AppIdentity.html) of the application the calling package is: its name, and the `app_id` its `telar.toml` declares or the one `cargo telar build` packages it under when it declares none.
///
/// What an entry point written by hand passes to the runner, so its windows belong to the application its package installs:
///
/// ```ignore
/// telar::run_multi_window_app(config, app, telar::identity!());
/// ```
///
/// [`app!`] passes it by itself. A library is no application, and calling this in one is an error.
#[proc_macro]
pub fn identity(input: TokenStream) -> TokenStream {
    if !input.is_empty() {
        return quote! { compile_error!("`identity!` takes no arguments: it reads the package's `telar.toml`") }
            .into();
    }
    package_manifest()
        .and_then(|(manifest_dir, manifest)| identity_expansion(&manifest_dir, &manifest))
        .unwrap_or_else(|error| error)
        .into()
}

#[proc_macro]
/// Transpiles the project's `.rsx`, wires the generated modules, installs the baked catalog as the binary loads, and emits the application, as the `application()` a test drives, and the `run()` that opens it.
pub fn app(input: TokenStream) -> TokenStream {
    let AppInput {
        theme_type,
        setup,
        config,
        app_expr,
    } = match syn::parse::<AppInput>(input) {
        Ok(v) => v,
        Err(e) => return e.to_compile_error().into(),
    };

    // The transpiler has no runtime access to the theme type, so it is passed as a source string, spelled the one way everything that resolves a theme spells it.
    let theme_type_str =
        telar_project::normalize_theme_path(&theme_type.to_token_stream().to_string());

    let TranspileOutput {
        include_stmts,
        rerun_stmts,
        preview_const_idents,
        flavor,
        previews_include,
        ..
    } = match transpile_project(Invocation::App, Some(theme_type_str.as_str())) {
        Ok(o) => o,
        Err(err) => return err.into(),
    };

    let (declared_fonts, identity) =
        match package_manifest().and_then(|(manifest_dir, manifest)| {
            let fonts = declared_fonts(&manifest_dir, &manifest)?;
            Ok((fonts, identity_expansion(&manifest_dir, &manifest)?))
        }) {
            Ok(declared) => declared,
            Err(err) => return err.into(),
        };

    // Decided at macro expansion time by the features cargo-telar names on the build, which cargo tracks — unlike the environment variables these were, which it does not — and by whether the package is a library compiled for another one.
    let is_hot_reload = flavor.is_hot();

    let preview_table = previews_table(&preview_const_idents);
    let app_previews = app_previews_fn(&setup, &previews_include);
    let package = std::env::var("CARGO_PKG_NAME").unwrap_or_default();
    let shell = preview_shell(
        &package,
        tooling_crate(telar_project::WORKSHOP_PACKAGE).as_ref(),
    );

    // Absent from a build that carries no previews, which is what keeps a shipped binary from answering `TELAR_TEST=1` and the other dev-loop variables from anyone who sets them.
    let dev_entry_call = quote! {
        ::telar::__previews! {
            if ::telar::dev_entry(
                __telar_app_previews,
                ::telar::AppConfig::from(#config).with_fonts(#declared_fonts),
            ) {
                return;
            }
            ::telar::__preview_host! {
                if ::telar::preview::host::show_previews(
                    __telar_app_previews,
                    ::telar::AppConfig::from(#config).with_fonts(#declared_fonts),
                    __telar_preview_shell,
                ) {
                    return;
                }
            }
        }
    };
    let devtools = tooling_crate(telar_project::DEVTOOLS_PACKAGE);
    let run_app = with_overlay(devtools.as_ref(), |overlay| {
        quote! {
            ::telar::run_app_with_devtools::<_, #overlay>(config, app, #identity)
        }
    });
    let install = quote! {
        ::telar::backend::start_clock();
        ::telar::backend::install_application(&#identity, ::telar::backend::frontend_paths());
    };
    let run_tail = quote! {
        #dev_entry_call
        #install
        let (config, app) = application().start();
        #run_app
    };

    let hot_reload_prefix = if is_hot_reload {
        let run_host = with_overlay(devtools.as_ref(), |overlay| {
            quote! {
                ::telar::backend::run_hot_reload_host::<#overlay>(
                    &lib_path,
                    &hot_port,
                    ::telar::AppConfig::from(#config).with_fonts(#declared_fonts),
                    #identity,
                )
            }
        });
        let hot_lib_var = telar_protocol::HOT_LIB_VAR;
        let hot_port_var = telar_protocol::HOT_PORT_VAR;
        quote! {
            if let (::std::result::Result::Ok(lib_path), ::std::result::Result::Ok(hot_port)) = (
                ::std::env::var(#hot_lib_var),
                ::std::env::var(#hot_port_var),
            ) {
                #install
                #setup
                #run_host
                return;
            }
        }
    } else {
        quote! {}
    };

    let application = quote! {
        /// This application as `run()` starts it, for a test or a script to start the same one.
        pub fn application() -> ::telar::Application<impl ::telar::App> {
            ::telar::Application::new(#identity, || {
                #setup
                let config = ::telar::AppConfig::from(#config).with_fonts(#declared_fonts);
                (config, #app_expr)
            })
        }
    };

    let desktop_run = quote! {
        #[cfg(not(target_os = "android"))]
        pub fn run() {
            #hot_reload_prefix
            #run_tail
        }

        // A browser has no `main` to reach: `wasm-bindgen`'s `init()` runs the module's constructors and returns its exports, and the page calls this by name. A raw export rather than `#[wasm_bindgen(start)]`, so an app needs no `wasm-bindgen` dependency of its own to be startable.
        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn telar_start() {
            run()
        }
    };

    // Only under `telar/hot-reload`, so the host can find the entry table it drives the app through and the contract stamp it checks first.
    let hot_exports = if is_hot_reload {
        let app = quote! {
            #setup
            return ::std::boxed::Box::new(#app_expr);
        };
        let body = quote! {
            ::telar::__previews! {
                ::telar::__preview_host! {
                    return ::std::boxed::Box::new(__telar_preview_shell(__telar_app_previews()));
                }
                ::telar::__without_preview_host! {
                    #app
                }
            }
            ::telar::__without_previews! {
                #app
            }
        };
        quote! {
            ::telar::__hot_guest!(|| -> ::std::boxed::Box<dyn ::telar::App> {
                #body
            });
        }
    } else {
        quote! {}
    };

    let run_android = with_overlay(devtools.as_ref(), |overlay| {
        quote! {
            ::telar::run_android_app_with_devtools::<_, #overlay>(
                config,
                app,
                #identity,
                android_app,
            )
        }
    });
    let android_run = quote! {
        #[cfg(target_os = "android")]
        #[unsafe(no_mangle)]
        fn android_main(android_app: ::telar::AndroidApp) {
            ::telar::backend::start_clock();
            ::telar::backend::install_application(
                &#identity,
                ::std::sync::Arc::new(::telar::backend::AndroidPathsProvider::new(android_app.clone())),
            );
            let (config, app) = application().start();
            #run_android
        }
    };

    quote! {
        #rerun_stmts
        #include_stmts
        #preview_table
        #app_previews
        #shell
        #application
        #desktop_run
        #android_run
        #hot_exports
    }
    .into()
}

/// The crate the tooling `package` (`telar-devtools`, `telar-workshop`) is named by in the package being expanded, when its `Cargo.toml` declares it with a feature of the same name.
///
/// A package that does not declare it must not see `cfg(feature = "<package>")` at all: cargo checks every `feature` cfg against the package's own feature list, and would warn about one it never defined.
fn tooling_crate(package: &str) -> Option<Ident> {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").ok()?;
    telar_project::declares_tooling_dependency(Path::new(&manifest_dir), package)
        .then(|| Ident::new(&package.replace('-', "_"), Span::call_site()))
}

/// `runner` called with `telar-devtools`' overlay while the package's feature for it is on, and with none otherwise.
fn with_overlay(
    devtools: Option<&Ident>,
    runner: impl Fn(TokenStream2) -> TokenStream2,
) -> TokenStream2 {
    let without = runner(quote! { () });
    let Some(krate) = devtools else {
        return quote! { #without; };
    };
    let feature = telar_project::DEVTOOLS_PACKAGE;
    let with = runner(quote! { ::#krate::DevTools });
    quote! {
        #[cfg(feature = #feature)]
        #with;
        #[cfg(not(feature = #feature))]
        #without;
    }
}

/// Which shape `cargo telar` asked this build to be, as a feature.
///
/// It was an environment variable, and cargo does not track a proc macro's env reads — so the flavor needed something cargo *does* track to move the fingerprint by, and that was `--cfg=telar_hot_reload` pushed into `RUSTFLAGS`. Rustflags are hashed into every unit in the graph, so alternating `cargo telar check` and `cargo telar dev` recompiled all four hundred dependencies each way to change which directory this function names. A feature is tracked too, and reaches only the crates that enable it.
fn build_flavor() -> telar_project::BuildFlavor {
    telar_project::BuildFlavor::new(cfg!(feature = "hot-reload"))
}

/// The `telar` version every artifact this macro wires must have been written against: its own.
///
/// Not [`telar_project::ResolvedTelar::resolve`], which asks `cargo metadata` from the package's directory. For a library unpacked from a registry that is the library's own view of the world, not the build compiling it. This macro is the copy the build compiling the package resolved, and `telar` and `telar-macros` share one version, so it answers for the consumer — and under lockstep versioning a plugin's artifact was written for that same version.
const ARTIFACT_TELAR_VERSION: &str = env!("CARGO_PKG_VERSION");

/// How one expansion treats the package it compiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Wiring {
    flavor: telar_project::BuildFlavor,
    artifact: ArtifactOwner,
}

/// Who can write the artifact a package is wired from, which is who a refusal speaks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArtifactOwner {
    /// The package itself is being built, so whoever reads the error runs the CLI on it.
    Package,
    /// A `[telar] library` compiled for another package that takes it by path: the CLI writes it from that package's directory.
    PathLibrary,
    /// A `[telar] library` cargo copied, from a registry, from git or into a package, wired from the artifact it ships, whose advice is for whoever packages it.
    ShippedLibrary,
}

impl Wiring {
    /// The detection rule, apart from the environment it reads.
    ///
    /// cargo sets `CARGO_PRIMARY_PACKAGE` when compiling a package the command selected — by `-p`, by `--workspace`, or as the package in the current directory or a default member — and leaves it unset for every dependency, including a workspace member pulled in by another one. A registry or git dependency is never selected short of naming it with `-p`, so a published library always reads as a dependency.
    ///
    /// A dependency gets the Plain flavor whatever `hot-reload` asked for: features unify across the graph, so the application's `cargo telar dev` turns them on for every crate, and a published library ships the Plain artifact alone. Selected, a library is being developed and gets the flavor asked for, like any other package.
    ///
    /// cargo does not hash `CARGO_PRIMARY_PACKAGE` into a unit, nor compare a proc macro's reads of it, so a workspace library compiled once selected and once as a dependency, with the same features, reuses whichever expansion ran first until one of its sources changes. Harmless: `cargo telar transpile` writes every flavor for a workspace member, and the features that let one flavor compile are the same in both builds.
    fn decide(
        library: bool,
        primary: bool,
        shipped: bool,
        requested: telar_project::BuildFlavor,
    ) -> Self {
        let artifact = match (library && !primary, shipped) {
            (false, _) => ArtifactOwner::Package,
            (true, false) => ArtifactOwner::PathLibrary,
            (true, true) => ArtifactOwner::ShippedLibrary,
        };
        let flavor = match artifact {
            ArtifactOwner::Package => requested,
            ArtifactOwner::PathLibrary | ArtifactOwner::ShippedLibrary => {
                telar_project::BuildFlavor::Plain
            }
        };
        Self { flavor, artifact }
    }
}

/// The flavor the package in `dir` is wired in, for a macro that reads its artifact beside the one that wires it.
fn wired_flavor(dir: &Path) -> Result<telar_project::BuildFlavor, telar_project::ManifestError> {
    let library = telar_project::TelarManifest::load(dir)?.telar.library;
    let shipped = telar_project::is_copied_by_cargo(dir);
    Ok(Wiring::decide(library, is_primary_package(), shipped, build_flavor()).flavor)
}

/// Whether the command names the package being compiled, rather than reaching it as a dependency.
fn is_primary_package() -> bool {
    std::env::var_os("CARGO_PRIMARY_PACKAGE").is_some()
}

/// The error a package is refused with before any of it is wired, ending with the sentence `cargo telar` tells it by: rustc goes on to resolve the crate without its modules, and only that sentence says why the errors it adds are no news.
fn refuse(message: impl std::fmt::Display) -> TokenStream2 {
    let message = format!("rsx: {message}\n{}", telar_protocol::NOTHING_WIRED);
    quote! { compile_error!(#message); }
}

/// Refuses an invocation that contradicts `[telar] theme`. Naming nothing is not a contradiction: the key is the declaration, and repeating it at every invocation is what the key exists to spare.
///
/// Nothing else in the build reads that key — the macro is handed the type directly — but everything that transpiles the same file *without* a macro to read does: the editor's live mirror and the golden harness both resolve the theme through `telar_transpiler::resolve_theme_type`, which answers with this key when it is set. Two answers means two different files generated from one source, and the last writer wins.
///
/// A library has no theme to agree on: its manifest may not declare one, every writer transpiles it against none, and its artifact records none. So an invocation naming one is refused rather than compared — it would be refused by the artifact anyway, under a message about re-running the CLI that no run could fix.
fn check_theme_agrees(
    telar: &telar_project::TelarSection,
    given: Option<&str>,
) -> Result<(), TokenStream2> {
    if telar.library
        && let Some(given) = given
    {
        return Err(refuse(format!(
            "this package is a `[telar] library`, so it cannot name a theme type: `{given}` would be one application's, and a library is compiled into applications whose theme types it cannot know. Drop the argument; a library's `$theme.x` reads the shared `ThemeTokens` tokens."
        )));
    }
    let Some(declared) = telar_project::theme_type_in_config(telar) else {
        return Ok(());
    };
    let Some(given) = given else {
        return Ok(());
    };
    if given == declared {
        return Ok(());
    }
    Err(refuse(format!(
        "telar.toml declares `theme = \"{declared}\"`, but this invocation names `{given}`. The editor and the golden snapshots resolve the theme from telar.toml, so a difference here generates two different files from one source: drop the argument, or make the two agree."
    )))
}

/// Which macro wires the package, which decides how firmly its catalog claims the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Invocation {
    /// `app!`: the application itself, whose catalog replaces any installed before it.
    App,
    /// `rsx_modules!`: one of possibly several crates an application links, whose catalog only fills an empty slot.
    Modules,
}

/// Installs the catalog an expansion wired as the process's, from a constructor that runs as the binary holding it loads.
///
/// At load rather than from a runner, because a runner is not the only way in: a unit test mounts the application's components with none, and a hot-reload dylib is a second image with its own copy of the i18n runtime, which only code inside it reaches. A constructor runs in each image, into that image's copy, before any of its code — so every load of a dylib installs the catalog it carries, and the slot never outlives the data it points at.
fn catalog_install(invocation: Invocation, module: &Ident) -> TokenStream2 {
    let install = match invocation {
        Invocation::App => quote! { ::telar::i18n::set_catalog },
        Invocation::Modules => quote! { ::telar::i18n::set_catalog_if_unset },
    };
    quote! {
        ::telar::__ctor::declarative::ctor! {
            #[ctor(unsafe, anonymous)]
            fn install_application_catalog() {
                #install(&self::#module::CATALOG);
            }
        }
    }
}

/// Installs the icon license notice an expansion compiled in as the process's, from a constructor that runs as the binary holding it loads.
///
/// The notice is text in the binary because a bundle cannot always carry a file beside it, and it is installed at load for the reason the catalog is: a unit test, a custom runner and each load of a hot-reload dylib all reach it without anyone passing it along, and the dylib's copy of the facade is the one its own `telar-icons` reads.
fn icon_licenses_install(notice_path: &str) -> TokenStream2 {
    quote! {
        ::telar::__ctor::declarative::ctor! {
            #[ctor(unsafe, anonymous)]
            fn install_application_icon_licenses() {
                ::telar::__install_icon_licenses(include_str!(#notice_path));
            }
        }
    }
}

struct TranspileOutput {
    include_stmts: TokenStream2,
    rerun_stmts: TokenStream2,
    preview_const_idents: Vec<TokenStream2>,
    flavor: telar_project::BuildFlavor,
    /// The crates `[telar.previews] include` names, as Rust names them.
    previews_include: Vec<Ident>,
}

/// The package an expansion compiles: where it is, what cargo calls it, and how it is wired.
struct Package {
    dir: PathBuf,
    name: String,
    wiring: Wiring,
}

/// One `.rsx` this crate has to wire, however its Rust got there.
struct WiredFile {
    rsx_path: PathBuf,
    /// Where the generated Rust sits, relative to the generated directory — the module path it is declared under.
    rel_out: PathBuf,
    previews: bool,
}

/// The files to wire, taken from `cargo telar transpile`'s artifact when it still answers for the sources on disk, and refused with the reason when it does not.
///
/// The artifact is never trusted on its word: [`telar_project::BuildIndex::for_build`] re-hashes every `.rsx` before a line of it is used, so a source edited since the CLI last ran is refused rather than compiled from the output of the run before.
fn wire_sources(
    package: &Package,
    theme_type_str: Option<&str>,
    prelude: &[telar_project::PreludeEntry],
    assets: &telar_project::AssetContext,
) -> Result<Vec<WiredFile>, TokenStream2> {
    let src_dir = package.dir.join("src");
    let sources = telar_project::find_rsx_files(&src_dir);
    // A package with no markup has nothing to attest to, so it is never asked for an artifact — `rsx_modules!()` in a crate that only wires an i18n catalog is exactly this.
    if sources.is_empty() {
        return Ok(Vec::new());
    }
    let flavor = package.wiring.flavor;
    let stale = match telar_project::BuildIndex::for_build(&telar_project::BuildRequest {
        package_dir: &package.dir,
        flavor,
        theme: theme_type_str,
        prelude,
        telar_version: ARTIFACT_TELAR_VERSION,
        assets,
    }) {
        Ok(index) => {
            return Ok(sources
                .into_iter()
                .filter_map(|rsx_path| {
                    let rel_out = telar_project::relative_output_path(&rsx_path, &src_dir)?;
                    let previews = index.entry_for(&rsx_path, &src_dir)?.previews;
                    Some(WiredFile {
                        rsx_path,
                        rel_out,
                        previews,
                    })
                })
                .collect());
        }
        Err(stale) => stale,
    };

    // The reason the CLI recorded outranks what is wrong with the index it could not replace: it is the one thing the macro cannot work out for itself, and "re-run the command" is a loop when the command is what failed. Only for the sources that are unchanged — an edit since may have fixed one, and once every one was edited the index's own reason is true again.
    if let Some(failure) = telar_project::read_build_failure(&package.dir, flavor) {
        let standing = failure.standing(&src_dir);
        if !standing.is_empty() {
            return Err(refuse(match failure.foreign_producer() {
                Some(producer) => format!(
                    "{producer} could not transpile `{}`, and it is not the build that goes with this telar, so what it refused may be right.\n{}",
                    package.name,
                    foreign_remedy(package)
                ),
                None => format!(
                    "`cargo telar transpile` could not transpile this package.\n{}\n{}",
                    standing
                        .iter()
                        .map(|refusal| refusal.message.as_str())
                        .collect::<Vec<_>>()
                        .join("\n"),
                    telar_project::refused_count(standing.len())
                ),
            }));
        }
    }
    Err(refuse_stale(package, &stale))
}

/// The commands that write a package's artifact, as an error message names them.
const BUILD_ROUTES: &str =
    "`cargo telar transpile`, or build through `cargo telar dev`/`check`/`build`/`test`";

const NO_CLI: &str = concat!(
    "No CLI? `cargo install cargo-telar --version ",
    env!("CARGO_PKG_VERSION"),
    "`"
);

/// Refuses a package whose transpiled `.rsx` cannot be wired: why, in the artifact's own words, and what whoever reads it can run about that.
///
/// This crate carries no transpiler on purpose, so it can only report, and running the same command again is no answer to every cause: an artifact another build of the CLI wrote is rewritten as it was by that build, and one that ships with a library is nobody's here to rewrite.
fn refuse_stale(package: &Package, stale: &telar_project::StaleBuild) -> TokenStream2 {
    use telar_project::{StaleBuild, Unusable};
    let name = &package.name;
    let owner = package.wiring.artifact;
    if *stale == StaleBuild::Missing {
        return refuse(match owner {
            ArtifactOwner::Package => format!(
                "this package has no transpiled `.rsx` — it is compiled by the CLI, not by rustc.\n\
                 Run {BUILD_ROUTES}.\n\
                 {NO_CLI}"
            ),
            ArtifactOwner::PathLibrary => format!(
                "`{name}` is a telar library, and it has no transpiled `.rsx` — it is compiled by the CLI, not by rustc.\n\
                 It is a dependency by path: run {BUILD_ROUTES}, here, in the package that depends on it.\n\
                 {NO_CLI}"
            ),
            ArtifactOwner::ShippedLibrary => format!(
                "`{name}` is a telar library, and its package carries no transpiled `.rsx`.\n\
                 Whoever packages `{name}` runs `cargo telar transpile` first and ships its `.telar/` directory with it."
            ),
        });
    }
    let what = match owner {
        ArtifactOwner::Package => "the `.telar/` of this package cannot be used".to_string(),
        ArtifactOwner::PathLibrary => {
            format!("`{name}` is a telar library, and its `.telar/` cannot be used")
        }
        ArtifactOwner::ShippedLibrary => {
            format!("`{name}` is a telar library, and the `.telar/` it ships cannot be used")
        }
    };
    let for_another_telar = matches!(stale, StaleBuild::Unusable(Unusable::TelarVersion { .. }));
    let remedy = match owner {
        _ if stale.is_foreign() => foreign_remedy(package),
        ArtifactOwner::Package => format!("Re-run {BUILD_ROUTES}."),
        ArtifactOwner::PathLibrary => format!(
            "It is a dependency by path: re-run {BUILD_ROUTES}, here, in the package that depends on it."
        ),
        ArtifactOwner::ShippedLibrary if for_another_telar => lockstep_remedy(name),
        ArtifactOwner::ShippedLibrary => format!(
            "Whoever packages `{name}` re-runs `cargo telar transpile` before packaging it."
        ),
    };
    refuse(format!("{what}: {stale}.\n{remedy}"))
}

/// What replaces an artifact another build of the CLI wrote: the CLI of this telar, not the one that wrote it.
fn foreign_remedy(package: &Package) -> String {
    let name = &package.name;
    let install = telar_project::Tool::Cli.install_own_command(ARTIFACT_TELAR_VERSION);
    match package.wiring.artifact {
        ArtifactOwner::Package => format!(
            "Transpile it with the cargo-telar of this telar: `{install} && cargo telar transpile`."
        ),
        ArtifactOwner::PathLibrary => format!(
            "It is a dependency by path, and every project that takes `{name}` from there shares its `.telar/`: another of them may have written it. Transpile it with the cargo-telar of this telar, here, in the package that depends on it, and use that one in each: `{install} && cargo telar transpile`."
        ),
        ArtifactOwner::ShippedLibrary => lockstep_remedy(name),
    }
}

/// For a library cargo copied the fix is the dependency's version: the artifact ships with the package, and nothing the consumer runs rewrites it.
fn lockstep_remedy(name: &str) -> String {
    format!(
        "A telar library ships its transpiled `.rsx` and is versioned in lockstep with telar: depend on the release of `{name}` made for telar {ARTIFACT_TELAR_VERSION}."
    )
}

/// Refuses a module tree that no longer matches the source tree. The macro writes nothing, so a Rust module added, moved or removed since the CLI last ran is something it can only report.
fn check_module_tree(
    package: &Package,
    tree: &telar_project::ModuleTree,
) -> Result<(), TokenStream2> {
    let Some(stale) = tree.first_difference() else {
        return Ok(());
    };
    // The tree of a package with no markup is only as good as the build that wrote it, which its index names.
    if let Err(unusable) = telar_project::check_build_index(
        &package.dir,
        package.wiring.flavor,
        ARTIFACT_TELAR_VERSION,
    ) {
        return Err(refuse_stale(
            package,
            &telar_project::StaleBuild::Unusable(unusable),
        ));
    }
    let shown = stale
        .strip_prefix(&package.dir)
        .unwrap_or(stale)
        .display()
        .to_string();
    let name = &package.name;
    Err(refuse(match (package.wiring.artifact, stale.exists()) {
        (ArtifactOwner::Package, true) => format!(
            "the module tree `cargo telar transpile` wrote for this package no longer matches `src/` (`{shown}` is out of date): a Rust module was added, moved or removed since.\n\
             Re-run {BUILD_ROUTES}."
        ),
        (ArtifactOwner::Package, false) => format!(
            "this package has no module tree (`{shown}` is missing) — it is written by the CLI, not by rustc.\n\
             Run {BUILD_ROUTES}.\n\
             {NO_CLI}"
        ),
        (ArtifactOwner::PathLibrary, _) => format!(
            "`{name}` is a telar library, and its module tree does not match its sources (`{shown}`).\n\
             It is a dependency by path: run {BUILD_ROUTES}, here, in the package that depends on it."
        ),
        (ArtifactOwner::ShippedLibrary, _) => format!(
            "`{name}` is a telar library, and the module tree it ships does not match its sources (`{shown}`).\n\
             Whoever packages `{name}` re-runs `cargo telar transpile` before packaging it, and ships its `.telar/` directories with it."
        ),
    }))
}

/// The expansion's view of its package, read from the environment cargo compiles it in, then wired by [`wire_package`].
fn transpile_project(
    invocation: Invocation,
    theme_type_str: Option<&str>,
) -> Result<TranspileOutput, TokenStream2> {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .map_err(|_| quote! { compile_error!("CARGO_MANIFEST_DIR not set"); })?;
    wire_package(
        manifest_dir,
        std::env::var("CARGO_PKG_NAME").unwrap_or_default(),
        is_primary_package(),
        build_flavor(),
        invocation,
        theme_type_str,
    )
}

/// Wires what `cargo telar transpile` produced for the package: every `.rsx`'s Rust as a `#[path] mod` where its file sits, the hand-written `.rs` module tree alongside it, the baked catalog — installed as the process's when the package is an application — and assets, and the `include_str!` triggers that re-run this on an edit. Nothing is re-exported: a component is reached by the path its file spells. Shared by `app!`, which then adds the runner, and `rsx_modules!`, which wires only. `Err` carries a `compile_error!` stream to emit.
///
/// Reads and never writes. The CLI produces every file this names, and it checks each against the sources before wiring it, so the package directory can be a registry copy no build may modify.
fn wire_package(
    manifest_dir: PathBuf,
    name: String,
    primary: bool,
    requested: telar_project::BuildFlavor,
    invocation: Invocation,
    theme_type_str: Option<&str>,
) -> Result<TranspileOutput, TokenStream2> {
    let manifest = telar_project::TelarManifest::load(&manifest_dir).map_err(refuse)?;
    let package = Package {
        name,
        wiring: Wiring::decide(
            manifest.telar.library,
            primary,
            telar_project::is_copied_by_cargo(&manifest_dir),
            requested,
        ),
        dir: manifest_dir,
    };
    let manifest_dir = &package.dir;

    // A hot-reload build emits different code for the same `.rsx`, so it has its own output dir: sharing one has the two flavors — and the analyzer's live mirror, which always writes the plain one — overwrite each other on every build, leaving each cargo unit permanently stale.
    let flavor = package.wiring.flavor;
    let generated_dir = telar_project::generated_dir(manifest_dir, flavor);

    let src_dir = manifest_dir.join("src");
    let assets =
        telar_project::AssetContext::load(manifest_dir, &manifest.telar, ARTIFACT_TELAR_VERSION);

    check_theme_agrees(&manifest.telar, theme_type_str)?;
    // The same order `telar_transpiler::resolve_theme_type` answers in, because the editor's mirror and the golden harness read the key and this is the only other thing that decides what a `use_theme` resolves against. Dropping the argument in favor of the key has to mean the key, not no theme at all.
    let declared_theme = telar_project::theme_type_in_config(&manifest.telar);
    let theme_type_str = declared_theme.as_deref().or(theme_type_str);

    let wired = wire_sources(&package, theme_type_str, manifest.telar.prelude(), &assets)?;

    let mut include_stmts = TokenStream2::new();
    let mut rerun_stmts = TokenStream2::new();
    let mut preview_const_idents: Vec<TokenStream2> = Vec::new();

    for file in &wired {
        let rsx_path_str = file.rsx_path.to_string_lossy().to_string();
        rerun_stmts.extend(quote! { const _: &str = include_str!(#rsx_path_str); });

        if file.previews {
            // The const lives inside the file's own module, so it is named by its path.
            let names = telar_project::utf8_components(&file.rel_out).map_err(|error| {
                refuse(telar_project::NotUtf8Path {
                    path: src_dir.join(error.path),
                })
            })?;
            let module_name = telar_project::module_name(&file.rsx_path).map_err(refuse)?;
            let component_name = telar_project::component_name(&file.rsx_path).map_err(refuse)?;
            let dirs = names.split_last().map_or(&[][..], |(_, dirs)| dirs);
            let module: Vec<Ident> = dirs
                .iter()
                .copied()
                .chain([module_name.as_str()])
                .map(|segment| Ident::new(segment, Span::call_site()))
                .collect();
            let name = preview_const_ident(&component_name);
            preview_const_idents.push(quote! { crate::#(#module)::*::#name });
        }
    }

    // The workspace's too: a theme or a prelude inherited from it changes what this package's generated code has to be, and only an expansion re-run against the new key can refuse the artifact written under the old one.
    for telar_toml in telar_project::TelarManifest::files(manifest_dir) {
        let telar_toml_str = telar_toml.to_string_lossy().to_string();
        rerun_stmts.extend(quote! { const _: &str = include_str!(#telar_toml_str); });
    }
    // Every invocation emits the same relative `include!`: the compiler resolves it against the file holding the call, which is the one thing here that knows where the macro was written. See `site_include_path` for what asking the macro instead cost.
    {
        let strays = telar_project::stray_placement_files(&src_dir);
        if !strays.is_empty() {
            let listed = strays
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(refuse(format!(
                "a module places its `.rsx` children from its own file, so this macro belongs in a crate root or a `mod.rs`, not in: {listed}"
            )));
        }
        check_module_tree(
            &package,
            &telar_project::ModuleTree::discover(
                &src_dir,
                &generated_dir,
                flavor.site_file_name(),
                manifest.telar.module_visibility(),
            ),
        )?;
        let include_path = telar_project::site_include_path(flavor);
        include_stmts.extend(quote! { include!(#include_path); });
    }

    // The catalog the CLI baked, wired exactly like the asset module. The macro neither discovers locale files nor parses one: an empty artifact is a project with no translations, and a missing one is a build that has not run the baker, which is `t!`'s error to report and not this pass's.
    let catalog = telar_project::CatalogContext::load(manifest_dir, ARTIFACT_TELAR_VERSION);
    if let Some(stale) = catalog.staleness() {
        return Err(refuse(stale));
    }
    if let Some(module_file) = catalog.module_file() {
        let path_str = module_file.to_string_lossy().to_string();
        let mod_ident = Ident::new(telar_project::I18N_MODULE, Span::call_site());
        include_stmts.extend(quote! {
            #[path = #path_str]
            #[allow(dead_code)]
            // A crate invokes this once per module owning `.rsx`, and each one loads this same file on purpose: `t!` resolves `crate::__rsx_i18n::CATALOG`, so the module has to exist wherever the catalog is baked.
            #[doc(hidden)]
            #[allow(clippy::duplicate_mod)]
            pub mod #mod_ident;
        });
        // A library's strings are the ones an application overrides: installed in the application's place, its catalog would hide the application's. An empty catalog is an application with no `locales/`, which has nothing to install.
        if !manifest.telar.library && !catalog.is_empty() {
            include_stmts.extend(catalog_install(invocation, &mod_ident));
        }
    }
    if let Some(index_file) = catalog.index_file() {
        let path_str = index_file.to_string_lossy().to_string();
        rerun_stmts.extend(quote! { const _: &str = include_str!(#path_str); });
    }
    // Editing a translation re-expands every `t!` in the crate, which is what makes the staleness check fire instead of the build quietly keeping last week's wording.
    for file in catalog.tracked_files() {
        let path_str = file.to_string_lossy().to_string();
        rerun_stmts.extend(quote! { const _: &str = include_str!(#path_str); });
    }

    // A library has no matrices of its own to install: an application lists its previews and resolves their names against its own table.
    if !manifest.telar.library {
        let install = preview_matrices::matrices_install(&manifest.telar.previews, invocation)
            .map_err(refuse)?;
        include_stmts.extend(install);
    }

    // A library's icons are in the notice of the application built with it, and a library installing its own would take the application's place.
    if !manifest.telar.library
        && let Some(notice_file) = telar_project::icon_notice_file(manifest_dir)
    {
        let path_str = notice_file.to_string_lossy().to_string();
        include_stmts.extend(icon_licenses_install(&path_str));
        rerun_stmts.extend(quote! { const _: &str = include_str!(#path_str); });
    }

    // The module every static `src:"…"` resolves into, wired like the i18n catalog. Declared only when the artifact is usable: against a stale or missing one the error belongs on the `.rsx` line naming the asset, which is where `AssetContext` puts it, not inside generated code nobody wrote.
    if let Some(module_file) = assets.module_file() {
        let path_str = module_file.to_string_lossy().to_string();
        let mod_ident = Ident::new(telar_project::ASSETS_MODULE, Span::call_site());
        include_stmts.extend(quote! {
            #[path = #path_str]
            #[allow(dead_code)]
            // A crate invokes this once per module owning `.rsx`, and each one loads this same file on purpose: a baked `src:"…"` resolves `crate::__rsx_assets::ASSET_…`, so the module has to exist wherever an asset is referenced. Which also means an invocation in a submodule declares it at `crate::that::module::__rsx_assets` and the reference does not resolve — a known limit, shared with `__rsx_i18n` below, and the reason both are invoked at the crate root.
            #[doc(hidden)]
            #[allow(clippy::duplicate_mod)]
            pub mod #mod_ident;
        });
    }

    // What makes cargo re-expand this macro when an asset or the index changes. A proc macro cannot emit `cargo:rerun-if-changed`, so without these an edited asset reaches nothing: the build kept compiling whatever was baked into the last expansion. `include_bytes!` for the assets themselves, since a PNG is not UTF-8.
    if let Some(index_file) = assets.index_file() {
        let path_str = index_file.to_string_lossy().to_string();
        rerun_stmts.extend(quote! { const _: &str = include_str!(#path_str); });
    }
    for asset_file in assets.tracked_files() {
        let path_str = asset_file.to_string_lossy().to_string();
        rerun_stmts.extend(quote! { const _: &[u8] = include_bytes!(#path_str); });
    }

    Ok(TranspileOutput {
        include_stmts,
        rerun_stmts,
        preview_const_idents,
        flavor,
        previews_include: manifest
            .telar
            .previews
            .include()
            .iter()
            .map(|entry| Ident::new(entry.crate_name(), Span::call_site()))
            .collect(),
    })
}

/// Transpile every `.rsx` file under `src/` and declare the module tree — what `app!` does, minus the winit runner. Use this in a crate that drives rsx through a **custom** `Platform` (e.g. a Wayland layer-shell backend) instead of the built-in desktop runner: invoke `telar::rsx_modules!()` at the crate root, then build your own `App` from the transpiled components and run it via `telar::backend::run_with_platform` / `telar::backend::run_multi_with_platform`. Pass a theme type — `rsx_modules!(MyTheme)` — if your `.rsx` calls `use_theme`; otherwise `rsx_modules!()`, which is also the only form a `[telar] library` may use: its `$theme` reads the shared `ThemeTokens`.
///
/// In an application crate it also installs the catalog the crate baked as the binary loads, unless one is installed already, so the one `app!` installs wins over it; a `[telar] library` never installs its own.
///
/// A `[telar] library` tests its previews through [`library_previews!`], written once at its crate root.
#[proc_macro]
pub fn rsx_modules(input: TokenStream) -> TokenStream {
    let theme_type_str = if input.is_empty() {
        None
    } else {
        match syn::parse::<syn::Path>(input) {
            Ok(path) => Some(telar_project::normalize_theme_path(
                &path.to_token_stream().to_string(),
            )),
            Err(e) => return e.to_compile_error().into(),
        }
    };
    let TranspileOutput {
        include_stmts,
        rerun_stmts,
        preview_const_idents,
        ..
    } = match transpile_project(Invocation::Modules, theme_type_str.as_deref()) {
        Ok(o) => o,
        Err(err) => return err.into(),
    };
    let preview_fn = previews_table(&preview_const_idents);
    quote! {
        #rerun_stmts
        #include_stmts
        #preview_fn
    }
    .into()
}

/// Tests a `[telar] library`'s previews under `cargo test`, the way an application's binary tests its own under `cargo telar test`: what `cargo telar test -p <library>` runs, since a library has no binary to start.
///
/// Write it once, at the crate root: `telar::library_previews!();`. In a build with previews it emits `#[cfg(test)] #[test] fn __telar_library_previews()`, which tests every preview `crate::telar_all_previews()` lists, the list an application including the library shows, against the faces the library's `telar.toml` declares. A package that is not a `[telar] library` is refused, since `cargo telar test` runs its binary instead.
#[proc_macro]
pub fn library_previews(input: TokenStream) -> TokenStream {
    if !input.is_empty() {
        return syn::Error::new_spanned(
            TokenStream2::from(input),
            "`library_previews!` takes no arguments",
        )
        .to_compile_error()
        .into();
    }
    let expansion = package_manifest().and_then(|(manifest_dir, manifest)| {
        library_previews_expansion(
            &manifest_dir,
            &manifest,
            std::env::var_os("CARGO_PRIMARY_PACKAGE").is_some(),
        )
    });
    match expansion {
        Ok(tokens) | Err(tokens) => tokens.into(),
    }
}

/// What `library_previews!` expands to in the package at `manifest_dir`, compiled as a package the command selected when `primary`; `Err` carries a `compile_error!` stream to emit.
fn library_previews_expansion(
    manifest_dir: &Path,
    manifest: &telar_project::TelarManifest,
    primary: bool,
) -> Result<TokenStream2, TokenStream2> {
    if !manifest.telar.library {
        let msg = "rsx: `library_previews!` tests the previews of a `[telar] library`, and this package is an application, whose previews `cargo telar test` tests by running its binary: remove the call";
        return Err(quote! { compile_error!(#msg); });
    }
    // A dependency never compiles its tests, and the faces it declares need not ship in its package.
    if !primary {
        return Ok(TokenStream2::new());
    }
    declared_fonts(manifest_dir, manifest).map(library_previews_test)
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;

/// The crate's `telar_all_previews`, listing its `.rsx` previews, inside `::telar::__previews!` so it exists exactly when the previews a crate writes in Rust do.
///
/// It is defined in a hidden module and glob-imported where the macro is called, so a crate with Rust previews defines its own `telar_all_previews` beside the call, which shadows this one, and lists the `.rsx` previews in it through `telar_rsx_previews()`. Every flavor emits the consts it names behind the same gate, so a library compiled as a dependency lists its `.rsx` previews too.
fn previews_table(consts: &[TokenStream2]) -> TokenStream2 {
    quote! {
        ::telar::__previews! {
            #[doc(hidden)]
            #[allow(dead_code)]
            pub mod __telar_previews {
                /// The previews this crate writes in `.rsx`.
                pub(crate) fn telar_rsx_previews() -> ::std::vec::Vec<::telar::preview::PreviewEntry> {
                    <[&[::telar::preview::PreviewEntry]]>::concat(&[#(#consts),*])
                }

                /// Every preview this crate carries, when it writes none in Rust.
                pub fn telar_all_previews() -> ::std::vec::Vec<::telar::preview::PreviewEntry> {
                    telar_rsx_previews()
                }
            }
            #[doc(hidden)]
            #[allow(unused_imports)]
            pub use __telar_previews::*;
        }
    }
}

/// The test `cargo telar test -p <library>` runs under `cargo test`: a library has no binary to start with `TELAR_TEST`, so its previews are tested from a unit test instead, against the faces it declares.
fn library_previews_test(fonts: TokenStream2) -> TokenStream2 {
    let name = Ident::new(telar_protocol::LIBRARY_TEST_NAME, Span::call_site());
    quote! {
        ::telar::__previews! {
            #[cfg(test)]
            #[test]
            fn #name() {
                ::telar::preview::test_run::__test_library(
                    crate::telar_all_previews(),
                    ::telar::AppConfig::default().with_fonts(#fonts),
                );
            }
        }
    }
}

/// The list an application shows, in the world they read: `setup`, the app's own, and the language its text is in, installed for whoever asks for the list, whether to run them, show them or mount them in a test. Then its own `telar_all_previews()`, then each `[telar.previews] include` crate's, in order. A crate that defines none fails to compile on its own name.
///
/// Each included crate is also named outside the gate, in every build: the package depends on it for these previews, and a build without them would otherwise leave the dependency unused.
fn app_previews_fn(setup: &syn::Block, includes: &[Ident]) -> TokenStream2 {
    quote! {
        #(use ::#includes as _;)*
        ::telar::__previews! {
            #[doc(hidden)]
            fn __telar_app_previews() -> ::std::vec::Vec<::telar::preview::PreviewEntry> {
                #setup
                ::telar::preview::host::speak_the_app_language();
                [telar_all_previews() #(, ::#includes::telar_all_previews())*].concat()
            }
        }
    }
}

/// `__telar_preview_shell`, the app `cargo telar preview` shows the previews in, defined only in a build with the preview host: the workshop's, named after the package as it is compiled, so a browser, with no environment to read the name from, shows it too.
///
/// A build with the host but no workshop is refused here, once, saying what adds it, rather than opening the previews in anything else.
fn preview_shell(package: &str, workshop: Option<&Ident>) -> TokenStream2 {
    let feature = telar_project::WORKSHOP_PACKAGE;
    let body = match workshop {
        None => {
            let message = format!(
                "`cargo telar preview` shows the previews in `{feature}`, which `{package}` does not declare: add it with `cargo add -p {package} {feature} --optional`"
            );
            quote! { ::core::compile_error!(#message) }
        }
        Some(krate) => {
            let message = format!(
                "this build has telar's preview host without `{package}`'s `{feature}` feature, which shows the previews: build it with `--features {feature}`, as `cargo telar preview` does"
            );
            quote! {
                #[cfg(feature = #feature)]
                let shell = ::#krate::WorkshopApp::new(entries).project_name(::core::env!("CARGO_PKG_NAME"));
                #[cfg(not(feature = #feature))]
                let shell = ::core::compile_error!(#message);
                shell
            }
        }
    };
    quote! {
        ::telar::__previews! {
            ::telar::__preview_host! {
                #[cfg(not(target_os = "android"))]
                #[doc(hidden)]
                fn __telar_preview_shell(
                    entries: ::std::vec::Vec<::telar::preview::PreviewEntry>,
                ) -> impl ::telar::App + 'static {
                    #body
                }
            }
        }
    }
}

/// The directory of the package being compiled and its `telar.toml`.
fn package_manifest() -> Result<(PathBuf, telar_project::TelarManifest), TokenStream2> {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .map_err(|_| quote! { compile_error!("CARGO_MANIFEST_DIR not set"); })?;
    let manifest = telar_project::TelarManifest::load(&manifest_dir).map_err(|e| {
        let msg = format!("rsx: {e}");
        quote! { compile_error!(#msg); }
    })?;
    Ok((manifest_dir, manifest))
}

/// The `AppIdentity` of the application `manifest`, the package's in `manifest_dir`, configures: the package's name and the id its installers are built under.
///
/// It holds an `include_str!` of each file it was read from, so a binary is compiled again when the id changes.
fn identity_expansion(
    manifest_dir: &Path,
    manifest: &telar_project::TelarManifest,
) -> Result<TokenStream2, TokenStream2> {
    if manifest.telar.library {
        return Err(quote! {
            compile_error!("a `[telar] library` is no application, so it has no identity: call `telar::identity!()` in the application's package, and take the `AppIdentity` as an argument here")
        });
    }
    let package = std::env::var("CARGO_PKG_NAME").unwrap_or_default();
    let id = manifest.telar.known_as(&package);
    let id = id.as_str();
    let files = telar_project::TelarManifest::files(manifest_dir)
        .into_iter()
        .map(|file| file.to_string_lossy().into_owned());
    Ok(quote! {
        {
            #(const _: &str = include_str!(#files);)*
            ::telar::AppIdentity::new(
                #package,
                ::telar::AppId::parse(#id).expect("checked as `telar.toml` was read"),
            )
        }
    })
}

/// The faces `[[telar.fonts]]` declares, as the `Vec<FontAsset>` a shaper loads: embedded, so a binary finds its faces wherever it is run from, and `include_bytes!` is also what makes cargo rebuild when a face changes.
///
/// Empty where nothing shapes glyphs. A browser build gets its faces from the page — a document through `@font-face`, a canvas by fetching the ones the page preloads — so embedding them there would ship each twice; a terminal has no typeface to choose. A family declared only as WOFF is a compile error where text is shaped natively, since only a browser can unpack one.
fn declared_fonts(
    manifest_dir: &Path,
    manifest: &telar_project::TelarManifest,
) -> Result<TokenStream2, TokenStream2> {
    let mut assets = Vec::new();
    for font in manifest.telar.fonts.iter().filter(|f| f.format().is_sfnt()) {
        let path = font.path(manifest_dir);
        if !path.is_file() {
            let msg = format!(
                "rsx: telar.toml declares the font {:?} at {}, which is not a file",
                font.family,
                path.display()
            );
            return Err(quote! { compile_error!(#msg); });
        }
        assets.push(font_asset_tokens(font, &path));
    }
    let unshapable = families_without_sfnt_face(&manifest.telar.fonts).map(|family| {
        let msg = format!(
            "rsx: the font {family:?} is declared only as WOFF, which the native shaper cannot read; add a TTF or OTF face"
        );
        quote! {
            #[cfg(not(target_arch = "wasm32"))]
            const _: () = if ::telar::SHAPES_TEXT {
                ::core::panic!("{}", #msg);
            };
        }
    });
    Ok(quote! {{
        #(#unshapable)*
        #[cfg(not(target_arch = "wasm32"))]
        let fonts: ::std::vec::Vec<::telar::FontAsset> = if ::telar::SHAPES_TEXT {
            ::std::vec![#(#assets),*]
        } else {
            ::std::vec::Vec::new()
        };
        #[cfg(target_arch = "wasm32")]
        let fonts: ::std::vec::Vec<::telar::FontAsset> = ::std::vec::Vec::new();
        fonts
    }})
}

fn families_without_sfnt_face(
    fonts: &[telar_project::FontDeclaration],
) -> impl Iterator<Item = &str> {
    let mut seen = std::collections::BTreeSet::new();
    fonts
        .iter()
        .map(|font| font.family.as_str())
        .filter(move |family| seen.insert(*family))
        .filter(|family| {
            !fonts
                .iter()
                .any(|f| f.family == *family && f.format().is_sfnt())
        })
}

fn font_asset_tokens(font: &telar_project::FontDeclaration, path: &Path) -> TokenStream2 {
    let path = path.to_string_lossy().to_string();
    let family = &font.family;
    let weight = font
        .weight()
        .expect("checked when the manifest was read")
        .map(|weight| {
            let (min, max) = (weight.min(), weight.max());
            quote! {
                .with_weight(::telar::FontWeight::range(#min, #max).expect("checked when the manifest was read"))
            }
        });
    let style = Ident::new(
        match font.style {
            telar_project::FontStyleDeclaration::Normal => "Normal",
            telar_project::FontStyleDeclaration::Italic => "Italic",
            telar_project::FontStyleDeclaration::Oblique => "Oblique",
        },
        Span::call_site(),
    );
    let axes = font.axis_tags().map(|([a, b, c, d], min, max)| {
        quote! { .with_axis(::telar::FontAxis::new([#a, #b, #c, #d], #min, #max)) }
    });
    quote! {
        ::telar::FontAsset::embedded(include_bytes!(#path))
            .named(#family)
            #weight
            .with_style(::telar::FontStyle::#style)
            #(#axes)*
    }
}
