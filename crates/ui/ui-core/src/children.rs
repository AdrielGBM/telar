//! [`Children`], [`Template`], [`use_context`] and [`use_membership`]: the content a caller hands a component as a recipe it builds where it places it, with a value of its own for a template, and the [`Context`] or [`Membership`] a parent provides to what it builds.

use std::any::{Any, TypeId};
use std::rc::Rc;

use rustc_hash::FxHashMap;

use geometry_core::BorderRadius;
use layout_core::{LayoutError, NodeId};
use platform_core::Event;
use reactive_core::{OwnerId, context_provided_here, owner_in_force};
use services_core::{AsContext, AsMembership, Provided};
use ui_tree::{Component, EventResult, RenderNode};

use crate::layout_item::{Child, LayoutItem, build_owned, make_child};

/// Content a caller hands a component, **not yet built**: the type of every prop that takes markup, the body a component places as `children` and a named place such as `header` alike.
///
/// The difference between the recipe and the list it makes is the whole of what a compound component needs, and it comes from one fact about how a tree is assembled here: a child is an argument, so it is constructed *before* the parent it is passed to. A `Select.Item` that wanted to know which select it belongs to, what is currently chosen, or what to call when it is picked, was asking a question about something that did not exist yet.
///
/// Handed the recipe instead, the parent builds its context first and then runs the recipe inside it, so a child reaches the parent through [`use_context`](crate::use_context) rather than through props threaded down by hand. The recipe is `Fn`, not `FnOnce`, for a second reason that is not theoretical: a dropdown rebuilds its rows every time the panel opens, so the children have to be makeable more than once.
///
/// A group whose children claim a place in it, as a toolbar's items do, provides a [`Membership`] with [`build_with_membership`](Self::build_with_membership) instead, which each reads with [`use_membership`], and a member builds what its own slots hold with [`without_membership`](Self::without_membership), outside the group it joined.
///
/// The children see whatever is in force where the recipe runs — a [`provide_theme`](crate::provide_theme) scope, a context, anything an owner above provides — exactly as a child written inline there would. That is why a `children` placeholder builds its recipe where it stands rather than once up front.
///
/// The default is no recipe at all, which is what a component's children prop holds when its caller handed it none: it builds nothing, and [`is_handed`](Self::is_handed) tells it apart from a recipe the caller wrote, without building either.
#[derive(Clone, Default)]
pub struct Children(Option<Rc<Recipe>>);

type Recipe = dyn Fn() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>;

impl Children {
    /// Children built by calling `build` each time a parent needs them.
    pub fn new(
        build: impl Fn() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> + 'static,
    ) -> Self {
        Self(Some(Rc::new(build)))
    }

    /// A recipe that builds one item, the same as [`Children::new`] over `Ok(vec![build()?])`.
    pub fn one(build: impl Fn() -> Result<Box<dyn LayoutItem>, LayoutError> + 'static) -> Self {
        Self::new(move || Ok(vec![build()?]))
    }

    /// Builds the children under the current owner, so they see the theme and contexts in force where this is called. What a `children` placeholder runs where it stands, once per placement.
    pub fn build(&self) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
        match &self.0 {
            Some(recipe) => recipe(),
            None => Ok(Vec::new()),
        }
    }

    /// Whether the call handed a recipe, which a `children` placeholder with a body of its own places in that body's stead. A recipe that turns out to build nothing still counts: the call said what goes there.
    pub fn is_handed(&self) -> bool {
        self.0.is_some()
    }

    /// Builds the children with `context` visible to every one of them, and to anything they build in turn.
    ///
    /// The scope is nested, so a select inside a select's own row shadows the outer one rather than colliding with it. It does not close when this returns: each child is mounted under the owner that provides it, so the context is still in force when the child draws or one of its handlers fires later.
    pub fn build_with<T: Context>(
        &self,
        context: T,
    ) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
        within(context, || self.build())
    }

    /// Builds the children as members of a group, with `membership` visible through [`use_membership`] to every one of them and to anything they build in turn, except content drawn apart from where it is declared: see [`Membership`].
    ///
    /// Nested like [`build_with`](Self::build_with): a group inside a member of another group of the same type shadows it, while memberships of other types stay in force.
    pub fn build_with_membership<T: Membership>(
        &self,
        membership: T,
    ) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
        within(Memberships::current().with(membership), || self.build())
    }

    /// The same recipe, built where no membership of type `T` is in force while every other membership and every context still is: what a member of a group builds the content of its own slots with, so a control a caller sets there is no member of that group too.
    ///
    /// A recipe not handed stays one not handed, and where no membership of type `T` is in force the recipe builds as it would anywhere.
    pub fn without_membership<T: Membership>(&self) -> Self {
        let Some(recipe) = self.0.clone() else {
            return Self(None);
        };
        Self::new(move || {
            let memberships = Memberships::current();
            match memberships.get::<T>() {
                Some(_) => within(memberships.without::<T>(), || recipe()),
                None => recipe(),
            }
        })
    }
}

/// Content a caller hands a component as a recipe of one value, **not yet built**: what a row of a list or a tree draws, written once and built for each row the component shows, with that row's value.
///
/// [`Children`] with an argument: the component decides when to build it, how many times and with which value, and builds it where it places it, so what it builds sees the theme and contexts in force there. In `.rsx` a call fills a prop of this type with children that name the value they are built from with `with:`, `row slot:"row" with:node`, and the component places it with `children props.row with:value`.
///
/// The default is no recipe at all, which a component tells apart with [`is_handed`](Self::is_handed) to draw something of its own in its place.
pub struct Template<T>(Option<Rc<TemplateRecipe<T>>>);

type TemplateRecipe<T> = dyn Fn(T) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>;

impl<T> Clone for Template<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Template<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: 'static> Template<T> {
    /// A recipe building what `build` makes of each value it is handed.
    pub fn new(
        build: impl Fn(T) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> + 'static,
    ) -> Self {
        Self(Some(Rc::new(build)))
    }

    /// A recipe that builds one item, the same as [`Template::new`] over `Ok(vec![build(value)?])`.
    pub fn one(build: impl Fn(T) -> Result<Box<dyn LayoutItem>, LayoutError> + 'static) -> Self {
        Self::new(move |value| Ok(vec![build(value)?]))
    }

    /// Builds what the recipe makes of `value` under the current owner, so it sees the theme and contexts in force where this is called. Nothing when the call handed no recipe.
    pub fn build(&self, value: T) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
        match &self.0 {
            Some(recipe) => recipe(value),
            None => Ok(Vec::new()),
        }
    }

    /// The same recipe, with the handlers written straight in it belonging to the component this is called in rather than to whatever builds it: for content that goes as one of its controls is pressed, a notice's action, whose work would otherwise end there. What the recipe builds still belongs to where it is built, and so do the handlers written inside a branch or a component of it.
    pub fn handled_here(self) -> Self {
        let (Some(recipe), Some(writer)) = (self.0.clone(), owner_in_force()) else {
            return self;
        };
        Self::new(move |value| within(HandledBy(writer), || recipe(value)))
    }

    /// Whether the call handed a recipe, which a component draws in place of what it would draw itself.
    pub fn is_handed(&self) -> bool {
        self.0.is_some()
    }

    /// [`build`](Self::build) with `context` visible to what it builds, as [`Children::build_with`].
    pub fn build_with<C: Context>(
        &self,
        value: T,
        context: C,
    ) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
        within(context, || self.build(value))
    }

    /// [`build`](Self::build) with what it builds made members of a group, as [`Children::build_with_membership`].
    pub fn build_with_membership<M: Membership>(
        &self,
        value: T,
        membership: M,
    ) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
        within(Memberships::current().with(membership), || {
            self.build(value)
        })
    }
}

/// An ordinary context: a value a parent provides with [`Children::build_with`] and every child reads with [`use_context`], content drawn apart from where it is declared included.
///
/// Derived with `#[derive(Context)]` on a `Clone` type, or written as the [`Provided`] impl that derive writes:
///
/// ```
/// use services_core::{AsContext, Provided};
/// use telar_ui_core::{Children, use_context};
///
/// #[derive(Clone)]
/// struct Locale(&'static str);
/// impl Provided for Locale {
///     type Kind = AsContext;
/// }
///
/// let rows = Children::new(|| Ok(Vec::new()));
/// let _ = rows.build_with(Locale("en"));
/// let _ = use_context::<Locale>();
/// ```
///
/// A [`Membership`] or a [`Service`](services_core::Service) is no context, so providing or reading one as a context does not compile:
///
/// ```compile_fail,E0271
/// use services_core::{AsMembership, Provided};
/// use telar_ui_core::Children;
///
/// #[derive(Clone)]
/// struct Toolbar;
/// impl Provided for Toolbar {
///     type Kind = AsMembership;
/// }
///
/// let _ = Children::new(|| Ok(Vec::new())).build_with(Toolbar);
/// ```
///
/// ```compile_fail,E0271
/// use services_core::{AsMembership, Provided};
/// use telar_ui_core::use_context;
///
/// #[derive(Clone)]
/// struct Toolbar;
/// impl Provided for Toolbar {
///     type Kind = AsMembership;
/// }
///
/// let _ = use_context::<Toolbar>();
/// ```
///
/// ```compile_fail,E0271
/// use services_core::{AsService, Provided};
/// use telar_ui_core::use_context;
///
/// #[derive(Clone)]
/// struct Desk(u8);
/// impl Provided for Desk {
///     type Kind = AsService;
/// }
///
/// let _ = use_context::<Desk>();
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a context",
    note = "derive `Context` for it to provide it with `build_with` and read it with `use_context`; a membership is provided with `build_with_membership` and read with `use_membership`, and a service with `provide` and `try_inject`"
)]
pub trait Context: Provided<Kind = AsContext> + Clone {}

impl<T: Provided<Kind = AsContext> + Clone> Context for T {}

/// A context that says which group a box belongs to — a toolbar, a row of joined controls — rather than what it is drawn or run with.
///
/// Provided with [`Children::build_with_membership`] and read with [`use_membership`]. It differs from an ordinary [`Context`] in one place: content drawn apart from where it is declared, an overlay's or a fixed layer's, is built where no membership is in force, so a menu, a popover, a dialog or a tooltip opened from a toolbar button, and a layer declared inside a toolbar, hold controls that are not members of that toolbar, while the theme, the locale and every ordinary context still reach them. What a member holds in slots of its own is built outside the one group it joined, through [`Children::without_membership`], so a control a caller sets there is no second member of that group.
///
/// Derived with `#[derive(Membership)]` on a `Clone` type, or written as the [`Provided`] impl that derive writes. A [`Context`] is no membership, so providing or reading one as a membership does not compile:
///
/// ```compile_fail,E0271
/// use services_core::{AsContext, Provided};
/// use telar_ui_core::Children;
///
/// #[derive(Clone)]
/// struct Locale(&'static str);
/// impl Provided for Locale {
///     type Kind = AsContext;
/// }
///
/// let _ = Children::new(|| Ok(Vec::new())).build_with_membership(Locale("en"));
/// ```
///
/// ```compile_fail,E0271
/// use services_core::{AsContext, Provided};
/// use telar_ui_core::use_membership;
///
/// #[derive(Clone)]
/// struct Locale(&'static str);
/// impl Provided for Locale {
///     type Kind = AsContext;
/// }
///
/// let _ = use_membership::<Locale>();
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a membership",
    note = "derive `Membership` for it to provide it with `build_with_membership` and read it with `use_membership`; a context is provided with `build_with` and read with `use_context`, and a service with `provide` and `try_inject`"
)]
pub trait Membership: Provided<Kind = AsMembership> + Clone {}

impl<T: Provided<Kind = AsMembership> + Clone> Membership for T {}

/// Every membership in force, by type. One value rather than a context per type, so an overlay or a fixed layer can leave all of them behind at once without knowing which exist.
#[derive(Clone, Default)]
struct Memberships(Rc<FxHashMap<TypeId, Rc<dyn Any>>>);

impl Memberships {
    fn current() -> Self {
        reactive_core::with_context::<Held<Memberships>, _>(|held| held.0.clone())
            .unwrap_or_default()
    }

    fn with<T: Membership>(self, membership: T) -> Self {
        let mut held = (*self.0).clone();
        held.insert(TypeId::of::<T>(), Rc::new(membership));
        Self(Rc::new(held))
    }

    fn without<T: Membership>(self) -> Self {
        let mut held = (*self.0).clone();
        held.remove(&TypeId::of::<T>());
        Self(Rc::new(held))
    }

    fn get<T: Membership>(&self) -> Option<T> {
        self.0.get(&TypeId::of::<T>())?.downcast_ref::<T>().cloned()
    }
}

/// Builds `build` where no [`Membership`] is in force, mounting what it built there, as an overlay's or a fixed layer's content is.
pub(crate) fn outside_memberships(
    build: impl FnOnce() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    within(Memberships::default(), build)
}

/// Whom the handlers written straight under the owner providing it belong to: see [`Template::handled_here`].
struct HandledBy(OwnerId);

/// The owner a handler written right now belongs to.
pub(crate) fn handler_owner() -> Option<OwnerId> {
    match context_provided_here::<Held<HandledBy>>() {
        true => reactive_core::with_context(|by: &Held<HandledBy>| by.0.0),
        false => owner_in_force(),
    }
}

/// What a context or the memberships in force are stored as on an owner: a type of this module's own, so neither is found but through [`use_context`] and [`use_membership`].
struct Held<T>(T);

/// Runs `build` under a fresh owner that provides `context`, and mounts each child it built under that owner.
fn within<T: 'static>(
    context: T,
    build: impl FnOnce() -> Result<Vec<Box<dyn LayoutItem>>, LayoutError>,
) -> Result<Vec<Box<dyn LayoutItem>>, LayoutError> {
    let nodes = crate::context::record_nodes();
    let (built, owner) = build_owned(|| {
        reactive_core::provide_context(Held(context));
        build()
    })?;
    nodes.keep();
    Ok(built
        .into_iter()
        .map(|item| Box::new(InContext::mount(owner, item)) as Box<dyn LayoutItem>)
        .collect())
}

/// A child mounted under the owner that provided its context, rather than under the container it is placed in, so it draws and takes events with that context in force, as a [`provide_theme`](crate::provide_theme) does for its theme. Adds no layout node.
struct InContext {
    child: Child,
}

impl InContext {
    fn mount(owner: OwnerId, item: Box<dyn LayoutItem>) -> Self {
        Self {
            child: reactive_core::with_owner(Some(owner), || make_child(item)),
        }
    }
}

impl LayoutItem for InContext {
    fn layout_node(&self) -> NodeId {
        self.child.node()
    }

    fn occludes(&self) -> bool {
        self.child
            .item
            .try_borrow()
            .map(|item| item.occludes())
            .unwrap_or(true)
    }

    fn painted_radius(&self) -> BorderRadius {
        self.child.painted_radius()
    }
}

impl Component for InContext {
    fn view(&self) -> RenderNode {
        self.child.boundary()
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        self.child.deliver(event)
    }

    fn debug_name(&self) -> &'static str {
        "InContext"
    }
}

/// The nearest enclosing value of type `T` that a parent provided, or `None` outside any such parent.
///
/// The read half of [`Children::build_with`]. `None` is the honest answer for a piece used on its own — an item outside any menu — and a compound component's pieces should say so rather than panicking, since the call site that made the mistake is markup, not Rust.
pub fn use_context<T: Context>() -> Option<T> {
    reactive_core::with_context::<Held<T>, _>(|held| held.0.clone())
}

/// The group of type `T` the nearest enclosing [`Children::build_with_membership`] made this a member of, or `None` outside any such group and inside an overlay's or a fixed layer's content.
pub fn use_membership<T: Membership>() -> Option<T> {
    reactive_core::with_context::<Held<Memberships>, _>(|held| held.0.get::<T>()).flatten()
}

#[cfg(test)]
#[path = "children.test.rs"]
mod tests;
