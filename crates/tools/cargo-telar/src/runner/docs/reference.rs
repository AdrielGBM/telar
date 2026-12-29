//! The reference as values, narrowed to what was asked for and written as Markdown or JSON.

use std::fmt::Write;

use serde::Serialize;
use telar_transpiler::language::{LanguageForm, SECTIONS, statement};
use telar_transpiler::preview_header::ArgList;
use telar_transpiler::{AttrSpec, PreviewOption, StateRead};

use super::components::ComponentDoc;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Reference {
    /// The sections a file is made of.
    pub(super) sections: Vec<FormDoc>,
    /// The lines of a view that are neither a tag nor a component.
    pub(super) statements: Vec<FormDoc>,
    pub(super) tags: Vec<TagDoc>,
    pub(super) attributes: Vec<AttributeDoc>,
    /// What a call of a component takes beside the component's own props.
    pub(super) call_keys: Vec<AttributeDoc>,
    /// What the header of a preview takes.
    pub(super) preview_options: Vec<FormDoc>,
    pub(super) components: Vec<ComponentDoc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct FormDoc {
    pub(super) name: &'static str,
    pub(super) form: String,
    pub(super) doc: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct TagDoc {
    pub(super) name: &'static str,
    pub(super) doc: &'static str,
    pub(super) attributes: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct AttributeDoc {
    pub(super) name: &'static str,
    pub(super) takes: String,
    pub(super) doc: &'static str,
    /// Why the value does not follow what it reads, for one that does not.
    pub(super) built: Option<String>,
    /// The tags that take it; empty for a key of a component call.
    pub(super) tags: Vec<&'static str>,
}

impl From<LanguageForm> for FormDoc {
    fn from(form: LanguageForm) -> Self {
        Self {
            name: form.name,
            form: form.form.to_string(),
            doc: form.doc,
        }
    }
}

impl AttributeDoc {
    fn of(spec: &AttrSpec) -> Self {
        Self {
            name: spec.key,
            takes: spec.takes(),
            doc: spec.doc,
            built: match spec.state {
                StateRead::Followed => None,
                StateRead::Refused(instead) => Some(format!(
                    "Decided as the box is built, so a `$` read in it is refused: {instead}."
                )),
                StateRead::Once(why) => Some(format!("Read once: {why}.")),
            },
            tags: Vec::new(),
        }
    }
}

/// An entry in few words: what it is named and the first sentence about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Index {
    entries: Vec<IndexEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct IndexEntry {
    group: &'static str,
    name: String,
    /// The path of a component, which tells it from another of its name.
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    doc: String,
}

const SECTIONS_TITLE: &str = "Sections";
const STATEMENTS_TITLE: &str = "Statements";
const TAGS_TITLE: &str = "Built-in tags";
const ATTRIBUTES_TITLE: &str = "Attributes";
const CALL_KEYS_TITLE: &str = "On a component call";
const PREVIEW_OPTIONS_TITLE: &str = "Preview options";
const COMPONENTS_TITLE: &str = "Components";

impl Reference {
    pub(super) fn of(components: Vec<ComponentDoc>) -> Self {
        let mut attributes: Vec<AttributeDoc> = Vec::new();
        let mut tags = Vec::new();
        for (name, _) in telar_transpiler::builtin_tags() {
            let specs = telar_transpiler::tag_attr_specs(name);
            for spec in &specs {
                let described = AttributeDoc::of(spec);
                let same = |known: &&mut AttributeDoc| {
                    known.name == described.name
                        && known.takes == described.takes
                        && known.doc == described.doc
                        && known.built == described.built
                };
                match attributes.iter_mut().find(same) {
                    Some(known) => known.tags.push(name),
                    None => attributes.push(AttributeDoc {
                        tags: vec![name],
                        ..described
                    }),
                }
            }
            tags.push(TagDoc {
                name,
                doc: telar_transpiler::builtin_tag_doc(name).unwrap_or_default(),
                attributes: specs.iter().map(|spec| spec.key).collect(),
            });
        }
        attributes.sort_by_key(|attribute| attribute.name);
        let lists = ArgList::ALL.into_iter().map(|list| FormDoc {
            name: list.key(),
            form: format!("{}(name:value …)", list.key()),
            doc: list.doc(),
        });
        let options = PreviewOption::ALL.into_iter().map(|option| FormDoc {
            name: option.key(),
            form: option.example().to_string(),
            doc: option.doc(),
        });
        Self {
            sections: SECTIONS.iter().copied().map(FormDoc::from).collect(),
            statements: telar_parser::ControlFlowKeyword::ALL
                .into_iter()
                .map(|keyword| statement(keyword).into())
                .collect(),
            tags,
            attributes,
            call_keys: telar_transpiler::component_call_attrs()
                .iter()
                .map(AttributeDoc::of)
                .collect(),
            preview_options: lists.chain(options).collect(),
            components,
        }
    }

    /// What is named by any of `names`, a tag with every attribute it takes, or the names nothing answers to. No name asks for everything.
    pub(super) fn only(self, names: &[String]) -> Result<Self, Vec<String>> {
        if names.is_empty() {
            return Ok(self);
        }
        let unknown: Vec<String> = names
            .iter()
            .filter(|name| !self.names().any(|known| asks_for(name, known)))
            .cloned()
            .collect();
        if !unknown.is_empty() {
            return Err(unknown);
        }
        let asked = |known: &str| names.iter().any(|name| asks_for(name, known));
        Ok(Self {
            sections: kept(self.sections, |form| asked(form.name)),
            statements: kept(self.statements, |form| asked(form.name)),
            attributes: kept(self.attributes, |attribute| {
                asked(attribute.name) || attribute.tags.iter().any(|tag| asked(tag))
            }),
            tags: kept(self.tags, |tag| asked(tag.name)),
            call_keys: kept(self.call_keys, |key| asked(key.name)),
            preview_options: kept(self.preview_options, |option| asked(option.name)),
            components: kept(self.components, |component| asked(&component.name)),
        })
    }

    fn names(&self) -> impl Iterator<Item = &str> {
        let forms = [&self.sections, &self.statements, &self.preview_options];
        forms
            .into_iter()
            .flatten()
            .map(|form| form.name)
            .chain(self.tags.iter().map(|tag| tag.name))
            .chain(self.attributes.iter().map(|attribute| attribute.name))
            .chain(self.call_keys.iter().map(|key| key.name))
            .chain(
                self.components
                    .iter()
                    .map(|component| component.name.as_str()),
            )
    }

    pub(super) fn index(&self) -> Index {
        let mut entries = Vec::new();
        let mut add = |group, name: &str, path: Option<&str>, doc: &str| {
            let entry = IndexEntry {
                group,
                name: name.to_string(),
                path: path.map(str::to_string),
                doc: first_sentence(doc),
            };
            if entries.last().is_none_or(|last: &IndexEntry| {
                (last.group, &last.name, &last.path) != (entry.group, &entry.name, &entry.path)
            }) {
                entries.push(entry);
            }
        };
        for (group, forms) in [
            (SECTIONS_TITLE, &self.sections),
            (STATEMENTS_TITLE, &self.statements),
        ] {
            forms
                .iter()
                .for_each(|form| add(group, form.name, None, form.doc));
        }
        self.tags
            .iter()
            .for_each(|tag| add(TAGS_TITLE, tag.name, None, tag.doc));
        for (group, attributes) in [
            (ATTRIBUTES_TITLE, &self.attributes),
            (CALL_KEYS_TITLE, &self.call_keys),
        ] {
            attributes
                .iter()
                .for_each(|attribute| add(group, attribute.name, None, attribute.doc));
        }
        self.preview_options
            .iter()
            .for_each(|option| add(PREVIEW_OPTIONS_TITLE, option.name, None, option.doc));
        self.components.iter().for_each(|component| {
            add(
                COMPONENTS_TITLE,
                &component.name,
                Some(&component.path),
                &component.doc,
            );
        });
        Index { entries }
    }

    pub(super) fn markdown(&self) -> String {
        let mut out = String::new();
        forms(&mut out, SECTIONS_TITLE, &self.sections);
        forms(&mut out, STATEMENTS_TITLE, &self.statements);
        title(&mut out, TAGS_TITLE, self.tags.is_empty());
        for tag in &self.tags {
            let taken: Vec<String> = tag
                .attributes
                .iter()
                .map(|key| format!("`{key}`"))
                .collect();
            entry(&mut out, &format!("`{}`", tag.name), tag.doc);
            if !taken.is_empty() {
                let _ = writeln!(out, "Takes {}.\n", taken.join(", "));
            }
        }
        attributes(&mut out, ATTRIBUTES_TITLE, &self.attributes);
        attributes(&mut out, CALL_KEYS_TITLE, &self.call_keys);
        forms(&mut out, PREVIEW_OPTIONS_TITLE, &self.preview_options);
        title(&mut out, COMPONENTS_TITLE, self.components.is_empty());
        for component in &self.components {
            write_component(&mut out, component);
        }
        format!("{}\n", out.trim_end())
    }
}

fn kept<T>(entries: Vec<T>, keep: impl FnMut(&T) -> bool) -> Vec<T> {
    entries.into_iter().filter(keep).collect()
}

/// Whether `asked` names the entry `known`, whose section may be named without its brackets and whose part by its own name, `header_style`.
fn asks_for(asked: &str, known: &str) -> bool {
    let bare = |name: &str| name.trim_matches(['[', ']']).to_string();
    known == asked
        || bare(known) == bare(asked)
        || known.strip_prefix("<part>").is_some_and(|suffix| {
            asked.len() > suffix.len()
                && asked.ends_with(suffix)
                && !telar_transpiler::STATE_STYLE_KEYS.contains(&asked)
        })
}

fn first_sentence(doc: &str) -> String {
    let line = doc.lines().next().unwrap_or_default();
    match line.find(". ") {
        Some(end) => line[..=end].to_string(),
        None => line.to_string(),
    }
}

pub(super) fn json(value: &impl Serialize) -> String {
    let mut text = serde_json::to_string_pretty(value).expect("the reference is plain data");
    text.push('\n');
    text
}

impl Index {
    pub(super) fn markdown(&self) -> String {
        let mut out = String::new();
        let mut group = "";
        for entry in &self.entries {
            if entry.group != group {
                group = entry.group;
                let _ = writeln!(
                    out,
                    "{}## {group}\n",
                    if out.is_empty() { "" } else { "\n" }
                );
            }
            let alike = |other: &&IndexEntry| other.group == group && other.name == entry.name;
            let place = match &entry.path {
                Some(path) if self.entries.iter().filter(alike).count() > 1 => {
                    format!(" (`{path}`)")
                }
                _ => String::new(),
            };
            let _ = match entry.doc.is_empty() {
                true => writeln!(out, "- `{}`{place}", entry.name),
                false => writeln!(out, "- `{}`{place}: {}", entry.name, entry.doc),
            };
        }
        out
    }
}

fn title(out: &mut String, text: &str, empty: bool) {
    if !empty {
        let _ = writeln!(out, "## {text}\n");
    }
}

fn entry(out: &mut String, name: &str, doc: &str) {
    let _ = writeln!(out, "### {name}\n");
    if !doc.is_empty() {
        let _ = writeln!(out, "{doc}\n");
    }
}

fn forms(out: &mut String, group: &str, forms: &[FormDoc]) {
    title(out, group, forms.is_empty());
    for form in forms {
        entry(out, &format!("`{}`", form.name), "");
        let _ = writeln!(out, "```rsx\n{}\n```\n\n{}\n", form.form, form.doc);
    }
}

fn attributes(out: &mut String, group: &str, attributes: &[AttributeDoc]) {
    title(out, group, attributes.is_empty());
    for attribute in attributes {
        entry(
            out,
            &format!("`{}`: {}", attribute.name, attribute.takes),
            attribute.doc,
        );
        if let Some(built) = &attribute.built {
            let _ = writeln!(out, "{built}\n");
        }
        if !attribute.tags.is_empty() {
            let _ = writeln!(out, "On `{}`.\n", attribute.tags.join("`, `"));
        }
    }
}

fn write_component(out: &mut String, component: &ComponentDoc) {
    entry(out, &format!("`{}`", component.name), &component.doc);
    let _ = writeln!(out, "`{}`\n", component.path);
    if component.layer {
        let _ = writeln!(
            out,
            "It draws on a layer of its own, so a call has nothing to place.\n"
        );
    }
    listed(out, "Props", &component.props, |prop| {
        let default = match (&prop.default, prop.required) {
            (_, true) => match &prop.filled_by {
                Some(filling) => format!(", required unless `{filling}` is written"),
                None => ", required".to_string(),
            },
            (Some(default), _) => format!(", `{default}` by default"),
            (None, false) => String::new(),
        };
        let excludes = match prop.excludes.is_empty() {
            true => String::new(),
            false => format!(", not with `{}`", prop.excludes.join("`, `")),
        };
        (
            format!("`{}`: `{}`{default}{excludes}", prop.name, prop.takes),
            prop.doc.as_str(),
        )
    });
    listed(out, "Children", &component.slots, |slot| {
        let named = match &slot.slot {
            Some(name) => format!("`slot:\"{name}\"`"),
            None => "bare children".to_string(),
        };
        let with = match &slot.with {
            Some(value) => format!(", built with a `{value}`"),
            None => String::new(),
        };
        (format!("{named}{with}"), slot.doc.as_str())
    });
    listed(out, "Parts", &component.parts, |part| {
        (format!("`{}_style`", part.name), part.doc.as_str())
    });
}

fn listed<T>(out: &mut String, name: &str, items: &[T], line: impl Fn(&T) -> (String, &str)) {
    if items.is_empty() {
        return;
    }
    let _ = writeln!(out, "{name}:\n");
    for item in items {
        let (head, doc) = line(item);
        let _ = match doc.is_empty() {
            true => writeln!(out, "- {head}"),
            false => writeln!(out, "- {head}. {}", doc.replace('\n', "\n  ")),
        };
    }
    out.push('\n');
}

#[cfg(test)]
#[path = "reference.test.rs"]
mod tests;
