//! What the docs page of a built-in tag is generated from: [`BuiltinTag`], written into the entries of the previews named after one.

/// A built-in tag as its docs page shows it, from the table the transpiler checks its attributes against.
///
/// Built with [`BuiltinTag::new`], so a generated one stays a `static` and a field added later is not a breaking change.
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
pub struct BuiltinTag {
    /// The tag as a view writes it.
    pub name: &'static str,
    /// What the tag is for.
    pub doc: &'static str,
    /// The attributes the tag takes.
    pub attributes: &'static [BuiltinAttribute],
}

impl BuiltinTag {
    /// The tag `name`, what it is for and the attributes it takes.
    pub const fn new(
        name: &'static str,
        doc: &'static str,
        attributes: &'static [BuiltinAttribute],
    ) -> Self {
        Self {
            name,
            doc,
            attributes,
        }
    }
}

/// One attribute of a built-in tag, as its row in the docs shows it.
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
pub struct BuiltinAttribute {
    /// The key.
    pub name: &'static str,
    /// What its value is written as.
    pub takes: &'static str,
    /// What it does.
    pub doc: &'static str,
}

impl BuiltinAttribute {
    /// The attribute `name`, what its value is written as and what it does.
    pub const fn new(name: &'static str, takes: &'static str, doc: &'static str) -> Self {
        Self { name, takes, doc }
    }
}
