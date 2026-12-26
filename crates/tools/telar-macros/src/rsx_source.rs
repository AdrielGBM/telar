//! `rsx_source!(crate::path::to::module)`: a `.rsx` of the calling package as text, with the handles its transpile found in it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::ext::IdentExt;
use telar_project::{BuildFlavor, BuildIndex};

type Stamp = Option<(SystemTime, u64)>;
type Loaded = (Stamp, Option<Rc<BuildIndex>>);

thread_local! {
    // Keyed by the index's modification time and size as well as the package, since rust-analyzer's proc-macro server outlives a transpile.
    static INDEXES: RefCell<HashMap<PathBuf, Loaded>> = RefCell::new(HashMap::new());
}

fn index(package: &Path, flavor: BuildFlavor) -> Option<Rc<BuildIndex>> {
    let path = package.join(".telar").join(flavor.index_filename());
    let stamp = std::fs::metadata(&path)
        .and_then(|metadata| Ok((metadata.modified()?, metadata.len())))
        .ok();
    INDEXES.with(|indexes| {
        let mut indexes = indexes.borrow_mut();
        if let Some((loaded, index)) = indexes.get(&path)
            && *loaded == stamp
        {
            return index.clone();
        }
        let index = telar_project::read_build_index(package, flavor).map(Rc::new);
        indexes.insert(path, (stamp, index.clone()));
        index
    })
}

pub(crate) fn expand(input: TokenStream2) -> syn::Result<TokenStream2> {
    let module: syn::Path = syn::parse2(input)?;
    let package = std::env::var_os("CARGO_MANIFEST_DIR")
        .ok_or_else(|| syn::Error::new_spanned(&module, "CARGO_MANIFEST_DIR not set"))?;
    let package = Path::new(&package);
    let flavor = crate::wired_flavor(package)
        .map_err(|error| syn::Error::new_spanned(&module, format!("rsx: {error}")))?;
    expand_in(&module, package, flavor)
}

fn expand_in(module: &syn::Path, package: &Path, flavor: BuildFlavor) -> syn::Result<TokenStream2> {
    let refuse = |message: String| syn::Error::new_spanned(module, message);
    let mut segments = module.segments.iter().map(|segment| segment.ident.unraw());
    let root = segments.next().map(|root| root.to_string());
    if !matches!(root.as_deref(), Some("crate" | "$crate")) {
        return Err(refuse(
            "name the module from the crate's root: `crate::features::card` for `src/features/card.rsx`".to_string(),
        ));
    }
    let names: Vec<String> = segments.map(|segment| segment.to_string()).collect();
    let source = format!("{}.rsx", names.join("/"));
    let file = package.join("src").join(&source);
    let text = std::fs::read(&file)
        .map_err(|error| refuse(format!("rsx: `src/{source}` cannot be read: {error}")))?;
    let index = index(package, flavor);
    let entry = index
        .iter()
        .flat_map(|index| &index.entries)
        .find(|entry| entry.source == source && entry.hash == telar_project::content_hash(&text))
        .ok_or_else(|| {
            refuse(format!(
                "rsx: the transpiled `.rsx` of this package does not answer for `src/{source}`.\nRe-run {}.",
                crate::BUILD_ROUTES
            ))
        })?;
    let (starts, ends) = (
        entry.handles.iter().map(|handle| handle.start),
        entry.handles.iter().map(|handle| handle.end),
    );
    let file = file.to_string_lossy();
    Ok(quote! {
        ::telar::highlight::RsxSource::new(
            ::core::include_str!(#file),
            &[#(#starts..#ends),*],
        )
    })
}

#[cfg(test)]
#[path = "rsx_source.test.rs"]
mod tests;
