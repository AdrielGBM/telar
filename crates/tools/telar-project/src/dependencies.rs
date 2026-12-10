//! What a package's `Cargo.toml` says about the tooling crates `cargo telar` turns on for it.
//!
//! A tooling crate such as `telar-devtools` reaches an application as a dependency the application declares itself, optional unless the application also shows its previews. The CLI names its feature on the build, and `telar::app!` names the crate under `cfg(feature = "…")`, but only when this module answers that the package declares one: a package that does not builds exactly as if the crate did not exist.

use std::collections::BTreeSet;
use std::path::Path;

use crate::CargoManifest;

/// The devtools overlay `cargo telar dev` turns on, as the application's `Cargo.toml` names it and as the feature of the same name.
pub const DEVTOOLS_PACKAGE: &str = "telar-devtools";

/// The workshop `cargo telar preview` turns on to show the previews in, as the application's `Cargo.toml` names it and as the feature of the same name.
pub const WORKSHOP_PACKAGE: &str = "telar-workshop";

/// Whether the package at `package_dir` declares `dependency` with a feature of the same name to gate the tooling on: an optional dependency that feature turns on, as applications declare it, or a required one beside a feature of that name, as an application that also shows the crate's previews declares it. A `Cargo.toml` that cannot be read declares nothing.
///
/// The feature of an optional dependency has to be one that turns it on, or code gated on it would name a crate the build never compiled. Before the 2024 edition, Cargo gives an optional dependency an implicit feature of its own name unless some feature activates it as `dep:<name>`; from 2024 on, only an explicit feature exists, which is what `cargo add --optional` writes.
pub fn declares_tooling_dependency(package_dir: &Path, dependency: &str) -> bool {
    let Some(manifest) = CargoManifest::read(package_dir) else {
        return false;
    };
    let implicit_features = edition(&manifest, package_dir).is_some_and(|edition| edition < 2024);
    declares(&manifest, implicit_features, dependency)
}

/// The package's edition, through `edition.workspace = true` when it inherits one, and 2015 when it names none. `None` when an inherited edition cannot be found.
fn edition(manifest: &CargoManifest, package_dir: &Path) -> Option<u32> {
    let declared = manifest.table().get("package")?.get("edition");
    let spelled = match declared {
        None => return Some(2015),
        Some(toml::Value::String(edition)) => edition.clone(),
        Some(_) => {
            let root = crate::find_workspace_root(package_dir)?;
            CargoManifest::read(&root)?
                .table()
                .get("workspace")?
                .get("package")?
                .get("edition")?
                .as_str()?
                .to_string()
        }
    };
    spelled.parse().ok()
}

fn declares(manifest: &CargoManifest, implicit_features: bool, dependency: &str) -> bool {
    let features = manifest
        .table()
        .get("features")
        .and_then(toml::Value::as_table)
        .cloned()
        .unwrap_or_default();
    match is_optional_dependency(manifest, dependency) {
        None => false,
        Some(false) => features.contains_key(dependency),
        Some(true) => activates(&features, implicit_features, dependency),
    }
}

/// Whether `features` holds one of `dependency`'s name that turns the optional dependency on.
fn activates(features: &toml::Table, implicit_features: bool, dependency: &str) -> bool {
    let activation = format!("dep:{dependency}");
    if !features.contains_key(dependency) {
        return implicit_features
            && !features
                .values()
                .flat_map(feature_list)
                .any(|feature| feature == activation);
    }
    enabled_by(features, dependency).contains(&activation)
}

/// Whether `dependency` is optional where the package declares it under `[dependencies]`, or `None` where it does not.
fn is_optional_dependency(manifest: &CargoManifest, dependency: &str) -> Option<bool> {
    manifest
        .dependency_tables("dependencies")
        .filter_map(|table| table.get(dependency))
        .map(|declared| {
            declared
                .get("optional")
                .and_then(toml::Value::as_bool)
                .unwrap_or(false)
        })
        .reduce(|one, other| one || other)
}

fn enabled_by(features: &toml::Table, root: &str) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut queue = vec![root.to_string()];
    while let Some(feature) = queue.pop() {
        if !seen.insert(feature.clone()) {
            continue;
        }
        if let Some(value) = features.get(&feature) {
            queue.extend(feature_list(value));
        }
    }
    seen
}

fn feature_list(value: &toml::Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.as_str().map(str::to_string))
        .collect()
}

#[cfg(test)]
#[path = "dependencies.test.rs"]
mod tests;
