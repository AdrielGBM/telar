//! The parsed, owned form of a catalog, and the TOML grammar that produces it.
//!
//! Two things need this and they arrive from opposite directions. The transpiler's baker parses a project's `locales/` at build time and serializes the result to `&'static` Rust — the fast path, no parser in the binary. An application with no `.rsx` file in it has no transpiler to do that, and loads the same TOML at runtime instead, leaking it to `&'static` so every lookup afterwards is the identical [`crate::translate`] over the identical [`Catalog`].
//!
//! Both read the *same grammar*, which is why it lives here rather than in either of them: a `{name}` placeholder, an escaped brace or a plural table that meant one thing to the baker and another at runtime would be a bug nobody could see from either side.

use std::collections::BTreeMap;

use semantics_core::{LocaleTag, LocaleTagError, locale_tag};

use crate::message::{Catalog, Entry, Message, Part};
use crate::plural::PluralCategory;

/// One piece of a message: literal text or a `{name}` placeholder.
#[derive(Debug, Clone, PartialEq)]
pub enum PartModel {
    /// Text copied through unchanged.
    Lit(String),
    /// A `{name}` placeholder, holding the name between the braces.
    Arg(String),
}

/// A parsed message: `Plain` when it has no placeholders, `Format` otherwise.
#[derive(Debug, Clone, PartialEq)]
pub enum MessageModel {
    /// A message with no placeholders.
    Plain(String),
    /// A message made of literal and placeholder parts, in source order.
    Format(Vec<PartModel>),
    /// Per-CLDR-category messages, keyed by category name and always containing `other`. `BTreeMap` keeps the emitted order deterministic, as everywhere else in the baker.
    Plural(BTreeMap<String, MessageModel>),
}

impl MessageModel {
    /// The placeholder names this message expects, in source order (with duplicates removed). A plural contributes the union across its branches: which one a call renders is a runtime decision.
    pub fn arg_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut push = |name: &String| {
            if !names.contains(name) {
                names.push(name.clone());
            }
        };
        match self {
            MessageModel::Plain(_) => {}
            MessageModel::Format(parts) => {
                for p in parts {
                    if let PartModel::Arg(name) = p {
                        push(name);
                    }
                }
            }
            MessageModel::Plural(branches) => {
                for name in branches.values().flat_map(MessageModel::arg_names) {
                    push(&name);
                }
            }
        }
        names
    }
}

/// A whole catalog as parsed: available locales, the fallback locale, and every key's per-locale messages. `BTreeMap`s keep output deterministic so unchanged catalogs don't retrigger recompilation — and, for the runtime path, give [`leak`](Self::leak) the sorted order [`Catalog`]'s binary searches rely on.
#[derive(Debug, Clone)]
pub struct CatalogModel {
    /// The locales the catalog has translations for.
    pub locales: Vec<LocaleTag>,
    /// The locale a key falls back to when the active one lacks it.
    pub default_locale: LocaleTag,
    /// Each key's message per locale.
    pub entries: BTreeMap<String, BTreeMap<LocaleTag, MessageModel>>,
}

impl CatalogModel {
    /// Whether `key` is defined in at least one locale.
    pub fn contains_key(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    /// The placeholder names expected for `key`, taken from the default-locale message (falling back to any locale that defines the key). Used to validate `t!` arguments.
    pub fn arg_names(&self, key: &str) -> Option<Vec<String>> {
        let per_locale = self.entries.get(key)?;
        let msg = per_locale
            .get(&self.default_locale)
            .or_else(|| per_locale.values().next())?;
        Some(msg.arg_names())
    }

    /// Every key of the catalog, in sorted order.
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.entries.keys()
    }

    /// Merges every `(locale, TOML, source)` into one catalog, `None` when there is no source. `source` is how the caller names where the TOML came from, a file path for the baker or a locale tag for a string held in memory, and comes back in the error, as it does for a locale that is no BCP 47 tag.
    ///
    /// `default` is the fallback locale when the active one lacks a key; an unknown or absent one resolves to `en` if the catalog has it, else the first tag alphabetically. Defining one key twice for one locale is an error rather than a last-writer-wins: the two definitions came from different files, and which of them a user sees would otherwise depend on directory order.
    ///
    /// Locales are read as [`LocaleTag`]s, so `pt_BR.toml` and `pt-br/` are one locale, `pt-BR`.
    pub fn from_sources<S: Clone>(
        sources: &[(&str, &str, S)],
        default: Option<&LocaleTag>,
    ) -> Result<Option<Self>, CatalogError<S>> {
        let mut entries: BTreeMap<String, BTreeMap<LocaleTag, MessageModel>> = BTreeMap::new();
        let mut locales: Vec<LocaleTag> = Vec::new();
        for (tag, content, source) in sources {
            let in_source = |problem| CatalogError {
                source: source.clone(),
                problem,
            };
            let tag = LocaleTag::parse(tag)
                .map_err(|error| in_source(SourceProblem::NotALocale(error)))?;
            if !locales.contains(&tag) {
                locales.push(tag.clone());
            }
            let table: toml::Table = content
                .parse()
                .map_err(|e: toml::de::Error| in_source(syntax_problem(content, &e)))?;
            let mut flat = BTreeMap::new();
            flatten(&table, String::new(), &mut flat).map_err(in_source)?;
            for (key, message) in flat {
                let per_locale = entries.entry(key.clone()).or_default();
                if per_locale.insert(tag.clone(), message).is_some() {
                    return Err(in_source(SourceProblem::DuplicateKey { key, locale: tag }));
                }
            }
        }
        if locales.is_empty() {
            return Ok(None);
        }
        locales.sort();

        let default_locale = default
            .filter(|d| locales.contains(d))
            .or_else(|| locales.iter().find(|l| **l == locale_tag!("en")))
            .cloned()
            .unwrap_or_else(|| locales[0].clone());

        Ok(Some(Self {
            locales,
            default_locale,
            entries,
        }))
    }

    /// The same catalog as `&'static` data, indistinguishable from a baked one at the point of use.
    ///
    /// It leaks, deliberately: [`Catalog`] is `&'static` throughout so that the baked path costs no allocation and no lifetime, and a runtime-loaded catalog buys into the same deal. A catalog is loaded once at startup and read for the life of the process, so the leak is the allocation — call it that many times, not once per language switch.
    ///
    /// The returned data is heap-allocated, so unlike a catalog baked into a hot-reload dylib it stays valid after that dylib is unloaded.
    pub fn leak(&self) -> &'static Catalog {
        let entries: Vec<Entry> = self
            .entries
            .iter()
            .map(|(key, per_locale)| Entry {
                key: leak_str(key),
                messages: leak_slice(
                    per_locale
                        .iter()
                        .map(|(locale, message)| (locale.clone(), leak_message(message)))
                        .collect(),
                ),
            })
            .collect();
        Box::leak(Box::new(Catalog {
            locales: leak_slice(self.locales.clone()),
            default_locale: self.default_locale.clone(),
            entries: leak_slice(entries),
        }))
    }
}

/// Why a catalog does not load, and which of the sources given to [`CatalogModel::from_sources`] it is in.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogError<S> {
    /// The source the problem was found in, as the caller named it to [`from_sources`](CatalogModel::from_sources).
    pub source: S,
    /// What is wrong with it.
    pub problem: SourceProblem,
}

#[derive(Debug, Clone, PartialEq)]
/// What is wrong with one source of a catalog.
pub enum SourceProblem {
    /// Not TOML. `line` is 1-based, where the parser could tell.
    Syntax {
        /// The 1-based line of the error, where the parser could tell.
        line: Option<usize>,
        /// The parser's description of the error.
        message: String,
    },
    /// A plural table has a branch that is not a string.
    PluralNotString {
        /// The key of the plural table.
        key: String,
        /// The TOML type found where a string was expected.
        found: &'static str,
    },
    /// A key holds something other than a string or a plural table.
    UnsupportedType {
        /// The offending key.
        key: String,
        /// The TOML type found.
        found: &'static str,
    },
    /// The key is defined for this locale in another source too.
    DuplicateKey {
        /// The key defined twice.
        key: String,
        /// The locale it is defined twice for.
        locale: LocaleTag,
    },
    /// The locale the source is named after is no BCP 47 tag.
    NotALocale(LocaleTagError),
}

impl SourceProblem {
    /// The 1-based line the problem is on, for the problems that have one.
    pub fn line(&self) -> Option<usize> {
        match self {
            Self::Syntax { line, .. } => *line,
            Self::PluralNotString { .. }
            | Self::UnsupportedType { .. }
            | Self::DuplicateKey { .. }
            | Self::NotALocale(_) => None,
        }
    }
}

impl std::fmt::Display for SourceProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Syntax { message, .. } => write!(f, "{message}"),
            Self::PluralNotString { key, found } => {
                write!(f, "plural `{key}` must be a string, found `{found}`")
            }
            Self::UnsupportedType { key, found } => write!(
                f,
                "key `{key}` has unsupported type `{found}` (translations must be strings)"
            ),
            Self::DuplicateKey { key, locale } => write!(
                f,
                "duplicate key `{key}` for locale `{locale}` (already defined in another file)"
            ),
            Self::NotALocale(error) => write!(f, "named after no locale: {error}"),
        }
    }
}

impl<S: std::fmt::Display> std::fmt::Display for CatalogError<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let source = &self.source;
        match self.problem.line() {
            Some(line) => write!(f, "parsing {source}, line {line}: {}", self.problem),
            None if matches!(self.problem, SourceProblem::Syntax { .. }) => {
                write!(f, "parsing {source}: {}", self.problem)
            }
            None => write!(f, "{source}: {}", self.problem),
        }
    }
}

fn syntax_problem(content: &str, error: &toml::de::Error) -> SourceProblem {
    SourceProblem::Syntax {
        line: error.span().map(|span| {
            content
                .get(..span.start)
                .map_or(1, |before| before.matches('\n').count() + 1)
        }),
        message: error.message().to_string(),
    }
}

fn leak_str(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

fn leak_slice<T>(items: Vec<T>) -> &'static [T] {
    Box::leak(items.into_boxed_slice())
}

fn leak_message(message: &MessageModel) -> Message {
    match message {
        MessageModel::Plain(text) => Message::Plain(leak_str(text)),
        MessageModel::Format(parts) => Message::Format(leak_slice(
            parts
                .iter()
                .map(|p| match p {
                    PartModel::Lit(s) => Part::Lit(leak_str(s)),
                    PartModel::Arg(s) => Part::Arg(leak_str(s)),
                })
                .collect(),
        )),
        MessageModel::Plural(branches) => Message::Plural(leak_slice(
            branches
                .iter()
                .filter_map(|(name, message)| {
                    Some((PluralCategory::parse(name)?, leak_message(message)))
                })
                .collect(),
        )),
    }
}

/// Whether `table` spells a plural set rather than a namespace: every key is a CLDR category *and* `other` is among them.
///
/// Both halves matter. Requiring `other` is what CLDR requires of any language, and it keeps a namespace that happens to hold a single `one = "…"` key from being swallowed; requiring every key to be a category keeps a namespace with a stray `few` sibling from being misread.
pub fn is_plural_table(table: &toml::Table) -> bool {
    !table.is_empty()
        && table.contains_key("other")
        && table.keys().all(|k| PluralCategory::parse(k).is_some())
}

/// Flattens nested TOML tables into dotted keys (`[settings] title = ".."` → `settings.title`). String scalars become messages; other scalars are coerced to their display; arrays/datetimes are rejected.
pub fn flatten(
    table: &toml::Table,
    prefix: String,
    out: &mut BTreeMap<String, MessageModel>,
) -> Result<(), SourceProblem> {
    for (key, value) in table {
        let full = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        match value {
            toml::Value::Table(inner) if is_plural_table(inner) => {
                let mut branches = BTreeMap::new();
                for (category, message) in inner {
                    let toml::Value::String(s) = message else {
                        return Err(SourceProblem::PluralNotString {
                            key: format!("{full}.{category}"),
                            found: message.type_str(),
                        });
                    };
                    branches.insert(category.clone(), parse_message(s));
                }
                out.insert(full, MessageModel::Plural(branches));
            }
            toml::Value::Table(inner) => flatten(inner, full, out)?,
            toml::Value::String(s) => {
                out.insert(full, parse_message(s));
            }
            toml::Value::Integer(_) | toml::Value::Float(_) | toml::Value::Boolean(_) => {
                out.insert(full, MessageModel::Plain(value.to_string()));
            }
            other => {
                return Err(SourceProblem::UnsupportedType {
                    key: full,
                    found: other.type_str(),
                });
            }
        }
    }
    Ok(())
}

/// Splits a message string into literal/placeholder parts. `{name}` is a named placeholder (whitespace inside is trimmed); `{{` / `}}` are escaped literal braces. A string with no placeholders yields [`MessageModel::Plain`].
pub fn parse_message(content: &str) -> MessageModel {
    let mut parts: Vec<PartModel> = Vec::new();
    let mut literal = String::new();
    let mut chars = content.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                literal.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                literal.push('}');
            }
            '{' => {
                if !literal.is_empty() {
                    parts.push(PartModel::Lit(std::mem::take(&mut literal)));
                }
                let mut name = String::new();
                for ec in chars.by_ref() {
                    if ec == '}' {
                        break;
                    }
                    name.push(ec);
                }
                parts.push(PartModel::Arg(name.trim().to_string()));
            }
            _ => literal.push(c),
        }
    }
    if !literal.is_empty() {
        parts.push(PartModel::Lit(literal));
    }
    if parts.iter().all(|p| matches!(p, PartModel::Lit(_))) {
        let text: String = parts
            .into_iter()
            .map(|p| match p {
                PartModel::Lit(s) => s,
                PartModel::Arg(_) => unreachable!(),
            })
            .collect();
        MessageModel::Plain(text)
    } else {
        MessageModel::Format(parts)
    }
}

impl Catalog {
    /// A catalog parsed from one locale's TOML, for an application whose translations are a string it already holds — an `include_str!`, a downloaded pack, a test.
    ///
    /// The format is the one the baker reads: dotted or nested keys, `{name}` placeholders, a table of CLDR categories for a plural.
    pub fn from_toml(locale: &LocaleTag, toml: &str) -> Result<&'static Catalog, String> {
        let tag = locale.to_string();
        CatalogModel::from_sources(&[(tag.as_str(), toml, tag.as_str())], Some(locale))
            .map_err(|error| error.to_string())?
            .map(|model| model.leak())
            .ok_or_else(|| format!("no catalog for `{locale}`"))
    }

    /// A catalog loaded from a directory of `<locale>.toml` files — the `locales/` layout the transpiler bakes from, read at runtime instead.
    ///
    /// This is the answer for an application with no `.rsx` files: the baked `CATALOG` only exists where the transpiler ran, so without this there is no way to reach [`crate::translate`] at all. `default` names the fallback locale; `None` resolves to `en` when present, else the first tag alphabetically. A file named after no BCP 47 tag is an error naming it.
    pub fn from_dir(
        dir: impl AsRef<std::path::Path>,
        default: Option<&LocaleTag>,
    ) -> Result<&'static Catalog, String> {
        let dir = dir.as_ref();
        let read = std::fs::read_dir(dir).map_err(|e| format!("reading {}: {e}", dir.display()))?;
        let mut files: Vec<(String, String, String)> = Vec::new();
        for entry in read.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            let Some(tag) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let content = std::fs::read_to_string(&path)
                .map_err(|e| format!("reading {}: {e}", path.display()))?;
            files.push((tag.to_string(), content, path.display().to_string()));
        }
        files.sort();
        let sources: Vec<(&str, &str, &str)> = files
            .iter()
            .map(|(tag, content, label)| (tag.as_str(), content.as_str(), label.as_str()))
            .collect();
        CatalogModel::from_sources(&sources, default)
            .map_err(|error| error.to_string())?
            .map(|model| model.leak())
            .ok_or_else(|| format!("no <locale>.toml files in {}", dir.display()))
    }
}

#[cfg(test)]
#[path = "catalog.test.rs"]
mod tests;
