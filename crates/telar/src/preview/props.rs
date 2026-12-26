//! The props metadata a preview's docs and controls are generated from, written by `#[derive(Props)]` through [`HasPropsSchema`].

use super::ControlKind;

/// A props struct the workshop can describe. `#[derive(Props)]` implements it in a build with previews, so naming it is how a preview points at its component's props: `.props(<ButtonProps as HasPropsSchema>::schema)`.
pub trait HasPropsSchema {
    /// The schema describing these props.
    fn schema() -> &'static PropsSchema;
}

/// A component's props, as its docs and controls see them.
///
/// Built with [`PropsSchema::new`] and the `const` setters, so a generated schema stays a `static` and a field added later is not a breaking change.
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
pub struct PropsSchema {
    /// The props type's name.
    pub name: &'static str,
    /// What the component says of itself: the doc comment of its function where that is in the file of its props type, or the props type's own. A link to another item of its crate is left as the name alone.
    pub doc: &'static str,
    /// In declaration order.
    pub fields: &'static [PropField],
}

impl PropsSchema {
    /// A schema for the props type `name`, with its component's doc, that lists no fields yet.
    pub const fn new(name: &'static str, doc: &'static str) -> Self {
        Self {
            name,
            doc,
            fields: &[],
        }
    }

    /// This schema with `fields` as its props.
    pub const fn fields(self, fields: &'static [PropField]) -> Self {
        Self { fields, ..self }
    }

    /// The prop called `name`, when there is one.
    pub fn field(&self, name: &str) -> Option<&'static PropField> {
        self.fields.iter().find(|field| field.name == name)
    }
}

/// One prop: what its row in the docs shows, and the control a preview arg feeding it gets.
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
pub struct PropField {
    /// The prop's name.
    pub name: &'static str,
    /// The type as the struct declares it.
    pub ty: &'static str,
    /// `#[props(doc = "…")]`, or else the field's doc comment, a link to another item of its crate left as the name alone.
    pub doc: &'static str,
    /// What the prop holds when the builder is not given it.
    pub default: PropDefault,
    /// `#[props(into)]`: the setter takes anything that converts into [`Self::ty`].
    pub into: bool,
    /// `#[props(some)]`: the field is an `Option` and the setter takes what it holds.
    pub some: bool,
    /// The type's control, refined by `#[props(control = …)]`. A fn rather than a value because the probe that names it is not `const`. `None` for a prop whose type names a parameter of a generic props struct, which one schema serving every instance cannot name: the value an arg holds says its control.
    pub control: Option<fn() -> ControlKind>,
}

impl PropField {
    /// A required prop, until [`Self::default`] says otherwise.
    pub const fn new(name: &'static str, ty: &'static str, control: fn() -> ControlKind) -> Self {
        Self {
            name,
            ty,
            doc: "",
            default: PropDefault::Required,
            into: false,
            some: false,
            control: Some(control),
        }
    }

    /// A required prop whose type names a parameter of its generic props struct, so the schema names no control for it.
    pub const fn generic(name: &'static str, ty: &'static str) -> Self {
        Self {
            name,
            ty,
            doc: "",
            default: PropDefault::Required,
            into: false,
            some: false,
            control: None,
        }
    }

    /// This prop with `doc` as its description.
    pub const fn doc(self, doc: &'static str) -> Self {
        Self { doc, ..self }
    }

    /// This prop with `default` as what it holds when not set.
    pub const fn default(self, default: PropDefault) -> Self {
        Self { default, ..self }
    }

    /// This prop with its setter taking anything that converts into its type.
    pub const fn takes_into(self) -> Self {
        Self { into: true, ..self }
    }

    /// This prop with its setter taking what the `Option` field holds.
    pub const fn takes_some(self) -> Self {
        Self { some: true, ..self }
    }

    /// Whether the builder needs the prop set before it can build.
    pub const fn is_required(&self) -> bool {
        matches!(self.default, PropDefault::Required)
    }

    /// The control a preview arg feeding this prop gets, `None` where the prop's type is a parameter of its props struct and the arg's own value decides.
    pub fn control(&self) -> Option<ControlKind> {
        self.control.map(|control| control())
    }
}

/// What a prop holds when the builder is not given it.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropDefault {
    /// Nothing: the builder has no `build` until it is set.
    Required,
    /// `#[props(default)]`: the type's `Default`.
    TypeDefault,
    /// `#[props(default = expr)]`, as the expression's source text.
    Expr(&'static str),
}
