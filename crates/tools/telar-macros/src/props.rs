//! The `Props` derive: a typed builder whose `build()` exists only once every required prop is set.

use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, format_ident, quote};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Expr, Fields, Ident, Type};
use telar_project::props::{
    Component, Doc, FormerProp, InPlaceOf, PropDeclaration, PropsDeclaration, argument_of,
};

use crate::props_schema::{self, Control};

/// A [`PropDeclaration`] with what the builder and the schema work out from it: its control, checked, and the closure or the template its setter takes.
pub struct Prop {
    pub name: Ident,
    pub ty: Type,
    /// `None` for a required prop. `Some(None)` for `#[props(default)]`, `Some(Some(expr))` for `#[props(default = expr)]`.
    pub default: Option<Option<Expr>>,
    /// `#[props(into)]`: the setter takes `impl Into<T>` rather than `T`.
    pub into: bool,
    /// `#[props(some)]`: the field is `Option<Inner>` and the setter takes the `Inner`, wrapping it. What makes "this prop was given" the callee's business rather than the caller's.
    ///
    /// Its `maybe_<name>` and a `.rsx` call naming a value take the `Option` too, so a component hands on one it holds without deciding for the callee whether it was given.
    pub some: bool,
    /// `#[props(doc = …)]`, or else the field's doc comment.
    pub doc: Doc,
    pub control: Option<Control>,
    /// What a field holding a `Handler<fn(…)>`, or with `some` an `Option` of one, is called with: its setter takes a closure of those arguments.
    pub callback: Option<Callback>,
    /// `#[props(excludes(a, b))]`: props that cannot be set together with this one. Checked by the builder's types, and symmetric: after `a`, this one cannot be set either.
    pub excludes: Vec<Ident>,
    /// `#[props(fills(label))]`: the required prop that takes its value from this one, by `From<&T>` of what this one holds, where a call sets this one and not that.
    pub fills: Option<Ident>,
    /// The `T` of a field holding a `Template<T>`: what its markup is built from, which its `__template_<name>` setter hands the closure.
    pub template: Option<Type>,
    /// `#[props(retypes)]`: setting this prop changes the type parameter with a default that its type names to the type of the value set.
    pub retypes: bool,
}

/// One `excludes` declaration: the prop that states it, the props it cannot be set with, and the types that carry the conflict through the builder.
struct Exclusion {
    left: Ident,
    right: Vec<Ident>,
    param: Ident,
    open: Ident,
    left_set: Ident,
    right_set: Ident,
    left_guard: Ident,
    right_guard: Ident,
}

#[derive(Clone, Copy)]
enum Side {
    Left,
    Right,
}

impl Exclusion {
    fn new(struct_name: &Ident, index: usize, left: &Prop) -> Self {
        let joined = |separator: &str| {
            left.excludes
                .iter()
                .map(pascal)
                .collect::<Vec<_>>()
                .join(separator)
        };
        let (and, or) = (joined("And"), joined("Or"));
        let left_pascal = pascal(&left.name);
        Exclusion {
            left: left.name.clone(),
            right: left.excludes.clone(),
            param: format_ident!("__E{index}"),
            open: format_ident!("{struct_name}{left_pascal}Excludes{and}Open"),
            left_set: format_ident!("{struct_name}{left_pascal}Excludes{and}"),
            right_set: format_ident!("{struct_name}{or}Excludes{left_pascal}"),
            left_guard: format_ident!("{struct_name}{left_pascal}Without{or}"),
            right_guard: format_ident!("{struct_name}{or}Without{left_pascal}"),
        }
    }

    fn side_of(&self, prop: &Ident) -> Option<Side> {
        if *prop == self.left {
            Some(Side::Left)
        } else if self.right.contains(prop) {
            Some(Side::Right)
        } else {
            None
        }
    }

    fn guard(&self, side: Side) -> &Ident {
        match side {
            Side::Left => &self.left_guard,
            Side::Right => &self.right_guard,
        }
    }

    fn set(&self, side: Side) -> &Ident {
        match side {
            Side::Left => &self.left_set,
            Side::Right => &self.right_set,
        }
    }

    fn definitions(&self, vis: &syn::Visibility) -> TokenStream2 {
        let Exclusion {
            open,
            left_set,
            right_set,
            left_guard,
            right_guard,
            ..
        } = self;
        quote! {
            /// Neither side of an exclusion has been set yet.
            #[doc(hidden)]
            #vis struct #open;
            /// The prop that states the exclusion was set, so the props it excludes cannot be.
            #[doc(hidden)]
            #vis struct #left_set;
            /// One of the props an exclusion names was set, so the prop that states it cannot be.
            #[doc(hidden)]
            #vis struct #right_set;
            #[doc(hidden)]
            #vis trait #left_guard {}
            impl #left_guard for #open {}
            impl #left_guard for #left_set {}
            #[doc(hidden)]
            #vis trait #right_guard {}
            impl #right_guard for #open {}
            impl #right_guard for #right_set {}
        }
    }
}

/// A callback prop's handler, and the arguments and the answer of the closure its setter takes.
pub struct Callback {
    /// The `Handler<…>` type as the field writes it.
    handler: Type,
    arguments: Vec<Type>,
    /// `-> R`, or nothing for a callback that answers nothing.
    output: syn::ReturnType,
    /// Whether the field holds an `Option` of the handler.
    optional: bool,
}

impl Callback {
    /// The function type the handler is named by, `fn(A, B)` or `fn(A) -> R`, which [`IntoHandler`](telar::IntoHandler) is keyed on.
    fn signature(&self) -> TokenStream2 {
        let (arguments, output) = (&self.arguments, &self.output);
        quote! { fn(#(#arguments),*) #output }
    }

    /// The bound of the closure the prop's setter takes.
    fn closure(&self) -> TokenStream2 {
        let (arguments, output) = (&self.arguments, &self.output);
        quote! { impl ::core::ops::Fn(#(#arguments),*) #output + 'static }
    }

    /// This callback with each of its types as `retyped` writes it.
    fn retyped(&self, retyped: impl Fn(&Type) -> Type) -> Self {
        Self {
            handler: retyped(&self.handler),
            arguments: self.arguments.iter().map(&retyped).collect(),
            output: match &self.output {
                syn::ReturnType::Default => syn::ReturnType::Default,
                syn::ReturnType::Type(arrow, ty) => {
                    syn::ReturnType::Type(*arrow, Box::new(retyped(ty)))
                }
            },
            optional: self.optional,
        }
    }
}

impl Prop {
    fn is_required(&self) -> bool {
        self.default.is_none()
    }

    /// The setter's parameter type and the expression that stores it.
    ///
    /// **`impl Into<T>` is opt-in, and that is not timidity.** A generic parameter leaves a literal's type unconstrained, so it falls back — `.size(20.0)` infers `f64` and needs `f32: From<f64>`, which does not exist (a warning today, a hard error soon), and `.span(5)` infers `i32` and needs `u32: From<i32>`, which is an error already. Coercion is right for a prop whose type exists to accept several shapes, `Reactive<T>` above all; it is wrong for a plain number. Declaring it means forgetting it fails loudly on the author's line instead of quietly bending a literal.
    ///
    /// **`some` and `into` are separate knobs because they answer separate questions.** `Option<Reactive< String>>` wants both — the caller writes `title:"Export"` and means `Some(Reactive::from(…))`. But `Option<Rc<dyn Fn(&Key)>>` wants only `some`: a shared closure reaches its `dyn` type by unsizing, which is a coercion at a known parameter type and not an `Into` a generic can find. Folding them into one attribute makes one of those two cases impossible to express.
    ///
    /// **A callback's setter is bounded by `Fn` itself**, since that bound is the only one rustc reads a closure's argument types from: through an `Into<Handler<fn(bool)>>`, `.on_toggle(|on| …)` would need `|on: bool|`.
    fn setter_param(&self) -> (TokenStream2, TokenStream2) {
        let ty = &self.ty;
        if let Some(callback) = &self.callback {
            let handler = &callback.handler;
            let held = quote! { <#handler as ::core::convert::From<_>>::from(value) };
            return (
                callback.closure(),
                match callback.optional {
                    true => quote! { ::core::option::Option::Some(#held) },
                    false => held,
                },
            );
        }
        let inner = self.some.then(|| option_inner(ty)).flatten();
        let (param_ty, value) = match &inner {
            Some(inner) => (inner, quote! { ::core::option::Option::Some(value) }),
            None => (ty, quote! { value }),
        };
        if let Some(read) = reactive_inner(param_ty) {
            return (
                quote! { impl ::telar::IntoReactive<#read> },
                match inner.is_some() {
                    true => quote! {
                        ::core::option::Option::Some(::telar::IntoReactive::into_reactive(value))
                    },
                    false => quote! { ::telar::IntoReactive::into_reactive(value) },
                },
            );
        }
        match self.into {
            true => (
                quote! { impl ::core::convert::Into<#param_ty> },
                match inner.is_some() {
                    true => quote! { ::core::option::Option::Some(value.into()) },
                    false => quote! { value.into() },
                },
            ),
            false if is_number(param_ty) => (
                quote! { impl ::telar::__markup::PropNumber<#param_ty> },
                match inner.is_some() {
                    true => quote! {
                        ::core::option::Option::Some(::telar::__markup::PropNumber::into_prop(value))
                    },
                    false => quote! { ::telar::__markup::PropNumber::into_prop(value) },
                },
            ),
            false => (quote! { #param_ty }, value),
        }
    }

    /// What an optional prop that is no callback holds, the `T` of its `Option<T>`, and the [`prop_kind`](telar::__markup::prop_kind) its own setter takes a value as, decided in the order [`setter_param`](Self::setter_param) decides it. `None` for a callback or a prop that is not `some`.
    fn optional_value(&self) -> Option<(Type, TokenStream2)> {
        if self.callback.is_some() {
            return None;
        }
        let inner = self.some.then(|| option_inner(&self.ty)).flatten()?;
        let kind = match (
            reactive_inner(&inner).is_some(),
            self.into,
            is_number(&inner),
        ) {
            (true, _, _) => quote! { Reading },
            (false, true, _) => quote! { Converted },
            (false, false, true) => quote! { Numeric },
            (false, false, false) => quote! { Exact },
        };
        Some((inner, quote! { ::telar::__markup::prop_kind::#kind }))
    }

    /// `maybe_<name>`, on every optional `some` prop and every callback prop: what a value held already is handed on with, as an `Option`, the way a component hands its own prop to one it calls. `None` leaves the prop as it was, which is why a callback prop always has a default.
    ///
    /// A `None` still takes the prop's place among the props it excludes, since whether it holds a value cannot be known when the call is compiled. `returns` is the builder the setter gives back, and `rebuild` makes it from the prop's new value.
    fn maybe_setter(
        &self,
        returns: &TokenStream2,
        rebuild: &dyn Fn(&TokenStream2) -> TokenStream2,
    ) -> TokenStream2 {
        let name = &self.name;
        let rebuilt = rebuild(&quote! { held });
        let Some(callback) = &self.callback else {
            let Some((inner, _)) = self.optional_value() else {
                return quote! {};
            };
            let maybe = format_ident!("maybe_{}", name.unraw());
            let doc = format!(
                "[`{name}`](Self::{name}) for a value held already as an `Option`, such as a component's own prop handed on: `None` leaves the prop as it was."
            );
            return quote! {
                #[doc = #doc]
                pub fn #maybe(self, value: ::core::option::Option<#inner>) -> #returns {
                    let held = value.or(self.#name);
                    #rebuilt
                }
            };
        };
        let handler = &callback.handler;
        let maybe = format_ident!("maybe_{}", name.unraw());
        let held = match callback.optional {
            true => quote! { value.or(self.#name) },
            false => quote! { value.unwrap_or(self.#name) },
        };
        let doc = format!(
            "[`{name}`](Self::{name}) for a handler held already, such as a component's own callback prop handed on: `None` leaves the prop as it was."
        );
        quote! {
            #[doc = #doc]
            pub fn #maybe(self, value: ::core::option::Option<#handler>) -> #returns {
                let held = #held;
                #rebuilt
            }
        }
    }

    /// `__forward_<name>`: what a `.rsx` call hands a value it names to — a binding, a `props` place, a path — since the markup cannot say what the name holds. The prop's own setter takes it; a `some` prop also the `Option` a caller holds already ([`PropOption`](telar::__markup::PropOption)), and a callback prop, whose setter takes only a closure, a [`Handler`](telar::Handler) or an `Option` of one ([`IntoHandler`](telar::IntoHandler)), each handed to `maybe_<name>`. `returns` is what the prop's own setter returns. A required `some` prop has no `maybe_<name>`: `required` builds what it returns from `value`, the prop's `Option`.
    fn forward_setter(
        &self,
        returns: &TokenStream2,
        required: Option<TokenStream2>,
    ) -> TokenStream2 {
        let name = &self.name;
        let forward = format_ident!("__forward_{}", name.unraw());
        if let Some((inner, kind)) = self.optional_value() {
            let maybe = format_ident!("maybe_{}", name.unraw());
            let store = required.unwrap_or_else(|| quote! { self.#maybe(value) });
            return quote! {
                #[doc(hidden)]
                #[cfg_attr(debug_assertions, track_caller)]
                pub fn #forward<S>(self, value: impl ::telar::__markup::PropOption<#inner, #kind, S>) -> #returns {
                    let value = ::telar::__markup::PropOption::into_option(value);
                    #store
                }
            };
        }
        let Some(callback) = &self.callback else {
            let (param, _) = self.setter_param();
            return quote! {
                #[doc(hidden)]
                #[cfg_attr(debug_assertions, track_caller)]
                pub fn #forward(self, value: #param) -> #returns {
                    self.#name(value)
                }
            };
        };
        let signature = callback.signature();
        let maybe = format_ident!("maybe_{}", name.unraw());
        quote! {
            #[doc(hidden)]
            #[cfg_attr(debug_assertions, track_caller)]
            pub fn #forward(self, value: impl ::telar::IntoHandler<#signature>) -> #returns {
                self.#maybe(::telar::IntoHandler::into_handler(value))
            }
        }
    }

    /// `__template_<name>`, on a prop holding a `Template<T>`: what a `.rsx` call hands the children it built from a value, as the closure building them. Bounded by `Fn(T)` itself, since that bound is the only one rustc reads a closure's argument type from, so the markup's binding is a `T` without the markup naming it. `returns` is what the prop's own setter returns.
    fn template_setter(&self, returns: &TokenStream2) -> TokenStream2 {
        let Some(value) = &self.template else {
            return quote! {};
        };
        let name = &self.name;
        let setter = format_ident!("__template_{}", name.unraw());
        quote! {
            #[doc(hidden)]
            #[cfg_attr(debug_assertions, track_caller)]
            pub fn #setter(
                self,
                build: impl ::core::ops::Fn(#value) -> ::core::result::Result<
                    ::std::vec::Vec<::std::boxed::Box<dyn ::telar::LayoutItem>>,
                    ::telar::LayoutError,
                > + 'static,
            ) -> #returns {
                self.#name(::telar::Template::new(build))
            }
        }
    }

    /// `__follow_<name>`: what a `.rsx` call hands a worked-out value to, as a closure, so the prop's type decides what becomes of it. A `Reactive<T>` prop follows what the value read ([`Reactive::follow`](telar::Reactive::follow)), the value being anything that reads as a `T` ([`IntoReactive`](telar::IntoReactive)), as a color does as a `Tone`; any other takes the value worked out once, a `some` or callback prop anything `__forward_<name>` takes, and panics if working it out read state, since it would never hear that state change: the one case only the run can see. `returns` is what the prop's own setter returns.
    fn follow_setter(&self, props: &Ident, returns: &TokenStream2) -> TokenStream2 {
        let name = &self.name;
        let follow = format_ident!("__follow_{}", name.unraw());
        let target = match self.some {
            true => option_inner(&self.ty).unwrap_or_else(|| self.ty.clone()),
            false => self.ty.clone(),
        };
        if let Some(inner) = reactive_inner(&target) {
            return quote! {
                #[doc(hidden)]
                #[cfg_attr(debug_assertions, track_caller)]
                pub fn #follow<V: ::telar::IntoReactive<#inner>>(
                    self,
                    read: impl Fn() -> V + 'static,
                ) -> #returns {
                    self.#name(::telar::Reactive::<#inner>::follow(read))
                }
            };
        }
        let optional = self.optional_value();
        let setter = match (&self.callback, &optional) {
            (None, None) => name.clone(),
            _ => format_ident!("__forward_{}", name.unraw()),
        };
        let (generics, value) = match (&self.callback, self.into, is_number(&target)) {
            (None, _, _) if let Some((inner, kind)) = &optional => (
                quote! { <V: ::telar::__markup::PropOption<#inner, #kind, S>, S> },
                quote! { V },
            ),
            (Some(callback), _, _) => {
                let signature = callback.signature();
                (
                    quote! { <V: ::telar::IntoHandler<#signature>> },
                    quote! { V },
                )
            }
            (None, true, _) => (quote! { <V: ::core::convert::Into<#target>> }, quote! { V }),
            (None, false, true) => (
                quote! { <V: ::telar::__markup::PropNumber<#target>> },
                quote! { V },
            ),
            (None, false, false) => (quote! {}, quote! { #target }),
        };
        let remedy = match self.callback {
            Some(_) => {
                "read it with `untrack(…)` to take it once, or hand a closure that reads it when it runs"
            }
            None => {
                "declare it `Reactive<…>` to follow what it reads, or read it with `untrack(…)` to take it once"
            }
        };
        let message = format!(
            "`{}` of `{props}` takes a value worked out once, and the one it was handed read state, which it would never hear change: {remedy}",
            name.unraw()
        );
        quote! {
            #[doc(hidden)]
            #[track_caller]
            pub fn #follow #generics(self, read: impl FnOnce() -> #value) -> #returns {
                let (value, read_state) = ::telar::__markup::reads_state(read);
                if read_state {
                    ::core::panic!(#message);
                }
                self.#setter(value)
            }
        }
    }
}

/// What a `Handler<fn(A, B) -> R>` is called with, `[A, B]`, and answers, `-> R`, both nothing for a bare `Handler`, written by any path that ends in it; `None` for any other type. A handler named by anything but its `fn(…)` is refused, since the closure its setter takes is spelled from it.
fn handler_signature(ty: &Type) -> Result<Option<(Vec<Type>, syn::ReturnType)>, syn::Error> {
    let Type::Path(path) = ty else {
        return Ok(None);
    };
    let Some(last) = path.path.segments.last() else {
        return Ok(None);
    };
    if path.qself.is_some() || last.ident != "Handler" {
        return Ok(None);
    }
    let signature = match &last.arguments {
        syn::PathArguments::None => return Ok(Some((Vec::new(), syn::ReturnType::Default))),
        syn::PathArguments::AngleBracketed(args) => {
            match args.args.iter().collect::<Vec<_>>()[..] {
                [syn::GenericArgument::Type(Type::FnPtr(signature))] => Some(signature),
                _ => None,
            }
        }
        syn::PathArguments::Parenthesized(_) => None,
    };
    match signature {
        Some(signature) => Ok(Some((
            signature.inputs.iter().map(|arg| arg.ty.clone()).collect(),
            signature.output.clone(),
        ))),
        None => Err(syn::Error::new(
            last.arguments.span(),
            "a callback prop names what its handler is called with as `Handler<fn(…)>`, since its setter takes a closure of that type",
        )),
    }
}

/// The callback a field holds: a `Handler<fn(…)>`, or with `some` an `Option` of one. Refuses the declarations its setters cannot serve: `into`, which the closure setter leaves nothing to convert; an `Option` without `some`, whose setter would take the `Option` rather than the closure; and no default, since a `None` handed to `maybe_<name>` leaves the prop as it was and a required prop has nothing to be.
fn callback_of(
    name: &Ident,
    ty: &Type,
    some: bool,
    into: bool,
    defaulted: bool,
) -> Result<Option<Callback>, syn::Error> {
    let key = name.unraw();
    if !some
        && let Some(inner) = option_inner(ty)
        && handler_signature(&inner)?.is_some()
    {
        return Err(syn::Error::new(
            ty.span(),
            format!(
                "`{key}` holds an optional callback, which is `#[props(some, default)]`: its setter takes the closure, and `maybe_{key}` the `Option` of a handler held already"
            ),
        ));
    }
    let held = some.then(|| option_inner(ty)).flatten();
    let optional = held.is_some();
    let handler = held.unwrap_or_else(|| ty.clone());
    let Some((arguments, output)) = handler_signature(&handler)? else {
        return Ok(None);
    };
    if into {
        return Err(syn::Error::new(
            name.span(),
            format!(
                "`{key}` is a callback, whose setter takes a closure and whose `maybe_{key}` takes a handler held already: drop `into`, which leaves nothing to convert"
            ),
        ));
    }
    if !defaulted {
        return Err(syn::Error::new(
            name.span(),
            format!(
                "`{key}` is a callback, which needs a default, since a `None` handed on through `maybe_{key}` leaves the prop as it was: declare it `#[props(some, default)]` on an `Option<Handler<…>>`, unset until a caller sets it"
            ),
        ));
    }
    Ok(Some(Callback {
        handler,
        arguments,
        output,
        optional,
    }))
}

/// How the setters of a prop that fills a required one say it: the bound of that prop's slot, the slot's type once filled, and the expressions that work out the value and store it there.
struct Filling {
    slot: Ident,
    bounded: TokenStream2,
    after: TokenStream2,
    /// The filled prop's field, taking its value from `held`, the `Option` the filling prop is about to hold.
    stored: TokenStream2,
    field: Ident,
}

impl Filling {
    fn new(props: &Ident, prop: &Prop, target: &Prop, slot: &Ident) -> Self {
        let (ty, field) = (&target.ty, &target.name);
        let message = format!(
            "`{}` of `{props}` was handed a `None`, which leaves the required `{}` with nothing to be: write it too",
            prop.name.unraw(),
            field.unraw()
        );
        Self {
            slot: slot.clone(),
            bounded: quote! { #slot: ::telar::__markup::PropSlot<#ty> },
            after: quote! { <#slot as ::telar::__markup::PropSlot<#ty>>::Filled },
            stored: quote! {
                ::telar::__markup::PropSlot::<#ty>::fill(self.#field, || match &held {
                    ::core::option::Option::Some(held) => <#ty as ::core::convert::From<_>>::from(held),
                    ::core::option::Option::None => ::core::panic!(#message),
                })
            },
            field: field.clone(),
        }
    }
}

/// The `T` of a field holding a `Template<T>`, or `None` for any other type. Refuses the declarations its setter cannot serve: an `Option` of one, since a template the call does not hand is the default already and builds nothing, and `some` or `into`, which leave nothing to wrap or convert.
fn template_of(
    name: &Ident,
    ty: &Type,
    some: bool,
    into: bool,
) -> Result<Option<Type>, syn::Error> {
    let key = name.unraw();
    if option_inner(ty)
        .as_ref()
        .is_some_and(|inner| argument_of(inner, "Template").is_some())
    {
        return Err(syn::Error::new(
            ty.span(),
            format!(
                "`{key}` holds an optional template, which is `#[props(default)] pub {key}: Template<…>`: a template the call does not hand builds nothing, and `is_handed` tells it apart"
            ),
        ));
    }
    let Some(value) = argument_of(ty, "Template").cloned() else {
        return Ok(None);
    };
    if some || into {
        return Err(syn::Error::new(
            name.span(),
            format!(
                "`{key}` is a template, whose setter takes the `Template` itself and whose markup hands it the closure building it: drop `some` and `into`"
            ),
        ));
    }
    Ok(Some(value))
}

/// `T` when `ty` is a `Reactive<T>`, written by any path that ends in it.
fn reactive_inner(ty: &Type) -> Option<Type> {
    argument_of(ty, "Reactive").cloned()
}

/// Whether `ty` is a primitive number, whose setter also takes the [`Int`](telar::__markup::Int) or [`Float`](telar::__markup::Float) a `.rsx` literal is handed over as. Only these: a Rust literal reaching the setter still has the one integer or float type to be.
fn is_number(ty: &Type) -> bool {
    const NUMBERS: [&str; 12] = [
        "i8", "i16", "i32", "i64", "isize", "u8", "u16", "u32", "u64", "usize", "f32", "f64",
    ];
    match ty {
        Type::Path(path) => {
            path.qself.is_none()
                && path
                    .path
                    .get_ident()
                    .is_some_and(|ident| NUMBERS.iter().any(|n| ident == n))
        }
        _ => false,
    }
}

/// A type parameter with a default, `K = Unkeyed`: the builder starts at the default, and setting a prop marked `retypes` whose type names it, `key: K`, `on_activate: Option<Handler<fn(K)>>` or `groups: Option<Handler<fn(Book) -> Vec<K>>>`, changes it to the type of the value set. Every other prop naming it follows it, at the type it stands at when that prop is set.
struct Retyped {
    param: Ident,
    bounds: syn::punctuated::Punctuated<syn::TypeParamBound, syn::Token![+]>,
    default: Type,
    /// Every prop whose type names it: a prop that retypes it starts each of the others again at the new type.
    naming: Vec<Ident>,
    /// The builder's parameter saying whether it still stands at its default, [`open`](Self::open), or a prop naming it was set, [`fixed`](Self::fixed): only an open one is retyped, since a prop set already holds a value of the type before.
    state: Ident,
    open: Ident,
    fixed: Ident,
}

impl Retyped {
    fn names(&self, prop: &Prop) -> bool {
        self.naming.contains(&prop.name)
    }

    /// The parameter as a builder of `prop` names it before its setter and after: open and then fixed for a prop that retypes it, standing as it is and then fixed for one that follows it, and as it is for one that does not name it.
    fn state_of(&self, prop: &Prop) -> (TokenStream2, TokenStream2) {
        let (state, fixed) = (&self.state, &self.fixed);
        match (self.names(prop), prop.retypes) {
            (true, true) => (quote! { #fixed }, quote! { #fixed }),
            (true, false) => (quote! { #state }, quote! { #fixed }),
            (false, _) => (quote! { #state }, quote! { #state }),
        }
    }

    /// Whether an impl of `prop`'s setters declares the state parameter: every one but those of a prop that retypes it, which are written for a fixed state, and for an open one apart.
    fn declared_by(&self, prop: &Prop) -> bool {
        !(self.names(prop) && prop.retypes)
    }

    fn definitions(&self, struct_name: &Ident, vis: &syn::Visibility) -> TokenStream2 {
        let (open, fixed, param) = (&self.open, &self.fixed, &self.param);
        let open_doc = format!(
            "`{param}` of `{struct_name}` still stands at its default: a prop that retypes it may change it."
        );
        let fixed_doc = format!(
            "`{param}` of `{struct_name}` is fixed: a prop naming it was set, so every prop naming it takes a value of the type it stands at."
        );
        quote! {
            #[doc = #open_doc]
            #[doc(hidden)]
            #vis struct #open;
            #[doc = #fixed_doc]
            #[doc(hidden)]
            #vis struct #fixed;
        }
    }
}

/// What the setters a prop that retypes a parameter has while the parameter is open are written over.
struct OpenSetters<'a> {
    input: &'a DeriveInput,
    props: &'a [Prop],
    builder: &'a Ident,
    named: &'a [TokenStream2],
    declared: &'a [TokenStream2],
    /// The builder's parameters after the struct's own, as the impl declares them, and as it names them before the setter and after: its slots, its exclusions and the states of the parameters with a default, this one's open before and fixed after.
    held_declared: Vec<TokenStream2>,
    held_before: Vec<TokenStream2>,
    held_after: Vec<TokenStream2>,
}

impl Retyped {
    /// The setters of `prop`, which retypes this parameter, on a builder where it is still open: each takes a value of any type the bounds admit and returns the builder holding that type, fixed, every other prop naming the parameter started again at its default of the new type. A plain prop's setter takes the value and its `__forward_` and `__follow_` setters what a `.rsx` call hands; a callback's takes a closure, its `maybe_` a handler held already, and its `__forward_` and `__follow_` anything that makes one.
    fn open_setters(&self, prop: &Prop, at: &OpenSetters<'_>) -> TokenStream2 {
        let OpenSetters {
            input,
            props,
            builder,
            named,
            declared,
            held_declared,
            held_before,
            held_after,
        } = at;
        let given = format_ident!("__{}Given", self.param);
        let given_ty = quote! { #given };
        let retyped = |ty: &Type| substituted(ty, &self.param, &given_ty);
        let lead = named
            .iter()
            .zip(input.generics.type_params())
            .map(|(ident, param)| match param.ident == self.param {
                true => given_ty.clone(),
                false => ident.clone(),
            });
        let impl_params = angled(declared.iter().chain(held_declared).cloned());
        let before = angled(named.iter().chain(held_before).cloned());
        let after = angled(lead.chain(held_after.iter().cloned()));
        let returns = quote! { #builder #after };
        let where_clause = &input.generics.where_clause;
        let bounds = &self.bounds;
        let generic = quote! { #given: #bounds };
        let rebuilt = |value: &TokenStream2| {
            let fields = props.iter().map(|p| {
                let field = &p.name;
                if p.name == prop.name {
                    return quote! { #field: #value };
                }
                if !self.names(p) {
                    return quote! { #field: self.#field };
                }
                let started = match &p.default {
                    Some(Some(expr)) => quote! { #expr },
                    _ => {
                        let ty = retyped(&p.ty);
                        quote! { <#ty as ::core::default::Default>::default() }
                    }
                };
                quote! { #field: #started }
            });
            quote! {
                #builder { #(#fields,)* __excludes: ::core::marker::PhantomData }
            }
        };
        let name = &prop.name;
        let forward = format_ident!("__forward_{}", name.unraw());
        let follow = format_ident!("__follow_{}", name.unraw());
        let read_state = |remedy: &str| {
            format!(
                "`{}` of `{}` takes a value worked out once, and the one it was handed read state, which it would never hear change: {remedy}",
                name.unraw(),
                input.ident
            )
        };
        let setters = match &prop.callback {
            None => {
                let ty = retyped(&prop.ty);
                let body = rebuilt(&quote! { value });
                let message = read_state("read it with `untrack(…)` to take it once");
                quote! {
                    pub fn #name<#generic>(self, value: #ty) -> #returns {
                        #body
                    }

                    #[doc(hidden)]
                    pub fn #forward<#generic>(self, value: #ty) -> #returns {
                        self.#name(value)
                    }

                    #[doc(hidden)]
                    #[track_caller]
                    pub fn #follow<#generic>(self, read: impl FnOnce() -> #ty) -> #returns {
                        let (value, read_state) = ::telar::__markup::reads_state(read);
                        if read_state {
                            ::core::panic!(#message);
                        }
                        self.#name(value)
                    }
                }
            }
            Some(callback) => {
                let callback = callback.retyped(retyped);
                let (handler, signature, closure) =
                    (&callback.handler, callback.signature(), callback.closure());
                let maybe = format_ident!("maybe_{}", name.unraw());
                let made = quote! { <#handler as ::core::convert::From<_>>::from(value) };
                let started = match &prop.default {
                    Some(Some(expr)) => quote! { #expr },
                    _ => {
                        let ty = retyped(&prop.ty);
                        quote! { <#ty as ::core::default::Default>::default() }
                    }
                };
                let (stored, held) = match callback.optional {
                    true => (
                        quote! { ::core::option::Option::Some(#made) },
                        quote! { value.or(#started) },
                    ),
                    false => (made, quote! { value.unwrap_or(#started) }),
                };
                let body = rebuilt(&stored);
                let kept = rebuilt(&quote! { held });
                let message = read_state(
                    "read it with `untrack(…)` to take it once, or hand a closure that reads it when it runs",
                );
                let doc = format!(
                    "[`{name}`](Self::{name}) for a handler held already, such as a component's own callback prop handed on: `None` leaves the prop as it was."
                );
                quote! {
                    #[cfg_attr(debug_assertions, track_caller)]
                    pub fn #name<#generic>(self, value: #closure) -> #returns {
                        #body
                    }

                    #[doc = #doc]
                    pub fn #maybe<#generic>(self, value: ::core::option::Option<#handler>) -> #returns {
                        let held = #held;
                        #kept
                    }

                    #[doc(hidden)]
                    #[cfg_attr(debug_assertions, track_caller)]
                    pub fn #forward<#generic>(self, value: impl ::telar::IntoHandler<#signature>) -> #returns {
                        self.#maybe(::telar::IntoHandler::into_handler(value))
                    }

                    #[doc(hidden)]
                    #[track_caller]
                    pub fn #follow<#generic, V: ::telar::IntoHandler<#signature>>(self, read: impl FnOnce() -> V) -> #returns {
                        let (value, read_state) = ::telar::__markup::reads_state(read);
                        if read_state {
                            ::core::panic!(#message);
                        }
                        self.#forward(value)
                    }
                }
            }
        };
        quote! {
            impl #impl_params #builder #before #where_clause {
                #setters
            }
        }
    }
}

/// `ty` with every `param` it names replaced by `with`.
fn substituted(ty: &Type, param: &Ident, with: &TokenStream2) -> Type {
    syn::parse2(replaced(ty.to_token_stream(), param, with))
        .expect("a type with a parameter replaced by a type is a type")
}

fn replaced(tokens: TokenStream2, param: &Ident, with: &TokenStream2) -> TokenStream2 {
    tokens
        .into_iter()
        .flat_map(|token| match token {
            proc_macro2::TokenTree::Ident(ident) if ident == *param => {
                with.clone().into_iter().collect::<Vec<_>>()
            }
            proc_macro2::TokenTree::Group(group) => {
                let mut inner = proc_macro2::Group::new(
                    group.delimiter(),
                    replaced(group.stream(), param, with),
                );
                inner.set_span(group.span());
                vec![proc_macro2::TokenTree::Group(inner)]
            }
            other => vec![other],
        })
        .collect()
}

/// The struct's type parameters that have a default, each with the props naming it. Refuses a default the builder could not start at and move from: a parameter no prop marked `retypes` names; a prop naming it that has no default of its own or that is part of an exclusion; and a where clause naming it, whose bounds the setter could not carry to the new type. Refuses a prop marked `retypes` that names no such parameter or more than one, or whose setter converts what it is handed, and so could not tell the parameter from it: `some` on anything but a callback, `into`, a `Reactive` and a `Template`.
fn retyped_params(input: &DeriveInput, props: &[Prop]) -> Result<Vec<Retyped>, syn::Error> {
    let defaulted: Vec<&Ident> = input
        .generics
        .type_params()
        .filter(|param| param.default.is_some())
        .map(|param| &param.ident)
        .collect();
    let names =
        |prop: &Prop, ident: &Ident| props_schema::names_any(prop.ty.to_token_stream(), &[ident]);
    for prop in props.iter().filter(|p| p.retypes) {
        let key = prop.name.unraw();
        let named: Vec<&&Ident> = defaulted
            .iter()
            .filter(|ident| names(prop, ident))
            .collect();
        let [ident] = named[..] else {
            return Err(syn::Error::new(
                prop.name.span(),
                format!(
                    "`{key}` is marked `retypes`, so its type names exactly one type parameter with a default: the one setting `{key}` changes"
                ),
            ));
        };
        let converts = prop.into
            || prop.template.is_some()
            || (prop.callback.is_none() && (prop.some || reactive_inner(&prop.ty).is_some()));
        if converts {
            return Err(syn::Error::new(
                prop.name.span(),
                format!(
                    "`{key}` retypes `{ident}`, so its setter takes the value itself, or for a callback a closure, which says what `{ident}` is: drop `some`, `into`, `Reactive` and `Template`, whose setters convert what they are handed and could not tell `{ident}` from it"
                ),
            ));
        }
    }
    let mut retyped = Vec::new();
    for param in input.generics.type_params() {
        let Some((_, default)) = &param.default else {
            continue;
        };
        let ident = &param.ident;
        let naming: Vec<&Prop> = props.iter().filter(|p| names(p, ident)).collect();
        if !naming.iter().any(|p| p.retypes) {
            return Err(syn::Error::new(
                param.span(),
                format!(
                    "`{ident}` has a default, so the builder starts at it: mark the prop whose value says what `{ident}` is `#[props(retypes)]`, whose setter changes it to the type of the value set"
                ),
            ));
        }
        for prop in &naming {
            let key = prop.name.unraw();
            if prop.default.is_none() {
                return Err(syn::Error::new(
                    prop.name.span(),
                    format!(
                        "`{key}` names `{ident}`, which has a default: it takes a default too, since the builder starts it at `{ident}`'s default and a prop that retypes `{ident}` starts it again at the new type"
                    ),
                ));
            }
            if !prop.excludes.is_empty() || props.iter().any(|p| p.excludes.contains(&prop.name)) {
                return Err(syn::Error::new(
                    prop.name.span(),
                    format!(
                        "`{key}` names `{ident}`, which has a default, so it takes part in no exclusion: setting it moves the builder's type"
                    ),
                ));
            }
        }
        if let Some(clause) = &input.generics.where_clause
            && props_schema::names_any(clause.to_token_stream(), &[ident])
        {
            return Err(syn::Error::new(
                clause.span(),
                format!(
                    "`{ident}` has a default, so its bounds go where it is declared: a where clause naming it would not reach the type a prop that retypes it changes it to"
                ),
            ));
        }
        let struct_name = &input.ident;
        retyped.push(Retyped {
            param: ident.clone(),
            bounds: param.bounds.clone(),
            default: default.clone(),
            naming: naming.iter().map(|p| p.name.clone()).collect(),
            state: format_ident!("__R{}", retyped.len()),
            open: format_ident!("{struct_name}{ident}Open"),
            fixed: format_ident!("{struct_name}{ident}Fixed"),
        });
    }
    Ok(retyped)
}

/// Expands the derive for `input`, whose component is `function` where its source is at hand.
pub fn expand(
    input: DeriveInput,
    function: Option<&Component>,
) -> Result<TokenStream2, syn::Error> {
    let props = collect(&input)?;
    let retyped = retyped_params(&input, &props)?;
    let PropsDeclaration { layer, former } = PropsDeclaration::read(&input.attrs)?;
    check_former(&former, &props)?;
    let in_flow = !layer;
    let (name, vis) = (&input.ident, &input.vis);
    let builder = format_ident!("{name}Builder");
    let start = format_ident!("{name}Start");
    let undefaulted = |param: &syn::TypeParam| {
        let mut param = param.clone();
        param.default = None;
        quote! { #param }
    };
    let declared: Vec<TokenStream2> = input.generics.type_params().map(undefaulted).collect();
    let named: Vec<TokenStream2> = input
        .generics
        .type_params()
        .map(|param| {
            let ident = &param.ident;
            quote! { #ident }
        })
        .collect();
    let retyped_of = |ident: &Ident| retyped.iter().find(|r| r.param == *ident);
    let fixed_declared: Vec<TokenStream2> = input
        .generics
        .type_params()
        .filter(|param| retyped_of(&param.ident).is_none())
        .map(undefaulted)
        .collect();
    let started: Vec<TokenStream2> = input
        .generics
        .type_params()
        .map(|param| match retyped_of(&param.ident) {
            Some(retyped) => {
                let default = &retyped.default;
                quote! { #default }
            }
            None => {
                let ident = &param.ident;
                quote! { #ident }
            }
        })
        .collect();
    let aliased: Vec<TokenStream2> = input
        .generics
        .type_params()
        .map(|param| {
            let ident = &param.ident;
            match retyped_of(ident) {
                Some(retyped) => {
                    let default = &retyped.default;
                    quote! { #ident = #default }
                }
                None => quote! { #ident },
            }
        })
        .collect();
    let where_clause = &input.generics.where_clause;
    let own = angled(named.iter().cloned());
    let own_started = angled(started.iter().cloned());
    let own_aliased = angled(aliased.iter().cloned());
    let own_fixed = angled(fixed_declared.iter().cloned());
    let required: Vec<&Prop> = props.iter().filter(|p| p.is_required()).collect();
    // One marker per required prop, generated here rather than imported from a runtime crate, which every deriving crate would then have to name. Per prop rather than one shared marker because the name lands in the error, so `RowPropsBuilder<RowPropsMissingLabel>` says which prop was forgotten. Named after the struct too, because two props structs in one module are ordinary and a marker named only after the prop collided.
    let markers: Vec<Ident> = required
        .iter()
        .map(|p| format_ident!("{name}Missing{}", pascal(&p.name)))
        .collect();
    let marker_of = |prop: &Prop| {
        required
            .iter()
            .position(|r| r.name == prop.name)
            .map(|i| markers[i].clone())
    };
    // One type parameter per required prop, standing in for that prop's type once it is set. The marker is the field's value until then, so `build` — which exists only where every parameter is the real type — reads the fields straight out, with nothing to unwrap.
    let slots: Vec<Ident> = (0..required.len()).map(|i| format_ident!("S{i}")).collect();
    let slot_of = |prop: &Prop| {
        required
            .iter()
            .position(|r| r.name == prop.name)
            .map(|i| slots[i].clone())
    };
    let with_own = |declare: bool, rest: Vec<TokenStream2>| {
        let lead = match declare {
            true => &declared,
            false => &named,
        };
        angled(lead.iter().cloned().chain(rest))
    };

    let exclusions: Vec<Exclusion> = props
        .iter()
        .filter(|p| !p.excludes.is_empty())
        .enumerate()
        .map(|(index, p)| Exclusion::new(name, index, p))
        .collect();
    let group_params: Vec<TokenStream2> = exclusions
        .iter()
        .map(|e| {
            let param = &e.param;
            quote! { #param }
        })
        .collect();
    let open_markers: Vec<TokenStream2> = exclusions
        .iter()
        .map(|e| {
            let open = &e.open;
            quote! { #open }
        })
        .collect();
    let states: Vec<TokenStream2> = retyped
        .iter()
        .map(|r| {
            let state = &r.state;
            quote! { #state }
        })
        .collect();
    let slot_list: Vec<TokenStream2> = slots
        .iter()
        .map(|s| quote! { #s })
        .chain(group_params.iter().cloned())
        .chain(states.iter().cloned())
        .collect();
    let declared_generics = with_own(true, slot_list.clone());
    let generics = with_own(false, slot_list);
    let all_missing = with_own(
        false,
        markers
            .iter()
            .map(|m| quote! { #m })
            .chain(open_markers)
            .chain(retyped.iter().map(|r| {
                let open = &r.open;
                quote! { #open }
            }))
            .collect(),
    );
    let is_filled = |target: &Prop| props.iter().any(|p| p.fills.as_ref() == Some(&target.name));
    // Every way the slots stand once all are set, each with the props another one filled.
    let mut filled_in: Vec<Vec<Ident>> = vec![Vec::new()];
    for target in required.iter().filter(|p| is_filled(p)) {
        for mut filled in filled_in.clone() {
            filled.push(target.name.clone());
            filled_in.push(filled);
        }
    }
    let all_set: Vec<(TokenStream2, Vec<Ident>)> = filled_in
        .into_iter()
        .map(|filled| {
            let set = required.iter().map(|p| {
                let ty = &p.ty;
                match filled.contains(&p.name) {
                    true => quote! { ::telar::__markup::Filled<#ty> },
                    false => quote! { #ty },
                }
            });
            let set = with_own(
                false,
                set.chain(group_params.iter().cloned())
                    .chain(states.iter().cloned())
                    .collect(),
            );
            (set, filled)
        })
        .collect();
    let own_declared = with_own(true, Vec::new());
    let build_declared = with_own(true, group_params.iter().chain(&states).cloned().collect());
    let definitions = exclusions
        .iter()
        .map(|e| e.definitions(vis))
        .chain(retyped.iter().map(|r| r.definitions(name, vis)));

    let rebuilt = |target: &Ident, value: &TokenStream2| {
        let fields = props.iter().map(|p| {
            let field = &p.name;
            match field == target {
                true => quote! { #field: #value },
                false => quote! { #field: self.#field },
            }
        });
        quote! {
            #builder { #(#fields,)* __excludes: ::core::marker::PhantomData }
        }
    };

    let fields = props.iter().map(|p| {
        let name = &p.name;
        match slot_of(p) {
            Some(slot) => quote! { #name: #slot },
            None => {
                let ty = &p.ty;
                quote! { #name: #ty }
            }
        }
    });
    // The struct's own parameters ride along too, since one named only by required props appears in no field until they are set.
    let excludes_field = {
        let names = named.iter().chain(&group_params).chain(&states);
        quote! { __excludes: ::core::marker::PhantomData<fn() -> (#(#names,)*)> }
    };

    let seeded = props.iter().map(|p| {
        let name = &p.name;
        let marker = marker_of(p);
        let value = match &p.default {
            None => quote! { #marker },
            Some(None) => {
                let ty = retyped.iter().fold(p.ty.clone(), |ty, r| {
                    let default = &r.default;
                    substituted(&ty, &r.param, &quote! { #default })
                });
                quote! { <#ty as ::core::default::Default>::default() }
            }
            Some(Some(expr)) => quote! { #expr },
        };
        quote! { #name: #value }
    });

    // An optional setter that takes part in an exclusion must move that exclusion's parameter, or the other side would still find its setter; one naming a parameter with a default fixes it.
    let optional_setters = props.iter().filter(|p| !p.is_required()).map(|p| {
        let name = &p.name;
        let state_params = |after: bool| -> Vec<TokenStream2> {
            retyped
                .iter()
                .map(|r| {
                    let (before, set) = r.state_of(p);
                    match after {
                        true => set,
                        false => before,
                    }
                })
                .collect()
        };
        let declared_states: Vec<TokenStream2> = retyped
            .iter()
            .filter(|r| r.declared_by(p))
            .map(|r| {
                let state = &r.state;
                quote! { #state }
            })
            .collect();
        let open_setters =
            retyped.iter().filter(|r| r.names(p) && p.retypes).map(|r| {
                let held = |state: TokenStream2| -> Vec<TokenStream2> {
                    slots
                        .iter()
                        .map(|s| quote! { #s })
                        .chain(group_params.iter().cloned())
                        .chain(retyped.iter().map(|other| match other.param == r.param {
                            true => state.clone(),
                            false => {
                                let state = &other.state;
                                quote! { #state }
                            }
                        }))
                        .collect()
                };
                let (open, fixed) = (&r.open, &r.fixed);
                r.open_setters(
                    p,
                    &OpenSetters {
                        input: &input,
                        props: &props,
                        builder: &builder,
                        named: &named,
                        declared: &declared,
                        held_declared: slots
                            .iter()
                            .map(|s| quote! { #s })
                            .chain(group_params.iter().cloned())
                            .chain(retyped.iter().filter(|other| other.param != r.param).map(
                                |other| {
                                    let state = &other.state;
                                    quote! { #state }
                                },
                            ))
                            .collect(),
                        held_before: held(quote! { #open }),
                        held_after: held(quote! { #fixed }),
                    },
                )
            });
        let open_setters: TokenStream2 = open_setters.collect();
        let involved: Vec<(usize, Side)> = exclusions
            .iter()
            .enumerate()
            .filter_map(|(i, e)| e.side_of(name).map(|side| (i, side)))
            .collect();
        let parameters = |after: bool| -> Vec<TokenStream2> {
            exclusions
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    let param = &e.param;
                    match involved.iter().find(|(index, _)| *index == i) {
                        Some((_, side)) if after => {
                            let set = e.set(*side);
                            quote! { #set }
                        }
                        Some(_) | None => quote! { #param },
                    }
                })
                .collect()
        };
        let bounded: Vec<TokenStream2> = exclusions
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let param = &e.param;
                match involved.iter().find(|(index, _)| *index == i) {
                    Some((_, side)) => {
                        let guard = e.guard(*side);
                        quote! { #param: #guard }
                    }
                    None => quote! { #param },
                }
            })
            .collect();
        let filling = p.fills.as_ref().and_then(|filled| {
            let target = required.iter().find(|target| target.name == *filled)?;
            Some(Filling::new(&input.ident, p, target, &slot_of(target)?))
        });
        // The slot of the prop this one fills, as an impl of its setters declares it or as they leave it, and every other as it is.
        let slots_filling = |filled: fn(&Filling) -> &TokenStream2| -> Vec<TokenStream2> {
            let as_named = |s: &Ident| match &filling {
                Some(filling) if filling.slot == *s => filled(filling).clone(),
                _ => quote! { #s },
            };
            slots.iter().map(as_named).collect()
        };
        let slot_names = slots.iter().map(|s| quote! { #s });
        let before = with_own(
            false,
            slot_names
                .clone()
                .chain(parameters(false))
                .chain(state_params(false))
                .collect(),
        );
        let after = |slots: Vec<TokenStream2>| {
            let after = slots
                .into_iter()
                .chain(parameters(true))
                .chain(state_params(true));
            with_own(false, after.collect())
        };
        let declared = |slots: Vec<TokenStream2>| {
            let declared = slots
                .into_iter()
                .chain(bounded.clone())
                .chain(declared_states.clone());
            with_own(true, declared.collect())
        };
        let left = after(slots_filling(|filling| &filling.after));
        let returns = quote! { #builder #left };
        let (param, stored) = p.setter_param();
        let rebuild = |value: &TokenStream2| rebuilt(name, value);
        let held = match &filling {
            Some(filling) => {
                let (field, filled) = (&filling.field, &filling.stored);
                let fields = props.iter().map(|other| match &other.name {
                    other if other == name => quote! { #other: held },
                    other if other == field => quote! { #other: #filled },
                    other => quote! { #other: self.#other },
                });
                Some(quote! {
                    #builder { #(#fields,)* __excludes: ::core::marker::PhantomData }
                })
            }
            None => None,
        };
        let plain = after(slot_names.clone().collect());
        let maybe = p.maybe_setter(&quote! { #builder #plain }, &rebuild);
        let handed = held.as_ref().map(|held| quote! { let held = value; #held });
        let forward = p.forward_setter(&returns, handed);
        let follow = p.follow_setter(&input.ident, &returns);
        let template = p.template_setter(&returns);
        let body = match &held {
            Some(held) => quote! { let held = #stored; #held },
            None => rebuilt(name, &stored),
        };
        let filling_declared = declared(slots_filling(|filling| &filling.bounded));
        let plain_declared = declared(slot_names.collect());
        quote! {
            impl #plain_declared #builder #before #where_clause {
                #maybe
            }

            impl #filling_declared #builder #before #where_clause {
                #[cfg_attr(debug_assertions, track_caller)]
                pub fn #name(self, value: #param) -> #returns {
                    #body
                }
                #forward
                #follow
                #template
            }

            #open_setters
        }
    });

    // A required prop's setter moves one parameter from the marker to the real type and leaves the others generic, so the chain may be written in any order — and calling it twice finds no method, because the second call would need a builder whose slot is still `Missing`.
    let required_setters = required.iter().map(|target| {
        let (name, ty) = (&target.name, &target.ty);
        let others: Vec<TokenStream2> = slots
            .iter()
            .enumerate()
            .filter(|(i, _)| required[*i].name != target.name)
            .map(|(_, s)| quote! { #s })
            .chain(group_params.iter().cloned())
            .chain(states.iter().cloned())
            .collect();
        let filled = is_filled(target);
        let render = |now: TokenStream2| {
            with_own(
                false,
                required
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let slot = &slots[i];
                        match p.name == target.name {
                            true => now.clone(),
                            false => quote! { #slot },
                        }
                    })
                    .chain(group_params.iter().cloned())
                    .chain(states.iter().cloned())
                    .collect(),
            )
        };
        let marker = marker_of(target);
        let unset = std::iter::once(render(quote! { #marker }))
            .chain(filled.then(|| render(quote! { ::telar::__markup::Filled<#ty> })));
        let after = render(quote! { #ty });
        let (param, stored) = target.setter_param();
        let carried = rebuilt(name, &stored);
        let given = rebuilt(name, &quote! { value });
        let forward = target.forward_setter(&quote! { #builder #after }, Some(given));
        let follow = target.follow_setter(&input.ident, &quote! { #builder #after });
        let template = target.template_setter(&quote! { #builder #after });
        let others = with_own(true, others);
        quote! {
            #(impl #others #builder #unset #where_clause {
                #[cfg_attr(debug_assertions, track_caller)]
                pub fn #name(self, value: #param) -> #builder #after {
                    #carried
                }
                #forward
                #follow
                #template
            })*
        }
    });

    let former_setters = former.iter().map(|former| {
        former_setters(
            former,
            FormerBuilder {
                props: name,
                vis,
                builder: &builder,
                declared: &declared_generics,
                named: &generics,
                where_clause,
            },
        )
    });

    // A slot another prop may fill is built from either way it was set, which makes one `build` for each way the filled slots stand.
    let builds = all_set.iter().map(|(set, filled)| {
        let moved = props.iter().map(|p| {
            let field = &p.name;
            match filled.contains(field) {
                true => quote! { #field: self.#field.0 },
                false => quote! { #field: self.#field },
            }
        });
        quote! {
            impl #build_declared #builder #set #where_clause {
                pub fn build(self) -> #name #own {
                    #name { #(#moved),* }
                }
            }
        }
    });
    let slot_impls = required
        .iter()
        .zip(&markers)
        .filter(|(p, _)| is_filled(p))
        .map(|(p, marker)| {
            let ty = &p.ty;
            // Only the struct's parameters the prop's type names, since an impl may declare no other.
            let named_by_it = angled(
                input
                    .generics
                    .type_params()
                    .filter(|param| substituted(ty, &param.ident, &quote! { () }) != *ty)
                    .map(undefaulted),
            );
            quote! {
                impl #named_by_it ::telar::__markup::PropSlot<#ty> for #marker {
                    type Filled = ::telar::__markup::Filled<#ty>;

                    fn fill(self, value: impl ::core::ops::FnOnce() -> #ty) -> Self::Filled {
                        ::telar::__markup::Filled(value())
                    }
                }
            }
        });

    // A `Clone` of its own rather than a derive the author writes, because a props struct that cannot be cloned cannot reach a closure that runs again, and `[view]` puts one around any node whose layout is computed. This is also why a callback prop is a shared `Handler`: a unique box has no second owner to give.
    let cloned = props.iter().map(|p| {
        let field = &p.name;
        quote! { #field: ::core::clone::Clone::clone(&self.#field) }
    });

    let in_flow_impl = in_flow.then(|| {
        quote! {
            impl #own_declared ::telar::__markup::InFlow for #name #own #where_clause {}
        }
    });

    let doc = Doc::of_component(function, &Doc::of(&input.attrs));
    let schema = props_schema::expand(name, &input.generics, &doc, &props);
    let actions = preview_actions(
        name,
        &builder,
        PreviewGenerics {
            own_declared: &own_declared,
            own: &own,
            declared: &declared_generics,
            named: &generics,
            where_clause,
        },
        &props,
    );

    Ok(quote! {
        #(
            /// Stands in for a required prop that has not been set, and names it in the error when `build` turns out not to exist.
            #[doc(hidden)]
            #vis struct #markers;
        )*

        #(#definitions)*

        /// The builder `props()` starts from: every required prop missing and every exclusion open.
        #vis type #start #own_aliased = #builder #all_missing;

        #vis struct #builder #declared_generics #where_clause {
            #(#fields,)*
            #excludes_field
        }

        #in_flow_impl

        impl #own_fixed #name #own_started #where_clause {
            /// Starts a props builder. Every optional prop already holds its default; a required one holds the `Missing` marker, and `build` does not exist until none are left; a type parameter with a default starts at it.
            pub fn props() -> #start #own_started {
                #builder { #(#seeded,)* __excludes: ::core::marker::PhantomData }
            }
        }

        #(#optional_setters)*

        #(#required_setters)*

        #(#former_setters)*

        #(#builds)*

        #(#slot_impls)*

        impl #own_declared ::core::clone::Clone for #name #own #where_clause {
            fn clone(&self) -> Self {
                #name { #(#cloned),* }
            }
        }

        #schema

        #actions
    })
}

/// `<A, B>`, or nothing at all when the list is empty — `Foo<>` is not valid Rust, and a props struct whose every field has a default produces exactly that.
fn angled(args: impl Iterator<Item = TokenStream2>) -> TokenStream2 {
    let args: Vec<TokenStream2> = args.collect();
    match args.is_empty() {
        true => quote! {},
        false => quote! { <#(#args),*> },
    }
}

/// The builder a former prop's setters are refused on.
struct FormerBuilder<'a> {
    props: &'a Ident,
    vis: &'a syn::Visibility,
    builder: &'a Ident,
    declared: &'a TokenStream2,
    named: &'a TokenStream2,
    where_clause: &'a Option<syn::WhereClause>,
}

/// The setters of a prop that is gone, each behind a trait nothing implements, so a call reaching for one is refused with the trait's own words rather than with rustc's guess at a method of another name. None takes a value: rustc refuses the method before it reads the argument.
fn former_setters(former: &FormerProp, builder: FormerBuilder<'_>) -> TokenStream2 {
    let FormerBuilder {
        props,
        vis,
        builder,
        declared,
        named,
        where_clause,
    } = builder;
    let unwritable = format_ident!("{props}Former{}", pascal(&former.name));
    let refusal = former
        .refusal(&component_name(props))
        .replace('{', "{{")
        .replace('}', "}}");
    let bare = former.name.unraw();
    let setters = std::iter::once(former.name.clone()).chain(
        ["maybe_", "__forward_", "__follow_", "__template_"]
            .map(|prefix| format_ident!("{prefix}{bare}")),
    );
    let bounds = where_clause.as_ref().map(|clause| &clause.predicates);
    // The `for<'a>` keeps rustc from proving the bound where it is written, on a builder with no parameters of its own.
    quote! {
        #[doc(hidden)]
        #[diagnostic::on_unimplemented(message = #refusal, label = "no longer a prop")]
        #vis trait #unwritable {}

        impl #declared #builder #named
        where
            for<'a> #builder #named: #unwritable,
            #bounds
        {
            #(
                #[doc(hidden)]
                pub fn #setters(self) -> Self {
                    self
                }
            )*
        }
    }
}

/// The tag a call writes for the component whose props struct is `props`: `toggle_group` for `ToggleGroupProps`.
fn component_name(props: &Ident) -> String {
    let name = props.unraw().to_string();
    let name = name
        .strip_suffix("Props")
        .filter(|name| !name.is_empty())
        .unwrap_or(&name);
    let mut tag = String::with_capacity(name.len() + 2);
    for letter in name.chars() {
        if letter.is_uppercase() && !tag.is_empty() {
            tag.push('_');
        }
        tag.extend(letter.to_lowercase());
    }
    tag
}

/// Refuses a `former` that names a prop the struct still has, one it names twice, a replacement that is no prop, or a key a call keeps for itself, which never reached a prop.
fn check_former(former: &[FormerProp], props: &[Prop]) -> Result<(), syn::Error> {
    let is_prop = |name: &Ident| props.iter().any(|p| p.name.unraw() == name.unraw());
    for (index, FormerProp { name, now }) in former.iter().enumerate() {
        let key = name.unraw();
        let refused = if is_prop(name) {
            Some(format!(
                "`{key}` is a prop of this struct, so it is no former one"
            ))
        } else if former[..index].iter().any(|other| other.name == *name) {
            Some(format!("`{key}` is named twice in `former`"))
        } else if telar_project::call_keys::kept_by_the_call(&key.to_string()).is_some() {
            Some(format!(
                "a component call keeps `{key}:` for itself, so it was never a prop"
            ))
        } else {
            None
        };
        if let Some(message) = refused {
            return Err(syn::Error::new(name.span(), message));
        }
        if let InPlaceOf::Prop(now) = now
            && !is_prop(now)
        {
            return Err(syn::Error::new(
                now.span(),
                format!(
                    "`{now}` is not a prop of this struct: for `{key}`, name the prop that took its place, or say what did in a string"
                ),
            ));
        }
    }
    Ok(())
}

/// The parameter lists the preview actions are written over: the struct's own, declared and named, and the builder's, which add the slots.
struct PreviewGenerics<'a> {
    own_declared: &'a TokenStream2,
    own: &'a TokenStream2,
    declared: &'a TokenStream2,
    named: &'a TokenStream2,
    where_clause: &'a Option<syn::WhereClause>,
}

/// Emits, wrapped in `telar::__previews!`, the builder's `__preview_actions` over the optional props, callable in any builder state, and the props' `PreviewActions` over every prop.
///
/// Every prop goes through the action probe rather than only those whose type is written as a `Fn`, so a callback reached through a type alias is logged too, and a prop that is no callback comes back as it was.
fn preview_actions(
    name: &Ident,
    builder: &Ident,
    generics: PreviewGenerics<'_>,
    props: &[Prop],
) -> TokenStream2 {
    let PreviewGenerics {
        own_declared,
        own,
        declared,
        named,
        where_clause,
    } = generics;
    let optional: Vec<&Prop> = props.iter().filter(|p| !p.is_required()).collect();
    let all: Vec<&Prop> = props.iter().collect();
    let builder_fn = logging_fn(quote! { pub fn __preview_actions }, &optional);
    let props_fn = logging_fn(quote! { fn preview_actions }, &all);
    quote! {
        ::telar::__previews! {
            impl #declared #builder #named #where_clause {
                #[doc(hidden)]
                #builder_fn
            }

            impl #own_declared ::telar::preview::PreviewActions for #name #own #where_clause {
                #props_fn
            }
        }
    }
}

/// `fn(self, log: &ActionLog) -> Self` passing each of `props` through the action probe, with no `mut` and an unused `_log` when there are none, so the expansion raises no warning in the deriving crate.
fn logging_fn(signature: TokenStream2, props: &[&Prop]) -> TokenStream2 {
    if props.is_empty() {
        return quote! {
            #signature(self, _log: &::telar::preview::ActionLog) -> Self {
                self
            }
        };
    }
    let logged = props.iter().map(|p| {
        let (field, text) = (&p.name, p.name.unraw().to_string());
        quote! { self.#field = ::telar::__preview_action!(*log, #text, self.#field); }
    });
    quote! {
        #signature(mut self, log: &::telar::preview::ActionLog) -> Self {
            #(#logged)*
            self
        }
    }
}

fn collect(input: &DeriveInput) -> Result<Vec<Prop>, syn::Error> {
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new(
            input.span(),
            "Props describes a struct of named fields",
        ));
    };
    let Fields::Named(named) = &data.fields else {
        return Err(syn::Error::new(
            data.fields.span(),
            "Props needs named fields: a builder setter is named after the prop it sets",
        ));
    };

    for param in &input.generics.params {
        match param {
            syn::GenericParam::Type(_) => {}
            _ => {
                return Err(syn::Error::new(
                    param.span(),
                    "a props struct takes type parameters only: a lifetime or a constant has no place in props a closure may run again with",
                ));
            }
        }
    }

    let props: Vec<Prop> = named
        .named
        .iter()
        .map(read_prop)
        .collect::<Result<_, _>>()?;
    check_exclusions(&props)?;
    check_fills(&props)?;
    Ok(props)
}

/// Refuses an `excludes` that names a prop the struct lacks, the prop itself, or one set twice, and one that involves a required prop: that one must always be set, so it could never be excluded.
fn check_exclusions(props: &[Prop]) -> Result<(), syn::Error> {
    for prop in props {
        let key = prop.name.unraw();
        if !prop.excludes.is_empty() && prop.is_required() {
            return Err(syn::Error::new(
                prop.name.span(),
                format!(
                    "`{key}` is required, so it cannot exclude another prop: give it a default"
                ),
            ));
        }
        for (index, excluded) in prop.excludes.iter().enumerate() {
            let excluded_key = excluded.unraw();
            let Some(target) = props.iter().find(|p| p.name == *excluded) else {
                return Err(syn::Error::new(
                    excluded.span(),
                    format!(
                        "`{key}` excludes `{excluded_key}`, which is not a prop of this struct"
                    ),
                ));
            };
            if *excluded == prop.name {
                return Err(syn::Error::new(
                    excluded.span(),
                    format!("`{key}` cannot exclude itself"),
                ));
            }
            if target.is_required() {
                return Err(syn::Error::new(
                    excluded.span(),
                    format!(
                        "`{excluded_key}` is required, so `{key}` cannot exclude it: give it a default"
                    ),
                ));
            }
            if target.excludes.contains(&prop.name)
                && props.iter().position(|p| p.name == target.name)
                    < props.iter().position(|p| p.name == prop.name)
            {
                return Err(syn::Error::new(
                    excluded.span(),
                    format!("`{excluded_key}` already excludes `{key}`; state it once"),
                ));
            }
            if prop.excludes[..index].contains(excluded) {
                return Err(syn::Error::new(
                    excluded.span(),
                    format!("`{key}` names `{excluded_key}` twice in `excludes`"),
                ));
            }
        }
    }
    Ok(())
}

/// Refuses a `fills` whose value could not reach the prop it names: one that is no required prop of the struct, one another prop fills already, and one written on a prop that is required, is a callback or holds no `Option`.
fn check_fills(props: &[Prop]) -> Result<(), syn::Error> {
    for (index, prop) in props.iter().enumerate() {
        let Some(filled) = &prop.fills else {
            continue;
        };
        let (key, filled_key) = (prop.name.unraw(), filled.unraw());
        let is_optional = !prop.is_required() && prop.optional_value().is_some();
        let refused = match props.iter().find(|p| p.name == *filled) {
            None => Some(format!(
                "`{key}` fills `{filled_key}`, which is not a prop of this struct"
            )),
            Some(target) if !target.is_required() => Some(format!(
                "`{filled_key}` has a default, so `{key}` has nothing to fill: drop one of the two"
            )),
            Some(_) if !is_optional => Some(format!(
                "`{key}` fills `{filled_key}` with what it holds, so it is declared `#[props(some, default)]` on an `Option`"
            )),
            Some(_)
                if props[..index]
                    .iter()
                    .any(|p| p.fills.as_ref() == Some(filled)) =>
            {
                Some(format!("another prop fills `{filled_key}` already"))
            }
            Some(_) => None,
        };
        if let Some(message) = refused {
            return Err(syn::Error::new(filled.span(), message));
        }
    }
    Ok(())
}

fn read_prop(field: &syn::Field) -> Result<Prop, syn::Error> {
    let name = field.ident.as_ref().expect("named fields have idents");
    let PropDeclaration {
        name,
        ty,
        default,
        into,
        some,
        retypes,
        doc,
        control,
        excludes,
        fills,
    } = PropDeclaration::read(name, &field.ty, &field.attrs)?;
    let control = control.as_ref().map(Control::parse).transpose()?;
    let callback = callback_of(&name, &ty, some, into, default.is_some())?;
    let template = template_of(&name, &ty, some, into)?;
    Ok(Prop {
        name,
        ty,
        default,
        into,
        some,
        doc,
        control,
        callback,
        excludes,
        fills,
        template,
        retypes,
    })
}

fn option_inner(ty: &Type) -> Option<Type> {
    argument_of(ty, "Option").cloned()
}

/// `on_press` -> `OnPress`, so a marker type reads as a type rather than as a field name.
fn pascal(name: &Ident) -> String {
    name.to_string()
        .split('_')
        .map(|part| match part.chars().next() {
            Some(head) => head.to_ascii_uppercase().to_string() + &part[head.len_utf8()..],
            None => String::new(),
        })
        .collect()
}
