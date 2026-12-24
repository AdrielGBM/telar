//! One name says one thing on every component: which way a prop's value goes, which prop a report is of, and what a suffix promises, read off the schema `#[derive(Props)]` writes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use telar::preview::{HasPropsSchema, PropField, PropsSchema};

use crate::{
    AccordionItemProps, BreadcrumbItemProps, CaptionedProps, CarouselItemProps, CellProps,
    DisclosureChevronProps, NavigationMenuItemProps, NavigationMenuLinkProps, OptionProps,
    RadioProps, ResizeHandleProps, StepProps, SubmenuProps, TabProps, TableColumnProps,
    TableRowProps, ToggleItemProps,
};

/// The schemas of the props a preview shows, and of the parts no preview shows on their own.
fn schemas() -> Vec<&'static PropsSchema> {
    let previewed = crate::telar_all_previews()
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
        CarouselItemProps::schema(),
        CellProps::schema(),
        OptionProps::<&'static str>::schema(),
        SubmenuProps::<&'static str>::schema(),
        TableColumnProps::schema(),
        TableRowProps::<&'static str>::schema(),
    ];
    previewed
        .chain(parts)
        .map(|schema| (schema.name, schema))
        .collect::<BTreeMap<_, _>>()
        .into_values()
        .collect()
}

/// The names of the props structs the crate offers, read from its sources.
fn props_structs(dir: &Path, found: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).expect("the crate's sources") {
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

#[test]
fn every_props_struct_is_held_to_the_rules() {
    let mut offered = BTreeSet::new();
    props_structs(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut offered,
    );
    let read: BTreeSet<String> = schemas().iter().map(|s| s.name.to_string()).collect();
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

/// `on_` is what the component calls, `track_` the caller's signal it writes, and nothing else starts so.
#[test]
fn a_prop_says_which_way_its_value_goes() {
    no_findings(props().iter().filter_map(|prop| {
        let called = prop
            .ty
            .split('<')
            .next()
            .is_some_and(|ty| ty.ends_with("Handler"));
        let written = argument_of(&prop.ty, "RwSignal").is_some();
        (prop.name.starts_with("on_") != called || prop.name.starts_with("track_") != written)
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
            name if name.ends_with("_style") => prop.ty == "SurfaceAmendment",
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
