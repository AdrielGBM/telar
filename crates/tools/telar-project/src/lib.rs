//! What a Telar project *is*, for everything that has to read one without compiling any `.rsx`.
//!
//! Where the sources are and where their output goes; the naming convention the generated code follows; the baked asset and catalog artifacts, and the index describing what a transpile left behind. None of it parses markup, and all of it is what a build needs once `cargo telar transpile` has already run.
//!
//! Split out of `telar-transpiler` because every application compiled this: `telar` depends on `telar-macros`, which reads these — the walk over `src/`, the output paths, the handshakes that say whether an artifact still answers — and got a fifteen-thousand-line transpiler in the build graph to do it. The transpiler proper now depends on this crate, and nothing that only places output depends on the transpiler.

#![warn(missing_docs)]
#![warn(rustdoc::broken_intra_doc_links)]

mod assets;
mod build;
pub mod call_keys;
mod cargo_manifest;
mod catalog;
mod declared;
mod dependencies;
mod discovery;
mod fonts;
mod former_props;
mod former_tags;
mod handshake;
mod icons;
mod library;
mod manifest;
pub mod naming;
mod orphan_tests;
mod page;
mod paths;
mod prelude;
mod prerender;
mod previews;
#[cfg(feature = "props")]
pub mod props;
pub mod protocol;
mod relative;
mod rust_source;
mod rust_views;
#[cfg(test)]
mod test_support;
pub mod text;
mod theme;
pub mod theme_tokens;
mod vocabulary;
mod web;

pub use assets::{
    ASSET_ARTIFACT_FORMAT, ASSETS_INDEX_FILENAME, ASSETS_MODULE, ASSETS_SOURCE_FILENAME,
    AssetContext, AssetEntry, AssetIndex, AssetKind, BakedAsset, BakedId, ComponentAsset,
    GeneratedAssets, IdBaking, IdProp, UnknownAssetKind, UnusableAssets, baked_init_expr,
    check_asset_index, content_hash, generate_assets, read_index, static_name_for_path,
    write_generated,
};
pub use build::{
    BUILD_ARTIFACT_FORMAT, BuildEntry, BuildFailure, BuildFlavor, BuildIndex, BuildRequest,
    FailedSource, Refusal, StaleBuild, check_build_index, clear_build_failure, generated_dir,
    read_build_failure, read_build_index, refused_count, write_build_failure, write_build_index,
};
pub use cargo_manifest::{CargoManifest, TargetKind};
pub use catalog::{
    CATALOG_ARTIFACT_FORMAT, CATALOG_INDEX_FILENAME, CATALOG_SOURCE_FILENAME, CatalogContext,
    CatalogEntry, CatalogIndex, CatalogSourceFile, I18N_CATALOG_PATH, I18N_MODULE,
    check_catalog_index,
};
pub use declared::{DeclaredEntry, EntryProblem};
pub use dependencies::{DEVTOOLS_PACKAGE, WORKSHOP_PACKAGE, declares_tooling_dependency};
pub use discovery::{
    MODULE_CHILDREN_FILENAME, MODULE_ROOT_FILENAME, MODULE_TREE_DIR, ModuleTree, ModuleVisibility,
    SITE_DIR, assets_root, collect_files_by_ext, component_name, find_rsx_files,
    find_rsx_files_in_tree, invokes_placement_macro, is_generated_output, is_module_root,
    is_preview_file, module_name, placement_sites, prune_stale_generated, prune_stale_sites,
    relative_output_path, rsx_module_name_problems, site_include_path, source_for_generated,
    stray_placement_files,
};
pub use handshake::{
    ArtifactFormats, ArtifactWriter, ForeignTelar, ResolvedTelar, Tool, Unusable, write_index,
};
pub use platform_core::AppId;

pub use fonts::{
    FontDeclaration, FontDisplay, FontFormat, FontStyleDeclaration, WeightDeclaration,
};
pub use former_props::refuses_a_former_prop;
pub use former_tags::{FormerTag, ResolvedCrates};
pub use icons::{
    ICONS_NOTICE_FILENAME, IconLicensesSection, IconMode, IconsSection, UnlistedLicense,
    icon_id_message, icon_notice_file,
};
pub use library::{
    ICONS_LIBRARY_RECORD_FILENAME, library_files, library_include, library_include_covers,
};
pub use manifest::{
    CatalogDir, DeadLinks, DevSection, I18nSection, MANIFEST_FILENAME, ManifestError,
    PrerenderSection, TelarManifest, TelarSection, WebSection, WindowSection,
};
pub use orphan_tests::orphan_test_warnings;
pub use page::{
    ASSETS_META_NAME, FONT_FAMILY_ATTRIBUTE, FONT_STYLE_ATTRIBUTE, FONT_WEIGHT_ATTRIBUTE,
    HOST_ELEMENT_ID, PageRenderer, RENDERER_SETTING,
};
pub use paths::{
    ResolvedFeatures, cargo_metadata, find_ancestor_dir, find_package_root, find_target_dir,
    find_telar_root, find_workspace_root, is_copied_by_cargo, workspace_member_dirs,
    write_if_changed_atomic,
};
pub use prelude::{
    PreludeDeclaration, PreludeEntry, PreludeProblem, is_plain_identifier, prelude_declarations,
    prelude_problems, resolve_prelude,
};
pub use prerender::{
    AnchorLink, DEFAULT_SURFACE, PRERENDER_ENV, PageLink, PageLocation, PageRequest, Preferences,
    PrerenderRequest, PrerenderState, PrerenderedPage, STATE_ELEMENT_ID, STATE_VERSION, Surface,
    is_contained_segment,
};
pub use previews::{
    MATRIX_GLOBAL_AXES, MatrixAxes, MatrixAxis, MatrixDirection, MatrixValue, PreviewsInclude,
    PreviewsIncludeDeclaration, PreviewsIncludeProblem, PreviewsSection, SnapshotSettings,
    Viewport, is_preview_name, preview_hosts, previews_include_declarations,
    previews_include_problems,
};
pub use relative::{NotUtf8Path, relative_slashed, utf8_components};
pub use rust_views::{Logic, RustView, RustViews, ViewsSection, rust_views};
pub use theme::{normalize_theme_path, theme_type_in_config};
pub use vocabulary::{VOCABULARY, VocabularyAxis, vocabulary_axis, vocabulary_axis_of};
pub use web::{OgImage, SchemeColors, ThemeColor, WebHost, is_absolute_url};
