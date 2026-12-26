//! The `PropsSchema` half of the `Props` derive: what the workshop shows of each prop, emitted only in a build with previews.

use proc_macro2::{Literal, TokenStream as TokenStream2};
use quote::{ToTokens, quote};
use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Expr, ExprLit, Ident, Lit, Token, UnOp};

use telar_project::props::{Doc, expr_text, type_text};

use crate::props::Prop;

/// `#[props(control = …)]`: how a prop's control differs from the one its type gets.
pub enum Control {
    /// Applied in order to the type's control, and to the control an `Option` wraps.
    Refine(Vec<TokenStream2>),
    /// Shown, never edited, whatever the type.
    ReadOnly,
}

const CONTROLS: &str = "the controls are `range(min, max)`, `step(step)`, `slider`, `multiline` and `read_only`, and the first four chain: `range(0, 1).step(0.01).slider`";

impl Control {
    pub fn parse(expr: &Expr) -> Result<Self, syn::Error> {
        if let Expr::Path(path) = expr
            && path.path.is_ident("read_only")
        {
            return Ok(Self::ReadOnly);
        }
        let mut refinements = Vec::new();
        parse_chain(expr, &mut refinements)?;
        Ok(Self::Refine(refinements))
    }
}

fn parse_chain(expr: &Expr, out: &mut Vec<TokenStream2>) -> Result<(), syn::Error> {
    match expr {
        Expr::MethodCall(call) => {
            if let Some(turbofish) = &call.turbofish {
                return Err(syn::Error::new(turbofish.span(), CONTROLS));
            }
            parse_chain(&call.receiver, out)?;
            out.push(refinement(&call.method, Some(&call.args))?);
        }
        Expr::Call(call) => {
            let Expr::Path(path) = call.func.as_ref() else {
                return Err(syn::Error::new(call.func.span(), CONTROLS));
            };
            let Some(name) = path.path.get_ident() else {
                return Err(syn::Error::new(path.span(), CONTROLS));
            };
            out.push(refinement(name, Some(&call.args))?);
        }
        Expr::Path(path) => {
            let Some(name) = path.path.get_ident() else {
                return Err(syn::Error::new(path.span(), CONTROLS));
            };
            out.push(refinement(name, None)?);
        }
        Expr::Field(field) => {
            let syn::Member::Named(name) = &field.member else {
                return Err(syn::Error::new(field.member.span(), CONTROLS));
            };
            parse_chain(&field.base, out)?;
            out.push(refinement(name, None)?);
        }
        other => return Err(syn::Error::new(other.span(), CONTROLS)),
    }
    Ok(())
}

/// One link of the chain, as the `ControlKind` method call it stands for.
fn refinement(
    name: &Ident,
    args: Option<&Punctuated<Expr, Token![,]>>,
) -> Result<TokenStream2, syn::Error> {
    let span = args.map_or(name.span(), Spanned::span);
    let numbers = |count: usize| -> Result<Vec<f64>, syn::Error> {
        let Some(args) = args.filter(|args| args.len() == count) else {
            return Err(syn::Error::new(
                name.span(),
                format!(
                    "`{name}` takes {count} number{}",
                    if count == 1 { "" } else { "s" }
                ),
            ));
        };
        args.iter().map(number).collect()
    };
    match name.to_string().as_str() {
        "range" => {
            let bounds = numbers(2)?;
            let (min, max) = (bounds[0], bounds[1]);
            if min > max {
                return Err(syn::Error::new(span, "a range's min is above its max"));
            }
            let (min, max) = (Literal::f64_suffixed(min), Literal::f64_suffixed(max));
            Ok(quote! { .range(#min, #max) })
        }
        "step" => {
            let step = numbers(1)?[0];
            if step <= 0.0 {
                return Err(syn::Error::new(span, "a step is above zero"));
            }
            let step = Literal::f64_suffixed(step);
            Ok(quote! { .step(#step) })
        }
        "slider" if args.is_none_or(Punctuated::is_empty) => Ok(quote! { .slider() }),
        "slider" => Err(syn::Error::new(span, "`slider` takes nothing")),
        "multiline" if args.is_none_or(Punctuated::is_empty) => Ok(quote! { .multiline() }),
        "multiline" => Err(syn::Error::new(span, "`multiline` takes nothing")),
        "read_only" => Err(syn::Error::new(
            name.span(),
            "`read_only` replaces the control, so it stands alone",
        )),
        _ => Err(syn::Error::new(
            name.span(),
            format!("unknown control `{name}`: {CONTROLS}"),
        )),
    }
}

/// A number literal, negated or not: what a control's bounds are written as, checked here rather than when the workshop first opens.
fn number(expr: &Expr) -> Result<f64, syn::Error> {
    let parsed = match expr {
        Expr::Lit(ExprLit {
            lit: Lit::Int(int), ..
        }) => int.base10_parse::<f64>(),
        Expr::Lit(ExprLit {
            lit: Lit::Float(float),
            ..
        }) => float.base10_parse::<f64>(),
        Expr::Unary(unary) if matches!(unary.op, UnOp::Neg(_)) => {
            return number(&unary.expr).map(|value| -value);
        }
        other => return Err(syn::Error::new(other.span(), "expected a number literal")),
    };
    parsed.map_err(|error| syn::Error::new(expr.span(), error))
}

/// Emits `impl HasPropsSchema`, wrapped in `telar::__previews!` so a build without previews carries none of it.
///
/// One schema serves every instance of a generic props struct: it is a static, which cannot name the struct's parameters, so a prop whose type does names no control, and the arg feeding it takes the control its value has.
pub fn expand(name: &Ident, generics: &syn::Generics, doc: &Doc, props: &[Prop]) -> TokenStream2 {
    let name_text = name.unraw().to_string();
    let params: Vec<&Ident> = generics.type_params().map(|param| &param.ident).collect();
    let fields = props.iter().map(|prop| field(prop, &params));
    let (declared, named, where_clause) = generics.split_for_impl();
    quote! {
        ::telar::__previews! {
            impl #declared ::telar::preview::HasPropsSchema for #name #named #where_clause {
                fn schema() -> &'static ::telar::preview::PropsSchema {
                    static SCHEMA: ::telar::preview::PropsSchema =
                        ::telar::preview::PropsSchema::new(#name_text, #doc).fields(&[#(#fields),*]);
                    &SCHEMA
                }
            }
        }
    }
}

/// Whether `tokens` name any of `params` anywhere inside them.
pub(crate) fn names_any(tokens: TokenStream2, params: &[&Ident]) -> bool {
    tokens.into_iter().any(|token| match token {
        proc_macro2::TokenTree::Ident(ident) => params.iter().any(|param| **param == ident),
        proc_macro2::TokenTree::Group(group) => names_any(group.stream(), params),
        _ => false,
    })
}

fn field(prop: &Prop, params: &[&Ident]) -> TokenStream2 {
    let name = prop.name.unraw().to_string();
    let ty = &prop.ty;
    let ty_text = type_text(ty);
    let doc = &prop.doc;
    let read_only = quote! { ::telar::preview::ControlKind::ReadOnly };
    let generic = names_any(ty.to_token_stream(), params);
    let probed = match generic {
        true => read_only.clone(),
        false => quote! { ::telar::__preview_control!(#ty) },
    };
    let control = match &prop.control {
        None => probed,
        Some(Control::ReadOnly) => read_only,
        Some(Control::Refine(refinements)) => quote! {
            static INNER: ::std::sync::OnceLock<::telar::preview::ControlKind> = ::std::sync::OnceLock::new();
            ::telar::preview::__probe::refine(#probed, &INNER, |control| control #(#refinements)*)
        },
    };
    let default = match &prop.default {
        None => quote! {},
        Some(None) => {
            quote! { .default(::telar::preview::PropDefault::TypeDefault) }
        }
        Some(Some(expr)) => {
            let text = expr_text(expr);
            quote! { .default(::telar::preview::PropDefault::Expr(#text)) }
        }
    };
    let into = prop.into.then(|| quote! { .takes_into() });
    let some = prop.some.then(|| quote! { .takes_some() });
    let field = match (generic, &prop.control) {
        (true, None) => quote! { ::telar::preview::PropField::generic(#name, #ty_text) },
        _ => quote! {
            ::telar::preview::PropField::new(#name, #ty_text, {
                fn control() -> ::telar::preview::ControlKind {
                    #control
                }
                control
            })
        },
    };
    quote! {
        #field
        .doc(#doc)
        #default
        #into
        #some
    }
}

#[cfg(test)]
#[path = "props_schema.test.rs"]
mod tests;
