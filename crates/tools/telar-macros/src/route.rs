//! The `Route` derive: an enum of an app's pages, each variant under the pattern of its address.

use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{ToTokens, format_ident, quote, quote_spanned};
use syn::ext::IdentExt;
use syn::parse::ParseStream;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Attribute, Data, DeriveInput, Expr, Ident, Index, LitStr, Member, Path, Token, Type, Variant,
    parenthesized,
};

use crate::route_pattern::{Part, Pattern, Reach};

/// A field of a variant, and what the generated code calls it: its own name, so a title reads it, or one of the macro's where it has none.
struct Field {
    member: Member,
    binding: Ident,
    ty: Type,
    is_params: bool,
}

struct Page {
    ident: Ident,
    fields: Vec<Field>,
    title: Option<Expr>,
    shows: Shows,
}

/// What a variant shows, and at which addresses.
enum Shows {
    Page(Address),
    /// The pages of the route held by the field at `inner`.
    Nested {
        address: Address,
        inner: usize,
        params: Vec<Type>,
    },
    /// What the app shows at an address it knows no page for.
    NotFound,
}

struct Address {
    pattern: Pattern,
    was: Vec<Pattern>,
    listed: Listed,
}

/// Which pages of a variant stand on an address of their own.
enum Listed {
    All,
    From(Path),
    Unlisted,
}

impl Page {
    fn address(&self) -> Option<&Address> {
        match &self.shows {
            Shows::Page(address) | Shows::Nested { address, .. } => Some(address),
            Shows::NotFound => None,
        }
    }

    /// Every pattern an address is read by, the one it is written by first.
    fn patterns(&self) -> impl Iterator<Item = &Pattern> {
        self.address()
            .into_iter()
            .flat_map(|address| std::iter::once(&address.pattern).chain(&address.was))
    }

    fn params(&self) -> Option<&Field> {
        self.fields.iter().find(|field| field.is_params)
    }

    fn inner(&self) -> Option<&Field> {
        match &self.shows {
            Shows::Nested { inner, .. } => self.fields.get(*inner),
            Shows::Page(_) | Shows::NotFound => None,
        }
    }

    fn field(&self, name: &Ident) -> &Field {
        self.fields
            .iter()
            .find(|field| field.binding == *name)
            .expect("a pattern's names are checked against the fields")
    }

    /// The variant with each of its fields bound to a name.
    fn bound(&self) -> TokenStream2 {
        let ident = &self.ident;
        let fields = self.fields.iter().map(|field| {
            let binding = &field.binding;
            match &field.member {
                Member::Named(_) => quote!(#binding),
                member @ Member::Unnamed(_) => quote!(#member: #binding),
            }
        });
        quote!(Self::#ident { #(#fields),* })
    }

    /// The variant with each of its fields made by `value`.
    fn built(&self, value: impl Fn(&Field) -> TokenStream2) -> TokenStream2 {
        let ident = &self.ident;
        let fields = self.fields.iter().map(|field| {
            let member = &field.member;
            let value = value(field);
            quote!(#member: #value)
        });
        quote!(Self::#ident { #(#fields),* })
    }
}

impl Field {
    /// Where a type error about the field points, in names only the generated code sees.
    fn at(&self) -> Span {
        self.ty.span().resolved_at(Span::call_site())
    }
}

pub fn expand(input: DeriveInput) -> syn::Result<TokenStream2> {
    let Data::Enum(data) = &input.data else {
        return Err(syn::Error::new(
            input.ident.span(),
            "`Route` derives only for an enum with a variant for each page; a route of another shape implements it",
        ));
    };
    let pages = data
        .variants
        .iter()
        .map(page)
        .collect::<syn::Result<Vec<Page>>>()?;
    refuse_same_shape(&pages)?;
    refuse_second_not_found(&pages)?;

    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let methods = [
        to_location(&pages),
        from_location(&pages),
        not_found(&pages),
        title(&pages),
        listed(&pages),
    ];
    let holds = params_held(&pages).into_iter().map(|(ty, arms)| {
        let (read, changed) = arms;
        quote! {
            #[automatically_derived]
            impl #impl_generics ::telar::HoldsParams<#ty> for #name #ty_generics #where_clause {
                #[allow(unreachable_patterns)]
                fn params(&self) -> ::core::option::Option<&#ty> {
                    match self {
                        #(#read)*
                        _ => ::core::option::Option::None,
                    }
                }

                #[allow(unreachable_patterns)]
                fn params_mut(&mut self) -> ::core::option::Option<&mut #ty> {
                    match self {
                        #(#changed)*
                        _ => ::core::option::Option::None,
                    }
                }
            }
        }
    });

    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics ::telar::Route for #name #ty_generics #where_clause {
            #(#methods)*
        }

        #(#holds)*
    })
}

/// What an attribute says after its pattern.
#[derive(Default)]
struct Options {
    title: Option<Expr>,
    was: Vec<LitStr>,
    pages: Option<Path>,
    unlisted: Option<Ident>,
    params: Vec<Type>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Page,
    Nested,
    NotFound,
}

impl Kind {
    fn of(attr: &Attribute) -> Option<Self> {
        let kinds = [
            ("route", Kind::Page),
            ("nest", Kind::Nested),
            ("not_found", Kind::NotFound),
        ];
        kinds
            .into_iter()
            .find_map(|(name, kind)| attr.path().is_ident(name).then_some(kind))
    }

    fn options(self) -> &'static str {
        match self {
            Kind::Page => "`title = …`, `was = \"/…\"`, `pages = …` and `unlisted`",
            Kind::Nested => "`title = …`, `was = \"/…\"`, `pages = …`, `unlisted` and `params(…)`",
            Kind::NotFound => "`title = …`",
        }
    }
}

impl Options {
    fn parse(input: ParseStream<'_>, kind: Kind) -> syn::Result<Self> {
        let mut options = Self::default();
        while !input.is_empty() {
            let name = input.call(Ident::parse_any)?;
            let is_on_a_page = kind != Kind::NotFound;
            match name.to_string().as_str() {
                "title" if options.title.is_none() => {
                    input.parse::<Token![=]>()?;
                    options.title = Some(input.parse()?);
                }
                "was" if is_on_a_page => {
                    input.parse::<Token![=]>()?;
                    options.was.push(input.parse()?);
                }
                "pages" if is_on_a_page && options.pages.is_none() => {
                    input.parse::<Token![=]>()?;
                    options.pages = Some(input.parse()?);
                }
                "unlisted" if is_on_a_page => options.unlisted = Some(name),
                "params" if kind == Kind::Nested => {
                    let listed;
                    parenthesized!(listed in input);
                    options
                        .params
                        .extend(Punctuated::<Type, Token![,]>::parse_terminated(&listed)?);
                }
                "title" | "pages" if is_on_a_page => {
                    return Err(syn::Error::new(
                        name.span(),
                        format!("`{name}` is said twice"),
                    ));
                }
                _ => {
                    return Err(syn::Error::new(
                        name.span(),
                        format!("no `{name}` here, which takes {}", kind.options()),
                    ));
                }
            }
            if !input.is_empty() {
                input.parse::<Token![,]>()?;
            }
        }
        Ok(options)
    }
}

fn page(variant: &Variant) -> syn::Result<Page> {
    let mut attrs = variant
        .attrs
        .iter()
        .filter_map(|attr| Some((Kind::of(attr)?, attr)));
    let Some((kind, attr)) = attrs.next() else {
        return Err(syn::Error::new(
            variant.ident.span(),
            format!(
                "`{}` has no address: give it `#[route(\"/…\")]`, `#[nest(\"/…\")]` for a route held in it, or `#[not_found]`",
                variant.ident
            ),
        ));
    };
    if let Some((_, second)) = attrs.next() {
        return Err(syn::Error::new(
            second.span(),
            "a variant stands at one address; an older one it is still read at is `was = \"/…\"`",
        ));
    }
    let fields = fields(variant)?;
    if kind == Kind::NotFound {
        return not_found_page(variant, attr, fields);
    }

    let reach = match kind {
        Kind::Nested => Reach::Prefix,
        Kind::Page | Kind::NotFound => Reach::Whole,
    };
    let (pattern, options) = attr.parse_args_with(|input: ParseStream<'_>| {
        let pattern = Pattern::parse(input.parse()?, reach)?;
        if !input.is_empty() {
            input.parse::<Token![,]>()?;
        }
        Ok((pattern, Options::parse(input, kind)?))
    })?;
    let was = options
        .was
        .into_iter()
        .map(|text| Pattern::parse(text, reach))
        .collect::<syn::Result<Vec<Pattern>>>()?;
    let inner = match kind {
        Kind::Nested => Some(nested_field(variant, &fields, &pattern)?),
        Kind::Page | Kind::NotFound => None,
    };
    for pattern in std::iter::once(&pattern).chain(&was) {
        check_names(variant, &fields, pattern, inner)?;
    }
    let listed = match (options.pages, options.unlisted) {
        (Some(_), Some(unlisted)) => {
            return Err(syn::Error::new(
                unlisted.span(),
                "`pages` lists pages and `unlisted` lists none",
            ));
        }
        (Some(pages), None) if pattern.names().next().is_none() => {
            return Err(syn::Error::new(
                pages.span(),
                format!(
                    "`{}` names no field, so what it shows is listed already",
                    pattern.text.value()
                ),
            ));
        }
        (Some(pages), None) => Listed::From(pages),
        (None, Some(_)) => Listed::Unlisted,
        (None, None) => Listed::All,
    };
    let address = Address {
        pattern,
        was,
        listed,
    };
    Ok(Page {
        ident: variant.ident.clone(),
        fields,
        title: options.title,
        shows: match inner {
            Some(inner) => Shows::Nested {
                address,
                inner,
                params: options.params,
            },
            None => Shows::Page(address),
        },
    })
}

fn not_found_page(variant: &Variant, attr: &Attribute, fields: Vec<Field>) -> syn::Result<Page> {
    let options = match &attr.meta {
        syn::Meta::Path(_) => Options::default(),
        _ => {
            attr.parse_args_with(|input: ParseStream<'_>| Options::parse(input, Kind::NotFound))?
        }
    };
    if fields.len() != 1 || fields[0].is_params {
        return Err(syn::Error::new(
            variant.ident.span(),
            format!(
                "the page for an unknown address holds that address and nothing else: `{}(Location)`",
                variant.ident
            ),
        ));
    }
    Ok(Page {
        ident: variant.ident.clone(),
        fields,
        title: options.title,
        shows: Shows::NotFound,
    })
}

fn fields(variant: &Variant) -> syn::Result<Vec<Field>> {
    let mut fields: Vec<Field> = Vec::with_capacity(variant.fields.len());
    for (at, field) in variant.fields.iter().enumerate() {
        let marks = field.attrs.iter().filter(|a| a.path().is_ident("params"));
        let mut is_params = false;
        for mark in marks {
            mark.meta.require_path_only()?;
            if is_params || fields.iter().any(|field| field.is_params) {
                return Err(syn::Error::new(
                    mark.span(),
                    "a page has one set of parameters: put them in one struct",
                ));
            }
            is_params = true;
        }
        let (member, binding) = match &field.ident {
            Some(name) => (Member::Named(name.clone()), name.clone()),
            None => (Member::Unnamed(Index::from(at)), format_ident!("__{at}")),
        };
        fields.push(Field {
            member,
            binding,
            ty: field.ty.clone(),
            is_params,
        });
    }
    Ok(fields)
}

/// Which field of a `#[nest]` holds the nested route: the one its pattern does not name.
fn nested_field(variant: &Variant, fields: &[Field], pattern: &Pattern) -> syn::Result<usize> {
    if let Some(field) = fields.iter().find(|field| field.is_params) {
        return Err(syn::Error::new(
            field.ty.span(),
            "parameters stand on the pages of the nested route, so they are marked there, and listed here with `params(…)` for a page to change them",
        ));
    }
    let mut left = fields
        .iter()
        .enumerate()
        .filter(|(_, field)| !pattern.names().any(|name| *name == field.binding));
    match (left.next(), left.next()) {
        (Some((at, _)), None) => Ok(at),
        (None, _) => Err(syn::Error::new(
            variant.ident.span(),
            format!(
                "`{}` holds no route: `#[nest]` is for a variant with another route in it",
                variant.ident
            ),
        )),
        (Some(_), Some((_, second))) => Err(syn::Error::new(
            second.ty.span(),
            "a `#[nest]` holds one route, and its pattern names every other field",
        )),
    }
}

/// Holds every field to one part of `pattern`, and every name in it to a field.
fn check_names(
    variant: &Variant,
    fields: &[Field],
    pattern: &Pattern,
    inner: Option<usize>,
) -> syn::Result<()> {
    let written = pattern.text.value();
    for name in pattern.names() {
        let is_a_field = fields.iter().any(|field| {
            matches!(&field.member, Member::Named(own) if own == name) && !field.is_params
        });
        if !is_a_field {
            return Err(syn::Error::new(
                pattern.text.span(),
                format!("`:{}` names no field of `{}`", name.unraw(), variant.ident),
            ));
        }
    }
    for (at, field) in fields.iter().enumerate() {
        if field.is_params || inner == Some(at) || pattern.names().any(|n| *n == field.binding) {
            continue;
        }
        let message = match &field.member {
            Member::Named(name) => {
                let name = name.unraw();
                format!(
                    "`{written}` does not say `{name}`: write `:{name}` in it, or mark the field `#[params]`"
                )
            }
            Member::Unnamed(_) => format!(
                "`{written}` cannot say a field with no name: give it one and write it as `:name`, or mark it `#[params]`"
            ),
        };
        return Err(syn::Error::new(field.ty.span(), message));
    }
    Ok(())
}

fn refuse_same_shape(pages: &[Page]) -> syn::Result<()> {
    let mut read: Vec<(&Ident, &Pattern)> = Vec::new();
    for page in pages {
        for pattern in page.patterns() {
            let same = read.iter().find(|(_, other)| other.is_same_shape(pattern));
            if let Some((other, earlier)) = same {
                return Err(syn::Error::new(
                    pattern.text.span(),
                    format!(
                        "`{}` of `{}` and `{}` of `{other}` are the same address",
                        pattern.text.value(),
                        page.ident,
                        earlier.text.value(),
                    ),
                ));
            }
            read.push((&page.ident, pattern));
        }
    }
    Ok(())
}

fn refuse_second_not_found(pages: &[Page]) -> syn::Result<()> {
    let mut unknown = pages
        .iter()
        .filter(|page| matches!(page.shows, Shows::NotFound));
    let (Some(first), Some(second)) = (unknown.next(), unknown.next()) else {
        return Ok(());
    };
    Err(syn::Error::new(
        second.ident.span(),
        format!(
            "`{}` is the page for an unknown address already",
            first.ident
        ),
    ))
}

fn to_location(pages: &[Page]) -> TokenStream2 {
    let arms = pages.iter().map(|page| {
        let bound = page.bound();
        let Some(address) = page.address() else {
            let location = &page.fields[0].binding;
            return quote!(#bound => ::core::clone::Clone::clone(#location),);
        };
        let root = quote!(::telar::Location::root());
        let path = address.pattern.parts.iter().fold(root, |path, part| match part {
            Part::Literal(text) => quote!(#path.segment(#text)),
            Part::One(name) => {
                let field = page.field(name);
                let (binding, ty) = (&field.binding, &field.ty);
                let text = quote_spanned!(field.at()=> <#ty as ::telar::RouteValue>::to_text(#binding));
                quote!(#path.segment(#text))
            }
            Part::Rest(name) => {
                let field = page.field(name);
                let binding = &field.binding;
                quote_spanned!(field.at()=> ::telar::__markup::route_parts::with_rest(#path, #binding))
            }
        });
        let location = match (page.inner(), page.params()) {
            (Some(Field { binding, ty, .. }), _) => quote! {
                ::telar::__markup::route_parts::under(#path, &<#ty as ::telar::Route>::to_location(#binding))
            },
            (None, Some(field)) => {
                let (binding, ty) = (&field.binding, &field.ty);
                quote_spanned!(field.at()=> ::telar::__markup::route_parts::with_params::<#ty>(#path, #binding))
            }
            (None, None) => path,
        };
        quote!(#bound => #location,)
    });
    quote! {
        fn to_location(&self) -> ::telar::Location {
            match self {
                #(#arms)*
            }
        }
    }
}

/// A closure that reads `__location` by `pattern`, answering `None` where it does not match, and where the nested route, asked by `nested`, has nothing there.
fn read_by(
    page: &Page,
    pattern: &Pattern,
    nested: impl Fn(&Type, TokenStream2) -> TokenStream2,
) -> TokenStream2 {
    let depth = pattern.parts.len();
    let segments: Vec<Ident> = (0..depth)
        .map(|at| format_ident!("__segment_{at}"))
        .collect();
    let taken = pattern
        .parts
        .iter()
        .zip(&segments)
        .map(|(part, segment)| match part {
            Part::Rest(_) => quote!(#segment @ ..),
            Part::Literal(_) | Part::One(_) => quote!(#segment),
        })
        .chain((pattern.reach == Reach::Prefix).then(|| quote!(..)));
    let literals = pattern
        .parts
        .iter()
        .zip(&segments)
        .filter_map(|(part, segment)| match part {
            Part::Literal(text) => Some(quote! {
                if #segment.as_str() != #text {
                    return ::core::option::Option::None;
                }
            }),
            Part::One(_) | Part::Rest(_) => None,
        });
    let built = page.built(|field| {
        let ty = &field.ty;
        if field.is_params {
            return quote_spanned!(field.at()=> <#ty as ::telar::RouteParams>::from_params(__location.params()));
        }
        let named = pattern
            .parts
            .iter()
            .zip(&segments)
            .find_map(|(part, segment)| match part {
                Part::One(name) if *name == field.binding => {
                    Some(quote_spanned!(field.at()=> <#ty as ::telar::RouteValue>::from_text(#segment)?))
                }
                Part::Rest(name) if *name == field.binding => Some(
                    quote_spanned!(field.at()=> ::telar::__markup::route_parts::read_rest(#segment)?),
                ),
                _ => None,
            });
        named.unwrap_or_else(|| {
            let below = quote!(::telar::__markup::route_parts::below(&__location, #depth));
            nested(ty, below)
        })
    });
    quote! {
        || {
            let [#(#taken),*] = __location.segments() else {
                return ::core::option::Option::None;
            };
            #(#literals)*
            ::core::option::Option::Some(#built)
        }
    }
}

fn by_precedence<'a>(
    pages: impl Iterator<Item = &'a Page>,
) -> impl Iterator<Item = (&'a Page, &'a Pattern)> {
    let mut read: Vec<(&Page, &Pattern)> = pages
        .flat_map(|page| page.patterns().map(move |pattern| (page, pattern)))
        .collect();
    read.sort_by(|(_, a), (_, b)| a.precedence(b));
    read.into_iter()
}

fn from_location(pages: &[Page]) -> TokenStream2 {
    let read = by_precedence(pages.iter()).map(|(page, pattern)| {
        read_by(
            page,
            pattern,
            |ty, below| quote!(<#ty as ::telar::Route>::from_location(&#below)?),
        )
    });
    quote! {
        #[allow(unused_variables)]
        fn from_location(__location: &::telar::Location) -> ::core::option::Option<Self> {
            ::core::option::Option::<Self>::None #(.or_else(#read))*
        }
    }
}

/// The page of a nested route that has one for an unknown address under it, then this route's own.
fn not_found(pages: &[Page]) -> TokenStream2 {
    let nested =
        by_precedence(pages.iter().filter(|page| page.inner().is_some())).map(|(page, pattern)| {
            read_by(
                page,
                pattern,
                |ty, below| quote!(<#ty as ::telar::Route>::not_found(#below)?),
            )
        });
    let own = pages
        .iter()
        .filter(|page| matches!(page.shows, Shows::NotFound))
        .map(|page| {
            let built = page.built(|field| quote_spanned!(field.at()=> __location));
            quote!(|| ::core::option::Option::Some(#built))
        });
    let read: Vec<TokenStream2> = nested.chain(own).collect();
    if read.is_empty() {
        return TokenStream2::new();
    }
    quote! {
        fn not_found(__location: ::telar::Location) -> ::core::option::Option<Self> {
            ::core::option::Option::<Self>::None #(.or_else(#read))*
        }
    }
}

fn title(pages: &[Page]) -> TokenStream2 {
    let arms: Vec<TokenStream2> = pages
        .iter()
        .filter_map(|page| {
            let bound = page.bound();
            if let Some(title) = &page.title {
                return Some(quote! {
                    #bound => ::core::option::Option::Some(::std::string::String::from(#title)),
                });
            }
            let Field { binding, ty, .. } = page.inner()?;
            Some(quote!(#bound => <#ty as ::telar::Route>::title(#binding),))
        })
        .collect();
    if arms.is_empty() {
        return TokenStream2::new();
    }
    quote! {
        #[allow(unreachable_patterns, unused_variables)]
        fn title(&self) -> ::core::option::Option<::std::string::String> {
            match self {
                #(#arms)*
                _ => ::core::option::Option::None,
            }
        }
    }
}

fn listed(pages: &[Page]) -> TokenStream2 {
    let listed = pages.iter().filter_map(|page| {
        let address = page.address()?;
        match (&address.listed, page.inner()) {
            (Listed::Unlisted, _) => None,
            (Listed::From(pages), _) => Some(quote!(__pages.extend(#pages());)),
            (Listed::All, _) if address.pattern.names().next().is_some() => None,
            (Listed::All, Some(Field { ty, .. })) => {
                let built = page.built(|_| quote!(__inner));
                Some(quote! {
                    __pages.extend(
                        <#ty as ::telar::Route>::pages()
                            .into_iter()
                            .map(|__inner| #built),
                    );
                })
            }
            (Listed::All, None) => {
                let built = page.built(|_| quote!(::core::default::Default::default()));
                Some(quote!(__pages.push(#built);))
            }
        }
    });
    quote! {
        #[allow(unused_mut, clippy::vec_init_then_push)]
        fn pages() -> ::std::vec::Vec<Self> {
            let mut __pages = ::std::vec::Vec::new();
            #(#listed)*
            __pages
        }
    }
}

/// The arms that reach a parameter type, to read it and to change it.
type Arms = (Vec<TokenStream2>, Vec<TokenStream2>);

/// Each type of parameters some page has, with the arms that reach it.
fn params_held(pages: &[Page]) -> Vec<(Type, Arms)> {
    let mut held: Vec<(String, Type, Arms)> = Vec::new();
    let mut hold = |ty: &Type, read: TokenStream2, changed: TokenStream2| {
        let written = ty.to_token_stream().to_string();
        let at = held
            .iter()
            .position(|(other, ..)| *other == written)
            .unwrap_or_else(|| {
                held.push((written, ty.clone(), Arms::default()));
                held.len() - 1
            });
        let (reads, changes) = &mut held[at].2;
        reads.push(read);
        changes.push(changed);
    };
    for page in pages {
        let ident = &page.ident;
        if let Some(Field { member, ty, .. }) = page.params() {
            let arm = quote! {
                Self::#ident { #member: __params, .. } => ::core::option::Option::Some(__params),
            };
            hold(ty, arm.clone(), arm);
        }
        let Shows::Nested { params, .. } = &page.shows else {
            continue;
        };
        let Some(Field {
            member, ty: inner, ..
        }) = page.inner()
        else {
            continue;
        };
        for ty in params {
            let arm = |method: &str| {
                let method = Ident::new(method, Span::call_site());
                quote! {
                    Self::#ident { #member: __inner, .. } =>
                        <#inner as ::telar::HoldsParams<#ty>>::#method(__inner),
                }
            };
            hold(ty, arm("params"), arm("params_mut"));
        }
    }
    held.into_iter().map(|(_, ty, arms)| (ty, arms)).collect()
}

#[cfg(test)]
#[path = "route.test.rs"]
mod tests;
