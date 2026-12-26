//! What a props struct declares, read from its Rust: the one reading of `#[props(…)]` that the derive builds from and that `cargo telar docs` describes a component by.

use proc_macro2::TokenStream;
use quote::{ToTokens, quote};
use syn::ext::IdentExt;
use syn::{Attribute, Expr, ExprLit, Ident, Lit, Meta, Type};

/// One prop as its field declares it.
pub struct PropDeclaration {
    /// The field's name.
    pub name: Ident,
    /// The field's type.
    pub ty: Type,
    /// `None` for a required prop. `Some(None)` for `#[props(default)]`, `Some(Some(expr))` for `#[props(default = expr)]`.
    pub default: Option<Option<Expr>>,
    /// `#[props(into)]`: the setter takes `impl Into<T>` rather than `T`.
    pub into: bool,
    /// `#[props(some)]`: the field is `Option<Inner>` and the setter takes the `Inner`.
    pub some: bool,
    /// `#[props(retypes)]`: setting this prop changes the type parameter with a default that its type names to the type of the value set.
    pub retypes: bool,
    /// `#[props(doc = …)]`, or else the field's doc comment.
    pub doc: Doc,
    /// `#[props(control = …)]`, as written.
    pub control: Option<Expr>,
    /// `#[props(excludes(a, b))]`: props that cannot be set together with this one.
    pub excludes: Vec<Ident>,
}

impl PropDeclaration {
    /// Reads a field, or an argument of a `#[component]`, and its `#[props(…)]`: `default`, `default = expr`, `into`, `some`, `retypes`, `doc = "…"`, `control = …` and `excludes(…)`, in any combination and across any number of attributes. No attribute at all means a required prop whose setter takes its type exactly.
    pub fn read(name: &Ident, ty: &Type, attrs: &[Attribute]) -> Result<Self, syn::Error> {
        let key = name.unraw().to_string();
        if let Some(does) = crate::call_keys::kept_by_the_call(&key) {
            return Err(syn::Error::new(
                name.span(),
                format!(
                    "a component takes no prop named `{key}`: `{key}:` on a call {does}, so it never reaches a prop; name this one for what it means to the component"
                ),
            ));
        }
        let mut prop = Self {
            name: name.clone(),
            ty: ty.clone(),
            default: None,
            into: false,
            some: false,
            retypes: false,
            doc: Doc::of(attrs),
            control: None,
            excludes: Vec::new(),
        };
        for attr in attrs.iter().filter(|attr| attr.path().is_ident("props")) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("into") {
                    prop.into = true;
                } else if meta.path.is_ident("some") {
                    prop.some = true;
                } else if meta.path.is_ident("retypes") {
                    prop.retypes = true;
                } else if meta.path.is_ident("default") {
                    prop.default = Some(match meta.input.peek(syn::Token![=]) {
                        true => Some(meta.value()?.parse::<Expr>()?),
                        false => None,
                    });
                } else if meta.path.is_ident("doc") {
                    prop.doc = Doc::written(meta.value()?.parse::<Expr>()?);
                } else if meta.path.is_ident("control") {
                    prop.control = Some(meta.value()?.parse::<Expr>()?);
                } else if meta.path.is_ident("excludes") {
                    meta.parse_nested_meta(|excluded| {
                        let ident = excluded
                            .path
                            .get_ident()
                            .cloned()
                            .ok_or_else(|| excluded.error("`excludes` names props"))?;
                        prop.excludes.push(ident);
                        Ok(())
                    })?;
                } else {
                    return Err(meta.error(
                        "the prop attributes are `default`, `into`, `some`, `retypes`, `doc`, `control` and `excludes`",
                    ));
                }
                Ok(())
            })?;
        }
        Ok(prop)
    }

    /// Whether a call that leaves the prop out does not compile.
    pub fn is_required(&self) -> bool {
        self.default.is_none()
    }
}

/// A doc text as its attributes write it: literal lines, and any computed one (`#[doc = include_str!(…)]`) as the expression it is.
#[derive(Clone, Default)]
pub struct Doc(Vec<DocPiece>);

#[derive(Clone)]
enum DocPiece {
    Text(String),
    Computed(Box<Expr>),
}

impl Doc {
    /// The doc of whatever `attrs` stand on, its lines without the indentation they share.
    pub fn of(attrs: &[Attribute]) -> Self {
        let mut pieces: Vec<DocPiece> = Vec::new();
        for attr in attrs.iter().filter(|attr| attr.path().is_ident("doc")) {
            let Meta::NameValue(pair) = &attr.meta else {
                continue;
            };
            match (literal(&pair.value), pieces.last_mut()) {
                (Some(line), Some(DocPiece::Text(text))) => {
                    text.push('\n');
                    text.push_str(&line);
                }
                (Some(line), _) => pieces.push(DocPiece::Text(line)),
                (None, _) => pieces.push(DocPiece::Computed(Box::new(pair.value.clone()))),
            }
        }
        Self::dedented(pieces)
    }

    fn dedented(mut pieces: Vec<DocPiece>) -> Self {
        let written: Vec<String> = pieces
            .iter()
            .filter_map(|piece| match piece {
                DocPiece::Text(text) => Some(text.clone()),
                DocPiece::Computed(_) => None,
            })
            .collect();
        let lines: Vec<&str> = written.iter().flat_map(|text| text.split('\n')).collect();
        let mut dedented = crate::text::dedent(&lines).into_iter();
        let last = pieces.len().saturating_sub(1);
        for (index, piece) in pieces.iter_mut().enumerate() {
            let DocPiece::Text(text) = piece else {
                continue;
            };
            let count = text.split('\n').count();
            let joined = dedented.by_ref().take(count).collect::<Vec<_>>().join("\n");
            *text = match (index == 0, index == last) {
                (true, true) => joined.trim(),
                (true, false) => joined.trim_start(),
                (false, true) => joined.trim_end(),
                (false, false) => joined.as_str(),
            }
            .to_string();
        }
        Self(pieces)
    }

    fn written(expr: Expr) -> Self {
        Self(vec![match literal(&expr) {
            Some(text) => DocPiece::Text(text.trim().to_string()),
            None => DocPiece::Computed(Box::new(expr)),
        }])
    }

    /// The part of the doc written out where it stands, without what only the compiler can compute.
    pub fn text(&self) -> String {
        self.0
            .iter()
            .filter_map(|piece| match piece {
                DocPiece::Text(text) => Some(text.as_str()),
                DocPiece::Computed(_) => None,
            })
            .collect::<String>()
            .trim()
            .to_string()
    }
}

impl ToTokens for Doc {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        let pieces = self.0.iter().map(|piece| match piece {
            DocPiece::Text(text) => text.to_token_stream(),
            DocPiece::Computed(expr) => expr.to_token_stream(),
        });
        tokens.extend(match self.0.len() {
            0 => quote! { "" },
            1 => pieces.collect(),
            _ => quote! { ::core::concat!(#(#pieces),*) },
        });
    }
}

fn literal(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Lit(ExprLit {
            lit: Lit::Str(text),
            ..
        }) => Some(text.value()),
        _ => None,
    }
}

/// Whether the struct says `#[props(layer)]`: its component draws on a layer of its own, a dialog or a notice, not where its call stands, so a call has nothing to place.
pub fn draws_on_a_layer(attrs: &[Attribute]) -> Result<bool, syn::Error> {
    let mut layer = false;
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("props")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("layer") {
                layer = true;
                Ok(())
            } else {
                Err(meta.error("the props struct's own attribute is `layer`"))
            }
        })?;
    }
    Ok(layer)
}

/// The `T` of a type written by any path that ends in `name<T>`, `Option<T>` or `Template<T>`, or `None` for any other.
pub fn argument_of<'a>(ty: &'a Type, name: &str) -> Option<&'a Type> {
    let Type::Path(path) = ty else { return None };
    let last = path.path.segments.last()?;
    if last.ident != name {
        return None;
    }
    let syn::PathArguments::AngleBracketed(args) = &last.arguments else {
        return None;
    };
    args.args.iter().find_map(|arg| match arg {
        syn::GenericArgument::Type(inner) => Some(inner),
        _ => None,
    })
}

/// The type as rustfmt would write it, rather than the spaced-out token text: it is shown to whoever reads the docs.
pub fn type_text(ty: &Type) -> String {
    unparsed(quote! { type __Prop = #ty; }, "type __Prop = ")
        .unwrap_or_else(|| ty.to_token_stream().to_string())
}

/// The expression as rustfmt would write it, as [`type_text`] writes a type.
pub fn expr_text(expr: &Expr) -> String {
    unparsed(quote! { const __PROP: () = #expr; }, "const __PROP: () = ")
        .unwrap_or_else(|| expr.to_token_stream().to_string())
}

fn unparsed(item: TokenStream, prefix: &str) -> Option<String> {
    let file = syn::parse2::<syn::File>(item).ok()?;
    let text = prettyplease::unparse(&file);
    Some(
        text.trim_end()
            .strip_prefix(prefix)?
            .strip_suffix(';')?
            .to_owned(),
    )
}

#[cfg(test)]
#[path = "props.test.rs"]
mod tests;
