//! The `Commands` derive: an enum whose variants are the commands of a set, each with its name, its label and the keys that run it.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use semantics_core::{KeySequence, KeyboardConvention};
use syn::ext::IdentExt;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Expr, Fields, Ident, LitStr, Token, Variant};

use crate::key_text;

/// One variant, as its `#[command(…)]` declares it.
struct Declared {
    ident: Ident,
    name: String,
    label: Expr,
    group: Option<Expr>,
    keys: Vec<LitStr>,
    unlisted: Vec<LitStr>,
    repeats: bool,
}

/// Expands the derive into the impls of `telar::DeclaredCommand` and `telar::CommandSet`.
pub fn expand(input: DeriveInput) -> syn::Result<TokenStream2> {
    let Data::Enum(data) = &input.data else {
        return Err(syn::Error::new(
            input.ident.span(),
            "`Commands` derives only for an enum whose variants have no fields",
        ));
    };
    let set = set_name(&input)?;
    let commands = data
        .variants
        .iter()
        .map(|variant| declared(&set, variant))
        .collect::<syn::Result<Vec<_>>>()?;
    refuse_shared_names(&commands)?;
    refuse_clashing_keys(&commands)?;

    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let idents: Vec<&Ident> = commands.iter().map(|command| &command.ident).collect();
    let names = commands.iter().map(|command| &command.name);
    let labels = commands.iter().map(|command| &command.label);
    let groups = commands.iter().map(|command| match &command.group {
        Some(group) => quote! { ::core::option::Option::Some(::core::convert::Into::into(#group)) },
        None => quote! { ::core::option::Option::None },
    });
    let keys = commands.iter().map(|command| sequences(&command.keys));
    let unlisted = commands.iter().map(|command| sequences(&command.unlisted));
    let repeats = commands.iter().map(|command| command.repeats);

    // A match on a reference to an empty enum needs an arm all the same.
    let of = |arms: TokenStream2| match commands.is_empty() {
        true => quote! { match *self {} },
        false => quote! { match self { #arms } },
    };
    let names = of(quote! { #(Self::#idents => ::std::borrow::Cow::Borrowed(#names),)* });
    let labels = of(quote! { #(Self::#idents => ::core::convert::Into::into(#labels),)* });
    let groups = of(quote! { #(Self::#idents => #groups,)* });
    let keys = of(quote! { #(Self::#idents => #keys,)* });
    let unlisted = of(quote! { #(Self::#idents => #unlisted,)* });
    let repeats = of(quote! { #(Self::#idents => #repeats,)* });

    Ok(quote! {
        impl #impl_generics ::telar::DeclaredCommand for #name #ty_generics #where_clause {
            fn name(&self) -> ::std::borrow::Cow<'static, str> {
                #names
            }

            fn label(&self) -> ::std::string::String {
                #labels
            }

            fn group(&self) -> ::core::option::Option<::std::string::String> {
                #groups
            }

            fn keys(&self) -> ::std::vec::Vec<::telar::KeySequence> {
                #keys
            }

            fn unlisted_keys(&self) -> ::std::vec::Vec<::telar::KeySequence> {
                #unlisted
            }

            fn repeats(&self) -> bool {
                #repeats
            }
        }

        impl #impl_generics ::telar::CommandSet for #name #ty_generics #where_clause {
            fn all() -> ::std::vec::Vec<Self> {
                ::std::vec![#(Self::#idents),*]
            }
        }
    })
}

fn sequences(texts: &[LitStr]) -> TokenStream2 {
    let sequences = texts.iter().map(key_text::tokens);
    quote! { ::std::vec![#(#sequences),*] }
}

/// The name of the set, `#[commands(name = "editor")]`.
fn set_name(input: &DeriveInput) -> syn::Result<String> {
    let mut name: Option<LitStr> = None;
    for attr in &input.attrs {
        if !attr.path().is_ident("commands") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident("name") {
                return Err(meta.error("unknown option: a set of commands takes `name = \"…\"`"));
            }
            once(&name, &meta, "name")?;
            name = Some(meta.value()?.parse()?);
            Ok(())
        })?;
    }
    let name = name.ok_or_else(|| {
        syn::Error::new(
            input.ident.span(),
            "`Commands` needs the name of the set: `#[commands(name = \"editor\")]`",
        )
    })?;
    if name.value().trim().is_empty() {
        return Err(syn::Error::new(name.span(), "the name of a set is empty"));
    }
    Ok(name.value())
}

fn declared(set: &str, variant: &Variant) -> syn::Result<Declared> {
    if !matches!(variant.fields, Fields::Unit) {
        return Err(syn::Error::new(
            variant.fields.span(),
            "`Commands` derives only for variants with no fields",
        ));
    }
    let mut label = None;
    let mut group = None;
    let mut keys = None;
    let mut unlisted = None;
    let mut repeats = None;
    for attr in &variant.attrs {
        if !attr.path().is_ident("command") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("label") {
                once(&label, &meta, "label")?;
                label = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("group") {
                once(&group, &meta, "group")?;
                group = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("keys") {
                once(&keys, &meta, "keys")?;
                keys = Some(written_keys(&meta)?);
            } else if meta.path.is_ident("unlisted") {
                once(&unlisted, &meta, "unlisted")?;
                unlisted = Some(written_keys(&meta)?);
            } else if meta.path.is_ident("repeats") {
                once(&repeats, &meta, "repeats")?;
                repeats = Some(());
            } else {
                return Err(meta.error(
                    "unknown option: a command takes `label = …`, `group = …`, `keys(…)`, `unlisted(…)` and `repeats`",
                ));
            }
            Ok(())
        })?;
    }
    let ident = variant.ident.clone();
    let label = label.ok_or_else(|| {
        syn::Error::new(
            ident.span(),
            "a command needs the label it is shown and announced by: `#[command(label = …)]`",
        )
    })?;
    Ok(Declared {
        name: format!("{set}.{}", snake_case(&ident.unraw().to_string())),
        ident,
        label,
        group,
        keys: keys.unwrap_or_default(),
        unlisted: unlisted.unwrap_or_default(),
        repeats: repeats.is_some(),
    })
}

fn once<T>(
    written: &Option<T>,
    meta: &syn::meta::ParseNestedMeta<'_>,
    option: &str,
) -> syn::Result<()> {
    match written {
        Some(_) => Err(meta.error(format!("`{option}` is written twice"))),
        None => Ok(()),
    }
}

/// The literals of `keys("Mod+S", "F2")`, at least one of them.
fn written_keys(meta: &syn::meta::ParseNestedMeta<'_>) -> syn::Result<Vec<LitStr>> {
    let content;
    syn::parenthesized!(content in meta.input);
    let texts = Punctuated::<LitStr, Token![,]>::parse_terminated(&content)?;
    if texts.is_empty() {
        return Err(meta.error("name at least one chord, or leave this out"));
    }
    Ok(texts.into_iter().collect())
}

fn refuse_shared_names(commands: &[Declared]) -> syn::Result<()> {
    for (at, command) in commands.iter().enumerate() {
        if let Some(earlier) = commands[..at]
            .iter()
            .find(|other| other.name == command.name)
        {
            return Err(syn::Error::new(
                command.ident.span(),
                format!(
                    "`{}` is already the name of `{}`: name the variants so that they differ in more than their capitals",
                    command.name, earlier.ident
                ),
            ));
        }
    }
    Ok(())
}

/// Two bindings of one chord in a set would leave to their order which one runs, and one that begins another would never let the longer be pressed.
fn refuse_clashing_keys(commands: &[Declared]) -> syn::Result<()> {
    let mut bound: Vec<(&Declared, &LitStr, KeySequence)> = Vec::new();
    for command in commands {
        for text in command.keys.iter().chain(&command.unlisted) {
            let sequence = key_text::sequence(text)?;
            for (other, other_text, held) in &bound {
                if let Some(clash) = clash(held, &sequence) {
                    return Err(syn::Error::new(
                        text.span(),
                        format!(
                            "`{}` {clash} `{}`, which runs `{}`",
                            text.value(),
                            other_text.value(),
                            other.ident
                        ),
                    ));
                }
            }
            bound.push((command, text, sequence));
        }
    }
    Ok(())
}

/// How `later` stands in the way of `earlier` on a Mac or anywhere else, `None` where each can be pressed alone.
fn clash(earlier: &KeySequence, later: &KeySequence) -> Option<&'static str> {
    let conventions = [KeyboardConvention::Mac, KeyboardConvention::Pc];
    let begins = |one: &KeySequence, other: &KeySequence| {
        conventions
            .into_iter()
            .any(|convention| one.begins(other, convention))
    };
    match (begins(earlier, later), begins(later, earlier)) {
        (true, true) => Some("is the same keys as"),
        (true, false) => Some("begins with"),
        (false, true) => Some("begins"),
        (false, false) => None,
    }
}

/// `ZoomIn` as `zoom_in`, a run of capitals taken as one word: `ShowHTML` is `show_html`.
fn snake_case(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len() + 4);
    for (at, letter) in letters.iter().enumerate() {
        let starts_a_word = letter.is_uppercase()
            && at > 0
            && letters[at - 1] != '_'
            && (!letters[at - 1].is_uppercase()
                || letters.get(at + 1).is_some_and(|next| next.is_lowercase()));
        if starts_a_word {
            out.push('_');
        }
        out.extend(letter.to_lowercase());
    }
    out
}

#[cfg(test)]
#[path = "commands.test.rs"]
mod tests;
