//! RSX transpiler: converts a parsed [`RsxDocument`](telar_parser::RsxDocument) AST into compilable Rust source code that depends on `telar::*`.
//!
//! **Producing** the Rust is all this does. **Placing** it — the walk over `src/`, the output paths, the build/asset/catalog artifacts and the handshakes that decide whether one still answers — is `telar-project`, which is what every application's build actually needs, kept apart so it does not drag a code generator in behind it.

#![warn(rustdoc::broken_intra_doc_links)]
#![warn(missing_docs)]

#[cfg(feature = "transpile")]
mod codegen;
#[cfg(feature = "transpile")]
mod declaration;
#[cfg(feature = "transpile")]
mod edges;
#[cfg(feature = "transpile")]
mod error;
#[cfg(feature = "transpile")]
pub mod format;
#[cfg(feature = "transpile")]
mod gradient;
#[cfg(feature = "transpile")]
pub mod handles;
#[cfg(feature = "transpile")]
pub mod language;
#[cfg(feature = "transpile")]
mod lexer;
#[cfg(feature = "transpile")]
mod logic;
#[cfg(feature = "transpile")]
mod package;
#[cfg(feature = "transpile")]
mod preview;
#[cfg(feature = "transpile")]
pub mod preview_header;
#[cfg(feature = "transpile")]
mod reading_advice;
#[cfg(feature = "transpile")]
mod registry;
#[cfg(feature = "transpile")]
mod rust;
#[cfg(feature = "transpile")]
mod source_map;
#[cfg(feature = "transpile")]
mod split;
#[cfg(feature = "transpile")]
mod style;
#[cfg(feature = "transpile")]
mod style_import;
#[cfg(feature = "transpile")]
mod tag_errors;
#[cfg(all(test, feature = "transpile"))]
mod test_support;
mod theme;
#[cfg(feature = "transpile")]
mod theme_access;
#[cfg(feature = "transpile")]
mod transition;
#[cfg(feature = "transpile")]
mod view;

#[cfg(feature = "transpile")]
pub use codegen::{TranspiledSource, transpile_module_root, transpile_source};
#[cfg(feature = "transpile")]
pub use declaration::{FieldDeclaration, StructBody, StructDeclaration, struct_declaration};
#[cfg(feature = "transpile")]
pub use error::TranspileError;
#[cfg(feature = "transpile")]
pub use logic::{BoundName, HeadCall, LetStatement, let_statements, logic_bindings, view_let};
#[cfg(feature = "transpile")]
pub use package::{
    GeneratedFile, PackageError, PackageErrors, PackageOptions, build_index, transpile_buffer,
    transpile_package, write_package,
};
#[cfg(feature = "transpile")]
pub use preview::PreviewOption;
#[cfg(feature = "transpile")]
pub use reading_advice::reading_advice;
#[cfg(feature = "transpile")]
pub use registry::{
    AttrSpec, ROLE_VALUES, SLOT_ATTR, STATE_STYLE_KEYS, StateRead, TAG_PLACEHOLDER, ValueKind,
    attr_doc, attr_spec, builtin_tag_doc, builtin_tags, color_attr_keys, color_keywords,
    component_call_attrs, component_instance_attrs, is_builtin_tag, is_layout_attr,
    keyword_color_rgba, role_values, role_variant, tag_attr_keys, tag_attr_specs, value_kind,
};
#[cfg(feature = "transpile")]
pub use rust::{arm_bindings, condition_bindings, condition_value};
#[cfg(feature = "transpile")]
pub use source_map::{ExprSpan, RsxSpan, SourceMap, nth_line};
#[cfg(feature = "transpile")]
pub use style_import::{ImportError, ImportedClass, ResolvedImports, resolve_style_imports};
#[cfg(feature = "transpile")]
pub use tag_errors::{
    GeneratedSite, attribute_columns, generated_site, tag_columns, tag_error_message,
};
pub use theme::resolve_theme_type;

#[cfg(all(test, feature = "transpile"))]
#[path = "lib.test.rs"]
mod tests;

#[cfg(all(test, feature = "transpile"))]
#[path = "suggestions.test.rs"]
mod suggestion_tests;
