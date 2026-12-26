use quote::ToTokens;
use syn::parse_quote;

use super::{Doc, PropDeclaration, argument_of, type_text};

fn read(field: syn::Field) -> Result<PropDeclaration, syn::Error> {
    PropDeclaration::read(
        field.ident.as_ref().expect("the field has a name"),
        &field.ty,
        &field.attrs,
    )
}

#[test]
fn a_prop_reads_what_its_attributes_say_across_any_number_of_them() {
    let prop = read(parse_quote! {
        /// How far it stands.
        #[props(into, default = 4.0)]
        #[props(excludes(near, far), control = slider)]
        pub depth: Reactive<f32>
    })
    .expect("the field reads");
    assert!(prop.into && !prop.some && !prop.retypes && !prop.is_required());
    assert_eq!(prop.doc.text(), "How far it stands.");
    assert_eq!(prop.excludes, ["near", "far"]);
    assert!(prop.control.is_some());
}

#[test]
fn a_prop_with_no_attribute_is_required() {
    let prop = read(parse_quote! { pub name: String }).expect("the field reads");
    assert!(prop.is_required());
    assert_eq!(prop.doc.text(), "");
}

#[test]
fn an_unknown_attribute_and_a_key_the_call_keeps_are_refused() {
    let unknown = read(parse_quote! { #[props(optional)] pub name: String });
    let kept = read(parse_quote! { pub slot: String });
    assert!(
        unknown
            .err()
            .is_some_and(|e| e.to_string().contains("`default`"))
    );
    assert!(
        kept.err()
            .is_some_and(|e| e.to_string().contains("`slot:` on a call"))
    );
}

#[test]
fn a_doc_the_compiler_computes_is_kept_as_an_expression_and_left_out_of_the_text() {
    let item: syn::ItemStruct = parse_quote! {
        /// Before.
        #[doc = include_str!("x.md")]
        struct Card;
    };
    let doc = Doc::of(&item.attrs);
    assert_eq!(doc.text(), "Before.");
    assert!(doc.to_token_stream().to_string().contains("include_str"));
}

#[test]
fn the_argument_of_a_type_is_found_by_whatever_path_it_is_written() {
    let ty: syn::Type = parse_quote! { std::option::Option<Vec<u8>> };
    assert_eq!(
        argument_of(&ty, "Option").map(type_text).as_deref(),
        Some("Vec<u8>")
    );
    assert!(argument_of(&ty, "Vec").is_none());
}
