use quote::ToTokens;
use syn::parse_quote;

use super::{Component, Doc, PropDeclaration, PropsDeclaration, argument_of, type_text};
use crate::refuses_a_former_prop;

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
        #[props(excludes(near, far), fills(name), control = slider)]
        pub depth: Reactive<f32>
    })
    .expect("the field reads");
    assert!(prop.into && !prop.some && !prop.retypes && !prop.is_required());
    assert_eq!(prop.doc.text(), "How far it stands.");
    assert_eq!(prop.excludes, ["near", "far"]);
    assert!(prop.fills.is_some_and(|filled| filled == "name"));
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

fn told_of(props: &str, source: &str) -> Option<String> {
    let file = syn::parse_str::<syn::File>(source).expect("the source parses");
    let props = syn::parse_str(props).expect("a name");
    Component::taking(&props, &file.items)
        .map(|component| Doc::of_component(Some(&component), &Doc::default()).text())
}

#[test]
fn a_component_is_the_function_named_after_its_props_that_takes_them() {
    let source = "
        /// The label of one.
        fn label_of(props: ShapeCardProps) -> String { String::new() }
        mod shapes {
            /// A card, as wide as [`ShapeCardProps::width`] says, by a [`dial`](crate::dial).
            pub fn shape_card(props: ShapeCardProps) -> Built { todo!() }
        }
        /// Something else.
        fn dial(level: f32) -> Built { todo!() }
    ";
    assert_eq!(
        told_of("ShapeCardProps", source).as_deref(),
        Some("A card, as wide as `width` says, by a `dial`.")
    );
    assert_eq!(told_of("DialProps", source), None);
}

#[test]
fn a_component_whose_function_says_nothing_is_told_by_its_props() {
    let function =
        syn::parse_str::<syn::ItemFn>("fn card(props: CardProps) {}").expect("it parses");
    let card: syn::ItemStruct = parse_quote! {
        /// A card, titled by [`Self::title`].
        struct CardProps;
    };
    let props = Doc::of(&card.attrs);
    let told = Doc::of_component(Some(&Component::of(&function)), &props);
    assert_eq!(told.text(), "A card, titled by `title`.");
}

fn declared_by(source: &str) -> Result<PropsDeclaration, syn::Error> {
    PropsDeclaration::read(&syn::parse_str::<syn::ItemStruct>(source)?.attrs)
}

/// A former prop is told by what took its place: the prop it is spelled as now, or whatever else the component says.
#[test]
fn a_former_prop_names_what_took_its_place() {
    let own = declared_by(
        "#[props(layer, former(checked = selected, rows = \"write `table_row` children\"))]\nstruct TableProps;",
    )
    .unwrap();
    assert!(own.layer);
    let refusals: Vec<String> = own.former.iter().map(|f| f.refusal("table")).collect();
    assert_eq!(
        refusals,
        [
            "`checked` of `table` is spelled `selected`: a prop has one name",
            "`rows` is no prop of `table` any more: write `table_row` children",
        ]
    );
    for (refusal, key) in refusals.iter().zip(["checked", "rows"]) {
        assert!(refuses_a_former_prop(refusal, key, "table"));
        assert!(!refuses_a_former_prop(refusal, key, "list"));
    }
    assert!(!refuses_a_former_prop(
        "no method named `checked` found for struct `TablePropsBuilder`",
        "checked",
        "table"
    ));
}

#[test]
fn a_props_struct_refuses_an_attribute_it_does_not_have() {
    let error = declared_by("#[props(renamed(a = b))]\nstruct TableProps;")
        .err()
        .unwrap()
        .to_string();
    assert!(error.contains("`layer` and `former`"), "{error}");
}
