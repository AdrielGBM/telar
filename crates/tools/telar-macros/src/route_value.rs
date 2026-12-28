//! The `RouteValue` derive: an enum whose variants have no fields, each written in an address as its name in kebab case.

use std::collections::BTreeMap;

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Fields};

pub fn expand(input: DeriveInput) -> syn::Result<TokenStream2> {
    let Data::Enum(data) = &input.data else {
        return Err(syn::Error::new(
            input.ident.span(),
            "`RouteValue` derives only for an enum whose variants have no fields; any other type implements it, saying how an address writes it",
        ));
    };
    if data.variants.is_empty() {
        return Err(syn::Error::new(
            input.ident.span(),
            "`RouteValue` needs at least one variant to write",
        ));
    }
    let mut written = BTreeMap::new();
    let mut texts = Vec::with_capacity(data.variants.len());
    for variant in &data.variants {
        if !matches!(variant.fields, Fields::Unit) {
            return Err(syn::Error::new(
                variant.fields.span(),
                "`RouteValue` derives only for variants with no fields",
            ));
        }
        let text = kebab_case(&variant.ident.unraw().to_string());
        if let Some(other) = written.insert(text.clone(), &variant.ident) {
            return Err(syn::Error::new(
                variant.ident.span(),
                format!(
                    "`{}` and `{other}` are both written `{text}` in an address",
                    variant.ident
                ),
            ));
        }
        texts.push(text);
    }
    let idents = data.variants.iter().map(|variant| &variant.ident);
    let read = idents.clone();
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    Ok(quote! {
        impl #impl_generics ::telar::RouteValue for #name #ty_generics #where_clause {
            fn to_text(&self) -> ::std::string::String {
                ::std::string::String::from(match self {
                    #(Self::#idents => #texts,)*
                })
            }

            fn from_text(text: &str) -> ::core::option::Option<Self> {
                match text {
                    #(#texts => ::core::option::Option::Some(Self::#read),)*
                    _ => ::core::option::Option::None,
                }
            }
        }
    })
}

/// `ByPrice` as `by-price`, a run of capitals as one word (`HTTPServer` as `http-server`).
fn kebab_case(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    let mut text = String::with_capacity(name.len() + 4);
    for (at, &letter) in letters.iter().enumerate() {
        if letter == '_' {
            text.push('-');
            continue;
        }
        let before = at.checked_sub(1).map(|before| letters[before]);
        let ends_a_run = letters.get(at + 1).is_some_and(|next| next.is_lowercase());
        let starts_a_word = letter.is_uppercase()
            && before.is_some_and(|before| {
                before.is_lowercase()
                    || before.is_numeric()
                    || (before.is_uppercase() && ends_a_run)
            });
        if starts_a_word {
            text.push('-');
        }
        text.extend(letter.to_lowercase());
    }
    text
}

#[cfg(test)]
#[path = "route_value.test.rs"]
mod tests;
