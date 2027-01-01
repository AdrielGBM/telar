//! One name says one thing on every component: which way a prop's value goes, which prop a report is of, and what a suffix promises, read off the schema `#[derive(Props)]` writes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use telar::preview::{HasPropsSchema, PropField, PropsSchema};
use telar_components::{
    AccordionItemProps, BreadcrumbItemProps, CaptionedProps, CarouselItemProps, CellProps,
    DisclosureChevronProps, NavigationMenuItemProps, NavigationMenuLinkProps, OptionProps,
    RadioProps, ResizeHandleProps, StepProps, SubmenuProps, TabProps, TableColumnProps,
    TableRowPanelProps, TableRowProps, ToggleItemProps, TreeLabelProps,
};
use telar_devtools::{
    AccessibilityPanelProps, FailurePanelProps, InspectionMarksProps, InspectionTogglesProps,
    InspectorPanelProps, StatePanelProps,
};
use telar_icons::IconProps;
use telar_markdown::MarkdownProps;
use telar_navigate::{NavHostProps, PageIdentity, TabHostProps};
use telar_project::AssetKind;

/// A page of the hosts whose props are read here.
#[derive(Clone, Debug, PartialEq)]
struct Place;

impl PageIdentity for Place {}

/// The schemas of the props a preview shows, and of the parts no preview shows on their own.
fn schemas() -> Vec<&'static PropsSchema> {
    let previewed = telar_components::telar_all_previews()
        .into_iter()
        .filter_map(|entry| entry.props)
        .map(|props| props());
    let parts = [
        AccordionItemProps::schema(),
        BreadcrumbItemProps::schema(),
        CaptionedProps::schema(),
        DisclosureChevronProps::schema(),
        NavigationMenuItemProps::schema(),
        NavigationMenuLinkProps::schema(),
        RadioProps::<bool>::schema(),
        ResizeHandleProps::<f32>::schema(),
        StepProps::schema(),
        TabProps::<bool>::schema(),
        ToggleItemProps::<bool>::schema(),
        TreeLabelProps::schema(),
        CarouselItemProps::schema(),
        CellProps::<&'static str>::schema(),
        OptionProps::<&'static str>::schema(),
        SubmenuProps::<&'static str>::schema(),
        TableColumnProps::<&'static str>::schema(),
        TableRowPanelProps::schema(),
        TableRowProps::<&'static str, &'static str>::schema(),
        AccessibilityPanelProps::schema(),
        FailurePanelProps::schema(),
        InspectionMarksProps::schema(),
        InspectionTogglesProps::schema(),
        InspectorPanelProps::schema(),
        StatePanelProps::schema(),
        IconProps::schema(),
        MarkdownProps::schema(),
        NavHostProps::<Place>::schema(),
        TabHostProps::<bool, Place>::schema(),
    ];
    previewed
        .chain(parts)
        .map(|schema| (schema.name, schema))
        .collect::<BTreeMap<_, _>>()
        .into_values()
        .collect()
}

/// The names of the props structs a crate's sources declare.
fn props_structs(dir: &Path, found: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).expect("a crate's sources") {
        let path = entry.expect("an entry of the sources").path();
        if path.is_dir() {
            props_structs(&path, found);
            continue;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if !(name.ends_with(".rsx") || name.ends_with(".rs")) || name.contains(".test.") {
            continue;
        }
        let component = name.strip_suffix(".rsx").map(|stem| {
            stem.split('_')
                .map(|word| word[..1].to_uppercase() + &word[1..])
                .collect::<String>()
        });
        let source = std::fs::read_to_string(&path).expect("a source file");
        found.extend(source.lines().filter_map(|line| {
            let name = line.strip_prefix("pub struct ")?;
            let name = &name[..name.find(|c: char| !c.is_alphanumeric())?];
            match (name, &component) {
                ("Props", Some(component)) => Some(format!("{component}Props")),
                _ => name.ends_with("Props").then(|| name.to_string()),
            }
        }));
    }
}

/// The library the packaging tests build, which offers nothing to an application.
const LIBRARY_FIXTURE: &str = "telar-rsx-fixture";

/// The props structs the first-party plugins offer: those a crate declares and its root names.
fn offered() -> BTreeSet<String> {
    let plugins = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    let mut offered = BTreeSet::new();
    for plugin in std::fs::read_dir(plugins).expect("the plugins") {
        let plugin = plugin.expect("a plugin");
        if plugin.file_name() == LIBRARY_FIXTURE {
            continue;
        }
        let src = plugin.path().join("src");
        let root = std::fs::read_to_string(src.join("lib.rs")).expect("a plugin's root");
        let named: BTreeSet<&str> = root
            .split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .collect();
        let mut declared = BTreeSet::new();
        props_structs(&src, &mut declared);
        offered.extend(
            declared
                .into_iter()
                .filter(|name| named.contains(name.as_str())),
        );
    }
    offered
}

#[test]
fn every_props_struct_is_held_to_the_rules() {
    let read: BTreeSet<String> = schemas().iter().map(|s| s.name.to_string()).collect();
    let offered = offered();
    let missing: Vec<&String> = offered.difference(&read).collect();
    assert!(missing.is_empty(), "read no schema of {missing:?}");
}

/// A prop and the type it is declared with, without spaces and without the `Option` that only says it may be left out.
struct Prop {
    component: &'static str,
    name: &'static str,
    ty: String,
}

impl Prop {
    fn of(schema: &'static PropsSchema, field: &'static PropField) -> Self {
        let ty: String = field.ty.split_whitespace().collect();
        let ty = argument_of(&ty, "Option").map_or(ty.clone(), str::to_string);
        Self {
            component: schema.name,
            name: field.name,
            ty,
        }
    }
}

impl std::fmt::Display for Prop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "`{}::{}: {}`", self.component, self.name, self.ty)
    }
}

/// What `ty` holds when it is a `wrapper<…>`.
fn argument_of<'a>(ty: &'a str, wrapper: &str) -> Option<&'a str> {
    ty.strip_prefix(wrapper)?
        .strip_prefix('<')?
        .strip_suffix('>')
}

/// The value `ty` carries, the same whether or not it may be absent.
fn value_of(ty: &str) -> &str {
    argument_of(ty, "Option").unwrap_or(ty)
}

/// Handlers told a bound value on an act of the person's, not on each change of it.
const ACTS: [&str; 1] = ["on_complete"];

/// Props of the narrow surface alone, with no wide prop beside them.
const NARROW_ONLY: [&str; 1] = ["DialogProps::narrow_form"];

fn props() -> Vec<Prop> {
    schemas()
        .into_iter()
        .flat_map(|schema| schema.fields.iter().map(|field| Prop::of(schema, field)))
        .collect()
}

fn no_findings(findings: impl IntoIterator<Item = String>) {
    let findings: BTreeSet<String> = findings.into_iter().collect();
    let findings: Vec<String> = findings.into_iter().collect();
    assert!(findings.is_empty(), "\n{}", findings.join("\n"));
}

/// `on_` is what the component calls to tell of something, `track_` the caller's signal it writes, and nothing else starts so. What it calls for an answer is named for the answer, `format` or `style`, unless what it asks is about something that happened, as `on_key` is.
#[test]
fn a_prop_says_which_way_its_value_goes() {
    no_findings(props().iter().filter_map(|prop| {
        let called = prop
            .ty
            .split('<')
            .next()
            .is_some_and(|ty| ty.ends_with("Handler"));
        let answers = called && prop.ty.contains("->");
        let written = argument_of(&prop.ty, "RwSignal").is_some();
        (prop.name.starts_with("on_") != called && !answers
            || prop.name.starts_with("track_") != written)
            .then(|| prop.to_string())
    }));
}

/// The value a component is bound to first reports through `on_change`, a control that is on or off through `on_toggle`, and any other through `on_<prop>_change`, which names a prop that is there.
#[test]
fn a_report_of_a_bound_value_names_the_prop() {
    let mut components: BTreeMap<&str, Vec<Prop>> = BTreeMap::new();
    for prop in props() {
        components.entry(prop.component).or_default().push(prop);
    }
    no_findings(components.values().flat_map(|props| {
        let bound: Vec<(&str, &str)> = props
            .iter()
            .filter_map(|prop| Some((prop.name, argument_of(&prop.ty, "Binding")?)))
            .collect();
        props.iter().filter_map(move |prop| {
            let told = value_of(
                argument_of(&prop.ty, "Handler")?
                    .strip_prefix("fn(")?
                    .strip_suffix(')')?,
            );
            let of = prop
                .name
                .strip_prefix("on_")
                .and_then(|name| name.strip_suffix("_change"));
            let wrong = match of {
                Some(of) => !props.iter().any(|prop| prop.name == of),
                None => {
                    !["on_change", "on_toggle"].contains(&prop.name)
                        && !ACTS.contains(&prop.name)
                        && bound.iter().any(|(_, value)| value_of(value) == told)
                }
            };
            wrong.then(|| prop.to_string())
        })
    }));
}

/// A flag names what is on: a part left out is `<part>_hidden`, never the negation of what the component does by itself.
#[test]
fn a_flag_names_what_is_on() {
    no_findings(props().iter().filter_map(|prop| {
        let flag = ["bool", "Reactive<bool>"].contains(&prop.ty.as_str());
        let negated = ["un", "no_", "not_", "without_", "hide_", "hides_"]
            .iter()
            .any(|affix| prop.name.starts_with(affix));
        (flag && negated).then(|| prop.to_string())
    }));
}

/// `size` is the shared step every control is drawn at, and `_style`, `_icon`, `_label` and `narrow_` each keep one promise.
#[test]
fn a_suffix_keeps_its_promise() {
    let props = props();
    no_findings(props.iter().filter_map(|prop| {
        let keeps = match prop.name {
            "size" => prop.ty.contains("ControlSize"),
            name if name.ends_with("_style") => prop.ty == "Handler<fn(RectStyle,Rect)->RectStyle>",
            name if name.ends_with("_icon") => prop.ty == "IconContent",
            name if name.ends_with("_label") => prop.ty.contains("String"),
            name => name.strip_prefix("narrow_").is_none_or(|wide| {
                NARROW_ONLY.contains(&format!("{}::{name}", prop.component).as_str())
                    || props
                        .iter()
                        .any(|other| other.component == prop.component && other.name == wide)
            }),
        };
        (!keeps).then(|| prop.to_string())
    }));
}

/// What the previews of the list components draw an icon with, which the crate keeps to itself.
const LIST_PREVIEW_ICON: &str = "icon_content";

/// A literal id is baked only where the build knows the prop takes an icon: one it does not know of draws nothing in a package that only bakes.
#[test]
fn every_prop_that_takes_an_icon_has_its_literal_ids_baked() {
    let icons = AssetKind::Icon.component().expect("icons are named by id");
    let tag = |component: &str| {
        let name = component.strip_suffix("Props").unwrap_or(component);
        name.char_indices()
            .flat_map(|(at, c)| {
                let word = c.is_uppercase() && at > 0;
                word.then_some('_').into_iter().chain(c.to_lowercase())
            })
            .collect::<String>()
    };
    let offered = offered();
    let taking: BTreeSet<String> = props()
        .iter()
        .filter(|prop| prop.ty == "IconContent" && offered.contains(prop.component))
        .map(|prop| format!("{} {}", tag(prop.component), prop.name))
        .collect();
    let baked: BTreeSet<String> = icons
        .carriers
        .iter()
        .filter(|carrier| carrier.tag != LIST_PREVIEW_ICON)
        .map(|carrier| format!("{} {}", carrier.tag, carrier.prop))
        .collect();
    assert_eq!(baked, taking);
}
