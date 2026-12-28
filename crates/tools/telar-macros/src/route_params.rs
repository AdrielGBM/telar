//! The `RouteParams` derive: a struct as the parameters of an address, one for each field.

use std::collections::BTreeSet;

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{quote, quote_spanned};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Field, Fields, LitStr};

pub fn expand(input: DeriveInput) -> syn::Result<TokenStream2> {
    let refused =
        "`RouteParams` derives only for a struct with named fields, each of them one parameter";
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new(input.ident.span(), refused));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(syn::Error::new(input.ident.span(), refused));
    };
    let mut keys = BTreeSet::new();
    let mut writes = Vec::with_capacity(fields.named.len());
    let mut reads = Vec::with_capacity(fields.named.len());
    for field in &fields.named {
        let key = key_of(field)?;
        if !keys.insert(key.value()) {
            return Err(syn::Error::new(
                key.span(),
                format!("two fields are written as the parameter `{}`", key.value()),
            ));
        }
        let name = &field.ident;
        let ty = &field.ty;
        let at = ty.span().resolved_at(Span::call_site());
        writes.push(quote_spanned! {at=>
            ::telar::__markup::route_parts::write_field::<#ty>(&mut params, #key, &self.#name, &default.#name);
        });
        reads.push(quote_spanned! {at=>
            #name: ::telar::__markup::route_parts::read_field::<#ty>(params, #key).unwrap_or(default.#name)
        });
    }
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();

    Ok(quote! {
        impl #impl_generics ::telar::RouteParams for #name #ty_generics #where_clause {
            #[allow(unused_mut, unused_variables)]
            fn to_params(&self) -> ::std::vec::Vec<(::std::string::String, ::std::string::String)> {
                let default = <Self as ::core::default::Default>::default();
                let mut params = ::std::vec::Vec::new();
                #(#writes)*
                params
            }

            #[allow(unused_variables)]
            fn from_params(params: &[(::std::string::String, ::std::string::String)]) -> Self {
                let default = <Self as ::core::default::Default>::default();
                Self { #(#reads,)* }
            }
        }
    })
}

/// The key a field is written under: what `#[param("…")]` says, or its name.
fn key_of(field: &Field) -> syn::Result<LitStr> {
    let mut attrs = field.attrs.iter().filter(|a| a.path().is_ident("param"));
    let Some(attr) = attrs.next() else {
        let name = field.ident.as_ref().expect("the fields are named");
        return Ok(LitStr::new(&name.unraw().to_string(), name.span()));
    };
    if let Some(second) = attrs.next() {
        return Err(syn::Error::new(
            second.span(),
            "a field is written under one key",
        ));
    }
    let key: LitStr = attr.parse_args()?;
    if key.value().is_empty() {
        return Err(syn::Error::new(key.span(), "a parameter needs a name"));
    }
    Ok(key)
}

#[cfg(test)]
#[path = "route_params.test.rs"]
mod tests;
