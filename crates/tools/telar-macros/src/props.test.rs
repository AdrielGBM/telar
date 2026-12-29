//! What a call site gets from `#[derive(Props)]`, exercised without a table describing the struct.

use telar_macros::Props;

// The derive names its schema through `::telar`, which this test cannot depend on, so this crate stands in for a `telar` built without previews.
extern crate self as telar;

#[macro_export]
#[doc(hidden)]
macro_rules! __previews {
    ($($item:tt)*) => {};
}

pub mod __markup {
    pub trait PropNumber<T> {
        fn into_prop(self) -> T;
    }

    macro_rules! numbers {
        ($($ty:ty),*) => {$(
            impl PropNumber<$ty> for $ty {
                fn into_prop(self) -> $ty {
                    self
                }
            }
        )*};
    }

    numbers!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize, f32, f64);

    pub mod prop_kind {
        pub struct Converted;
        pub struct Numeric;
        pub struct Exact;
    }

    /// Stands in for the runtime's: props a call may place the item of.
    pub trait InFlow {}

    pub fn in_flow<P: InFlow>(props: P) -> P {
        props
    }

    pub struct Given;
    pub struct Optional;

    /// Stands in for the runtime's.
    pub trait PropSlot<T> {
        type Filled;

        fn fill(self, value: impl FnOnce() -> T) -> Self::Filled;
    }

    pub struct Filled<T>(pub T);

    impl<T> PropSlot<T> for Filled<T> {
        type Filled = Self;

        fn fill(self, value: impl FnOnce() -> T) -> Self {
            Self(value())
        }
    }

    impl<T> PropSlot<T> for T {
        type Filled = T;

        fn fill(self, _: impl FnOnce() -> T) -> T {
            self
        }
    }

    /// Stands in for the runtime's, as far as these props take it.
    pub trait PropOption<T, Kind, Shape> {
        fn into_option(self) -> Option<T>;
    }

    impl<T, Kind> PropOption<T, Kind, Optional> for Option<T> {
        fn into_option(self) -> Option<T> {
            self
        }
    }

    impl<T, V: Into<T>> PropOption<T, prop_kind::Converted, Given> for V {
        fn into_option(self) -> Option<T> {
            Some(self.into())
        }
    }

    impl<T, V: PropNumber<T>> PropOption<T, prop_kind::Numeric, Given> for V {
        fn into_option(self) -> Option<T> {
            Some(self.into_prop())
        }
    }

    impl<T> PropOption<T, prop_kind::Exact, Given> for T {
        fn into_option(self) -> Option<T> {
            Some(self)
        }
    }

    /// Stands in for the runtime's: nothing here is state, so nothing is ever read.
    pub fn reads_state<R>(read: impl FnOnce() -> R) -> (R, bool) {
        (read(), false)
    }
}

#[derive(Props)]
struct LabelProps {
    #[props(into)]
    text: String,
    #[props(default)]
    muted: bool,
    #[props(default = 14.0)]
    size: f32,
}

#[test]
fn an_omitted_prop_takes_its_declared_default() {
    let props = LabelProps::props().text("Save").build();
    assert_eq!(props.text, "Save");
    assert!(!props.muted, "a bare `default` is the type's own default");
    assert_eq!(props.size, 14.0, "the `default = 14.0` was not applied");
}

#[test]
fn a_set_prop_wins_over_its_default() {
    let props = LabelProps::props()
        .text("Save")
        .size(20.0)
        .muted(true)
        .build();
    assert_eq!(props.size, 20.0);
    assert!(props.muted, "a set prop wins over its default");
}

/// The point of `#[props(into)]`: a call site writes the literal it has, not the type the component declares.
#[test]
fn an_into_setter_converts_what_it_is_given() {
    let borrowed = LabelProps::props().text("Save").build();
    let owned = LabelProps::props().text(String::from("Save")).build();
    assert_eq!(borrowed.text, owned.text);
}

/// The other half of that decision, and the reason it is opt-in: an unsuffixed literal reaching a generic parameter infers `f64`/`i32` and then needs a `From` that does not exist. A plain setter constrains it.
#[test]
fn a_plain_setter_takes_an_unsuffixed_literal() {
    assert_eq!(LabelProps::props().text("x").size(20.0).build().size, 20.0);
}

#[derive(Props)]
struct RangeProps {
    low: f32,
    high: f32,
    #[props(default)]
    step: f32,
}

/// Two required props, and the parameters a setter does not touch stay generic — so a caller writes them in whatever order reads well, not the order the struct declares.
#[test]
fn required_props_may_be_set_in_any_order() {
    let forward = RangeProps::props().low(0.0).high(10.0).step(0.5).build();
    let backward = RangeProps::props().high(10.0).low(0.0).build();
    assert_eq!((forward.low, forward.high, forward.step), (0.0, 10.0, 0.5));
    assert_eq!((backward.low, backward.high), (0.0, 10.0));
}

#[derive(Props)]
struct BareProps {
    #[props(default)]
    flag: bool,
}

/// A struct whose every prop has a default takes no type parameters at all — the empty `<>` this would otherwise generate is not valid Rust.
#[test]
fn a_struct_with_no_required_props_still_builds() {
    assert!(
        !BareProps::props().build().flag,
        "an unset flag falls back to its default"
    );
    assert!(
        BareProps::props().flag(true).build().flag,
        "and setting it takes"
    );
}

#[derive(Props)]
pub struct PlacedProps {
    #[props(default)]
    pub label: String,
}

#[derive(Props)]
#[props(layer)]
pub struct LayeredProps {
    #[props(default)]
    pub label: String,
}

/// Props a call may hand through `telar::__markup::in_flow`, which a call placing the item its component returns does.
fn placeable<P: telar::__markup::InFlow>(props: P) -> P {
    telar::__markup::in_flow(props)
}

/// A call may place the item a component returns where that item stands in the flow; that one drawn on a layer of its own is refused is the derive's `compile_fail` example.
#[test]
fn a_component_in_the_flow_may_be_placed() {
    let props = placeable(PlacedProps::props().label("Saved".to_string()).build());
    assert_eq!(props.label, "Saved");
    let _ = LayeredProps::props().build();
}

#[derive(Props)]
pub struct PickProps<K: Clone + PartialEq + 'static> {
    pub options: Vec<K>,
    #[props(default)]
    pub chosen: Option<K>,
    #[props(default)]
    pub label: String,
}

/// A props struct generic over the key its caller names things by takes that key from what it is handed, in any order, and a call that places the item its component returns takes those very props.
#[test]
fn a_generic_props_struct_infers_its_parameter_from_the_props_set() {
    #[derive(Clone, Debug, PartialEq)]
    enum Fruit {
        Apple,
        Pear,
    }
    let props = PickProps::props()
        .chosen(Some(Fruit::Pear))
        .options(vec![Fruit::Apple, Fruit::Pear])
        .label("Fruit".to_string())
        .build();
    assert_eq!(props.chosen, Some(Fruit::Pear));
    assert_eq!(props.clone().options, vec![Fruit::Apple, Fruit::Pear]);
    let _ = placeable(props);
}

#[derive(Props)]
pub struct HintProps {
    #[props(some)]
    pub name: Option<String>,
    #[props(some, into, default)]
    pub text: Option<String>,
    #[props(some, default)]
    pub weight: Option<f32>,
    #[props(some, default)]
    pub open: Option<bool>,
}

/// An optional prop's `maybe_` setter takes an `Option` held already: `Some` sets the prop, and `None` leaves it as it was.
#[test]
fn an_optional_prop_takes_an_option_held_already() {
    let props = HintProps::props()
        .name("Save".to_string())
        .text("Saves")
        .maybe_text(None)
        .maybe_weight(Some(2.0))
        .build();
    assert_eq!(props.text.as_deref(), Some("Saves"));
    assert_eq!(props.weight, Some(2.0));
    assert_eq!(props.open, None);
}

/// What a `.rsx` call naming a value hands an optional prop is either what its setter takes or the `Option` itself, whichever the name holds; a required one is given `None` as plainly as a value.
#[test]
fn a_named_value_reaches_an_optional_prop_as_a_value_or_an_option() {
    let held: Option<String> = None;
    let props = HintProps::props()
        .__forward_name(held.clone())
        .__forward_text("Saves")
        .__forward_weight(Some(3.0f32))
        .__forward_open(true)
        .build();
    assert_eq!(props.name, None);
    assert_eq!(props.text.as_deref(), Some("Saves"));
    assert_eq!(props.weight, Some(3.0));
    assert_eq!(props.open, Some(true));

    let props = HintProps::props()
        .__forward_name("Find".to_string())
        .__forward_text(held)
        .__follow_open(|| None::<bool>)
        .__follow_weight(|| 4.0f32)
        .build();
    assert_eq!(props.name.as_deref(), Some("Find"));
    assert_eq!(props.text, None);
    assert_eq!(props.open, None);
    assert_eq!(props.weight, Some(4.0));
}

#[derive(Props)]
pub struct LinkProps {
    #[props(into)]
    pub label: String,
    #[props(some, into, default, excludes(selected, flat))]
    pub to: Option<String>,
    #[props(some, default)]
    pub selected: Option<bool>,
    #[props(default)]
    pub flat: bool,
}

/// Either side of an exclusion builds alone, and the props on the one side set together, in any order and around a required prop.
#[test]
fn props_that_exclude_one_another_build_while_only_one_side_is_set() {
    let linked = LinkProps::props().to("/home").label("Home").build();
    assert_eq!(linked.to.as_deref(), Some("/home"));

    let toggled = LinkProps::props()
        .selected(true)
        .label("Home")
        .flat(true)
        .build();
    assert_eq!(toggled.selected, Some(true));
    assert!(toggled.flat);
    assert_eq!(toggled.to, None);

    let plain = LinkProps::props().label("Home").build();
    assert_eq!((plain.to, plain.selected, plain.flat), (None, None, false));
}

/// A prop can be set again, since it excludes only the other side: the second call finds the exclusion held by its own side.
#[test]
fn an_excluding_prop_may_be_set_again() {
    let props = LinkProps::props()
        .to("/a")
        .label("Home")
        .to("/b")
        .maybe_to(Some("/c".to_string()))
        .build();
    assert_eq!(props.to.as_deref(), Some("/c"));
}

/// Every setter of an excluding prop moves the exclusion: `maybe_` with a `None` does too, since whether it holds a value is not known when the call is compiled, but it leaves the prop as it was.
#[test]
fn every_setter_of_an_excluding_prop_takes_its_place() {
    let held: Option<String> = None;
    let props = LinkProps::props()
        .label("Home")
        .maybe_to(held.clone())
        .to("/a")
        .maybe_to(None)
        .build();
    assert_eq!(props.to.as_deref(), Some("/a"));

    let props = LinkProps::props()
        .label("Home")
        .__forward_selected(Some(true))
        .__follow_flat(|| true)
        .maybe_selected(None)
        .build();
    assert_eq!(props.selected, Some(true));
    assert!(props.flat);

    let props = LinkProps::props()
        .label("Home")
        .__follow_to(|| "/x")
        .__forward_to(held)
        .build();
    assert_eq!(props.to.as_deref(), Some("/x"));
}

/// Stands in for the runtime's: what a component builds.
pub trait LayoutItem {}

/// Stands in for the runtime's.
#[derive(Debug)]
pub struct LayoutError;

type Built = Result<Vec<Box<dyn LayoutItem>>, LayoutError>;

/// Stands in for the runtime's: a recipe of one value, kept to be run.
pub struct Template<T>(Option<std::rc::Rc<dyn Fn(T) -> Built>>);

impl<T> Template<T> {
    pub fn new(build: impl Fn(T) -> Built + 'static) -> Self {
        Self(Some(std::rc::Rc::new(build)))
    }
}

impl<T> Clone for Template<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Template<T> {
    fn default() -> Self {
        Self(None)
    }
}

pub struct Shelf<K> {
    pub key: K,
    pub title: String,
}

#[derive(Props)]
pub struct ShelvesProps<K: Clone + 'static> {
    #[props(default)]
    pub shelves: Vec<K>,
    #[props(default)]
    pub row: Template<Shelf<K>>,
}

/// What a `.rsx` call hands a template is the closure building its markup, whose binding reads as the value the template takes, a field of it included, before anything else in the call says what the props' parameter is.
#[test]
fn a_template_setter_types_the_binding_of_the_closure_it_is_handed() {
    let titles = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = titles.clone();
    let props = ShelvesProps::props()
        .__template_row(move |shelf| {
            seen.borrow_mut().push(shelf.title.clone());
            Ok(Vec::new())
        })
        .shelves(vec![7u8])
        .build();
    let row = props.row.0.expect("the call handed a template");
    assert!(
        row(Shelf {
            key: 7,
            title: "Poems".to_string(),
        })
        .is_ok()
    );
    assert_eq!(*titles.borrow(), ["Poems"]);
    assert!(ShelvesProps::<u8>::props().build().row.0.is_none());
}

/// What a row is named by before anything names it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unnamed;

#[derive(Props)]
pub struct EntryProps<K: Clone + 'static = Unnamed> {
    #[props(into)]
    pub label: String,
    #[props(default, retypes)]
    pub key: K,
    #[props(default)]
    pub muted: bool,
}

/// Where a call names no key, the default is what the props hold, with nothing to infer it from.
fn unnamed(props: EntryProps) -> EntryProps {
    props
}

/// A type parameter with a default starts the builder at that default, and setting the prop that retypes it, before or after a required prop, changes it to the type of the value set, as a `.rsx` call's named and worked-out values do.
#[test]
fn a_defaulted_parameter_starts_at_its_default_and_takes_the_type_of_the_prop_set() {
    let plain = unnamed(EntryProps::props().label("Rename").muted(true).build());
    assert_eq!(plain.key, Unnamed);
    assert!(plain.muted);

    let keyed: EntryProps<u32> = EntryProps::props().key(7u32).label("Pear").build();
    assert_eq!((keyed.key, keyed.label.as_str()), (7, "Pear"));

    let named = EntryProps::props()
        .label("Fig")
        .__forward_key("fig")
        .build();
    assert_eq!(named.key, "fig");
    let worked_out = EntryProps::props()
        .muted(true)
        .__follow_key(|| 'f')
        .label("Fig")
        .build();
    assert_eq!((worked_out.key, worked_out.muted), ('f', true));
    let _ = placeable(worked_out.clone());
}

/// Stands in for the runtime's: the function types a handler is named by.
pub trait HandlerSignature {
    type Callback: ?Sized;
}

impl<A, R> HandlerSignature for fn(A) -> R {
    type Callback = dyn Fn(A) -> R;
}

/// Stands in for the runtime's: a shared callback.
pub struct Handler<S: HandlerSignature>(std::rc::Rc<S::Callback>);

impl<S: HandlerSignature> Clone for Handler<S> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<A, R, F: Fn(A) -> R + 'static> From<F> for Handler<fn(A) -> R> {
    fn from(callback: F) -> Self {
        Self(std::rc::Rc::new(callback))
    }
}

impl<A> Handler<fn(A)> {
    fn run(&self, argument: A) {
        (self.0)(argument)
    }
}

/// Stands in for the runtime's: what a `.rsx` call hands a callback it names.
pub trait IntoHandler<S: HandlerSignature> {
    fn into_handler(self) -> Option<Handler<S>>;
}

impl<S: HandlerSignature> IntoHandler<S> for Handler<S> {
    fn into_handler(self) -> Option<Handler<S>> {
        Some(self)
    }
}

impl<S: HandlerSignature> IntoHandler<S> for Option<Handler<S>> {
    fn into_handler(self) -> Option<Handler<S>> {
        self
    }
}

/// What a picker that reports nothing names its choices by.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Silent;

#[derive(Props)]
pub struct PickerProps<K: Clone + 'static = Silent> {
    #[props(some, default, retypes)]
    pub on_pick: Option<Handler<fn(K)>>,
    #[props(default)]
    pub choices: Vec<K>,
    #[props(into)]
    pub label: String,
}

fn silent(props: PickerProps) -> PickerProps {
    props
}

/// A callback that retypes a parameter takes it from the closure handed to it, and every other prop naming the parameter follows, whether the closure names its argument's type or leaves it to them.
#[test]
fn a_callback_that_retypes_a_parameter_sets_the_type_the_other_props_follow() {
    let plain = silent(PickerProps::props().label("Nothing").build());
    assert!(plain.on_pick.is_none() && plain.choices.is_empty());

    let picked = std::rc::Rc::new(std::cell::Cell::new(0));
    let heard = picked.clone();
    let typed = PickerProps::props()
        .label("Numbers")
        .on_pick(move |n: u32| heard.set(n))
        .choices(vec![3, 4])
        .build();
    typed.on_pick.as_ref().expect("set").run(typed.choices[1]);
    assert_eq!(picked.get(), 4);

    let inferred = PickerProps::props()
        .on_pick(|_| {})
        .choices(vec!['a'])
        .label("Letters")
        .build();
    assert_eq!(inferred.choices, ['a']);

    let followed = silent(
        PickerProps::props()
            .choices(vec![Silent])
            .label("Fixed")
            .build(),
    );
    assert_eq!(followed.choices, [Silent]);
}

/// A callback that retypes a parameter takes it from a handler held already, through `maybe_` and the setters a `.rsx` call hands a named or a worked-out value to.
#[test]
fn a_held_handler_retypes_a_parameter_too() {
    let handler = Handler::<fn(u8)>::from(|_| {});
    let held = PickerProps::props()
        .maybe_on_pick(Some(handler.clone()))
        .label("Held")
        .build();
    assert!(held.on_pick.is_some());
    let named = PickerProps::props()
        .__forward_on_pick(handler.clone())
        .choices(vec![1u8])
        .label("Named")
        .build();
    assert!(named.on_pick.is_some());
    let worked_out = PickerProps::props()
        .__follow_on_pick(move || Some(handler.clone()))
        .label("Worked out")
        .build();
    assert!(worked_out.on_pick.is_some());
    let unset: PickerProps<u16> = PickerProps::props()
        .maybe_on_pick(None)
        .label("Unset")
        .build();
    assert!(unset.on_pick.is_none());
}

impl<A, R, F: Fn(A) -> R + 'static> IntoHandler<fn(A) -> R> for F {
    fn into_handler(self) -> Option<Handler<fn(A) -> R>> {
        Some(Handler::from(self))
    }
}

#[derive(Props)]
pub struct ShelfProps<B: Clone, K: Clone + 'static = Silent> {
    #[props(some, default, retypes)]
    pub groups: Option<Handler<fn(B) -> Vec<K>>>,
    #[props(default)]
    pub titles: Vec<K>,
    pub book: B,
}

fn shelved_by_nothing(props: ShelfProps<u8>) -> ShelfProps<u8> {
    props
}

fn digits(book: u8) -> Vec<char> {
    book.to_string().chars().collect()
}

/// A callback that answers a parameter retypes it by what it answers, written as a closure or named, whatever else it is handed.
#[test]
fn a_callback_that_answers_a_parameter_sets_its_type() {
    let plain = shelved_by_nothing(ShelfProps::props().book(1).build());
    assert!(plain.groups.is_none());

    let written = ShelfProps::props()
        .groups(|book: u8| vec![book > 1])
        .titles(vec![true])
        .book(2)
        .build();
    assert_eq!((written.groups.expect("set").0)(written.book), [true]);

    let named = ShelfProps::props()
        .__forward_groups(digits)
        .titles(vec!['a'])
        .book(12)
        .build();
    assert_eq!((named.groups.expect("set").0)(named.book), ['1', '2']);
}

#[derive(Props)]
#[props(former(checked = value, count = "write its `{rows}`"))]
struct ChoiceProps<K: Clone + 'static> {
    value: K,
}

#[derive(Props)]
#[props(former(checked = selected))]
struct FlagProps {
    #[props(default)]
    selected: bool,
}

/// The props a struct once had leave what it takes now as it was; that a call setting one is refused with what took its place is the derive's `compile_fail` example.
#[test]
fn a_struct_that_names_its_former_props_still_builds() {
    assert_eq!(ChoiceProps::props().value("small").build().value, "small");
    assert!(FlagProps::props().selected(true).build().selected);
}

/// What a `FilledProps` takes its label from.
#[derive(Clone)]
pub struct Named(&'static str);

impl From<&Named> for String {
    fn from(named: &Named) -> Self {
        named.0.to_string()
    }
}

#[derive(Props)]
pub struct FilledProps {
    #[props(into)]
    pub label: String,
    pub size: f32,
    #[props(some, default, fills(label), excludes(plain))]
    pub named: Option<Named>,
    #[props(default)]
    pub plain: bool,
}

/// The required prop takes its value from the one that fills it where a call writes no other, in any order with the rest.
#[test]
fn a_required_prop_is_filled_by_the_one_that_says_so() {
    let filled = FilledProps::props().named(Named("Save")).size(1.0).build();
    assert_eq!(
        (filled.label.as_str(), filled.named.unwrap().0),
        ("Save", "Save")
    );
    let filled = FilledProps::props().size(1.0).named(Named("Save")).build();
    assert_eq!(filled.label, "Save");
    let twice = FilledProps::props()
        .size(1.0)
        .named(Named("Save"))
        .named(Named("Open"));
    assert_eq!(twice.build().label, "Open");
    let handed = FilledProps::props()
        .size(1.0)
        .__forward_named(Some(Named("Save")));
    assert_eq!(handed.build().label, "Save");
}

#[test]
fn a_required_prop_written_as_well_keeps_what_was_written() {
    let before = FilledProps::props()
        .label("Mine")
        .size(1.0)
        .named(Named("Save"));
    assert_eq!(before.build().label, "Mine");
    let after = FilledProps::props()
        .size(1.0)
        .named(Named("Save"))
        .label("Mine");
    assert_eq!(after.build().label, "Mine");
    let maybe = FilledProps::props()
        .size(1.0)
        .maybe_named(None)
        .label("Mine");
    let maybe = maybe.build();
    assert!(maybe.named.is_none());
    assert_eq!(maybe.label, "Mine");
}

/// Whether an `Option` handed on holds a value is known only as the program runs.
#[test]
#[should_panic(expected = "leaves the required `label` with nothing to be")]
fn a_none_handed_on_with_the_required_prop_unwritten_says_what_is_missing() {
    let _ = FilledProps::props()
        .size(1.0)
        .__forward_named(None::<Named>);
}
