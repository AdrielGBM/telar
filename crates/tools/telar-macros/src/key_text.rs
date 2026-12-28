//! Key sequences written as text in the source, checked where they are written: what `keys!` and the `Commands` derive share.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use semantics_core::KeySequence;
use syn::LitStr;

/// The sequence `text` spells, or why it spells none, as an error on the literal.
pub fn sequence(text: &LitStr) -> syn::Result<KeySequence> {
    KeySequence::parse(&text.value()).map_err(|error| syn::Error::new(text.span(), error))
}

/// The expression that makes the sequence of `text`, which [`sequence`] accepted.
pub fn tokens(text: &LitStr) -> TokenStream2 {
    quote! {
        ::telar::KeySequence::parse(#text).expect("the keys were checked as this was compiled")
    }
}

/// `keys!("Ctrl+K S")`, as a `KeySequence`.
pub fn expand(text: &LitStr) -> syn::Result<TokenStream2> {
    sequence(text)?;
    Ok(tokens(text))
}

#[cfg(test)]
#[path = "key_text.test.rs"]
mod tests;
