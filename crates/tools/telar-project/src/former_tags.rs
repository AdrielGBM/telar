//! The tags a crate of components once had, `[telar.former_tags]`, so that a view still writing one is told what took its place.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::Deserialize;

use crate::prelude::{PreludeEntry, is_plain_identifier};
use crate::{ResolvedFeatures, TelarManifest};

/// What took the place of a tag a crate no longer has.
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(try_from = "RawFormerTag")]
pub enum FormerTag {
    /// The call written now: a tag, and the attributes that make it what the former one was.
    Written(String),
    /// Nothing took its place.
    Gone,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawFormerTag {
    Replaced(bool),
    Written(String),
}

impl TryFrom<RawFormerTag> for FormerTag {
    type Error = String;

    fn try_from(raw: RawFormerTag) -> Result<Self, String> {
        match raw {
            RawFormerTag::Written(call) if called(&call).is_some() => Ok(Self::Written(call)),
            RawFormerTag::Replaced(false) => Ok(Self::Gone),
            RawFormerTag::Written(_) | RawFormerTag::Replaced(true) => Err(
                "a former tag is given the call written in its place, `\"switch\"` or `\"card variant:ghost\"`, or `false` when nothing took it"
                    .to_string(),
            ),
        }
    }
}

/// The tag `call` calls, or `None` when it opens with none.
fn called(call: &str) -> Option<&str> {
    call.split_whitespace()
        .next()
        .filter(|tag| is_plain_identifier(tag))
}

impl FormerTag {
    /// What a view still writing `tag` is told.
    pub fn told(&self, tag: &str) -> String {
        match self {
            Self::Written(call) => format!(
                "`{tag}` is written `{call}` now: `cargo telar docs {}` prints what it takes",
                called(call).unwrap_or(call)
            ),
            Self::Gone => format!("`{tag}` is gone, and nothing took its place"),
        }
    }
}

/// Why each entry of `tags` that names no tag, or names itself, is refused.
pub(crate) fn problems(tags: &BTreeMap<String, FormerTag>) -> Vec<String> {
    tags.iter()
        .filter_map(|(tag, now)| {
            if !is_plain_identifier(tag) {
                return Some(format!(
                    "`[telar.former_tags]` names `{tag}`, which is no tag"
                ));
            }
            matches!(now, FormerTag::Written(call) if called(call) == Some(tag)).then(|| {
                format!("`[telar.former_tags] {tag}` is written as itself, so it is no former tag")
            })
        })
        .collect()
}

/// Where cargo resolves each crate of a workspace, asked of cargo once, by the first lookup.
#[derive(Debug, Clone, Default)]
pub struct ResolvedCrates {
    workspace_root: PathBuf,
    dirs: OnceLock<Option<BTreeMap<String, PathBuf>>>,
}

impl ResolvedCrates {
    /// The crates of the workspace at `workspace_root`.
    pub fn of(workspace_root: &Path) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
            dirs: OnceLock::new(),
        }
    }

    fn dirs(&self) -> Option<&BTreeMap<String, PathBuf>> {
        self.dirs
            .get_or_init(|| {
                let metadata = crate::cargo_metadata(&self.workspace_root, ResolvedFeatures::All)?;
                Some(dirs_in(&metadata))
            })
            .as_ref()
    }

    /// Whether cargo could be asked.
    pub fn are_known(&self) -> bool {
        self.dirs().is_some()
    }

    /// The package directory of the crate Rust calls `name`.
    pub fn dir(&self, name: &str) -> Option<&Path> {
        self.dirs()?.get(name).map(PathBuf::as_path)
    }

    /// What `tag`, which nothing in scope answers to, was in a crate of `prelude`, or in the crate its own path names.
    pub fn former_tag(&self, tag: &str, prelude: &[PreludeEntry]) -> Option<FormerTag> {
        let (path, name) = tag.rsplit_once("::").unwrap_or(("", tag));
        let named = path.split("::").next().filter(|root| !root.is_empty());
        named
            .into_iter()
            .chain(prelude.iter().map(PreludeEntry::root_crate))
            .find_map(|root| {
                let manifest = TelarManifest::load(self.dir(root)?).ok()?;
                manifest.telar.former_tags.get(name).cloned()
            })
    }
}

fn dirs_in(metadata: &serde_json::Value) -> BTreeMap<String, PathBuf> {
    let mut dirs = BTreeMap::new();
    for package in metadata["packages"].as_array().into_iter().flatten() {
        let name = package["name"].as_str();
        let dir = package["manifest_path"]
            .as_str()
            .and_then(|manifest| Path::new(manifest).parent());
        if let (Some(name), Some(dir)) = (name, dir) {
            dirs.entry(name.replace('-', "_"))
                .or_insert_with(|| dir.to_path_buf());
        }
    }
    dirs
}

#[cfg(test)]
#[path = "former_tags.test.rs"]
mod tests;
