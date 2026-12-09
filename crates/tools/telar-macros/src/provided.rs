//! The `Context`, `Membership` and `Service` derives: the one `telar::Provided` impl that makes a type one kind of provided value and never another.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{DeriveInput, parse_quote};

/// Expands into `impl telar::Provided for … { type Kind = telar::<kind>; }`, each type parameter bound `'static` as `Provided`'s `Any` asks.
pub fn expand(mut input: DeriveInput, kind: &str) -> TokenStream2 {
    for param in input.generics.type_params_mut() {
        param.bounds.push(parse_quote!('static));
    }
    let name = &input.ident;
    let kind = format_ident!("{kind}");
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    quote! {
        impl #impl_generics ::telar::Provided for #name #ty_generics #where_clause {
            type Kind = ::telar::#kind;
        }
    }
}
