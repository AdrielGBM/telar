//! Runtime decoders and transports for Telar assets.
//!
//! `telar` owns the seam — [`AssetTransport`], [`AssetDecoder`] and the store of bytes between them — and ships no transport and no decoder, so the facade an application compiles has no opinion about which formats exist or where bytes come from. This crate is where those opinions live: a decoder per format, a transport per source, each behind its own feature, and none of them reachable unless asked for.
//!
//! Nothing here is privileged. An application that wants a format this crate does not carry, or bytes from a pack file, implements the same traits against the same seam.
//!
//! **Keep this crate on the same version as `telar`.** It reaches every kernel type through `telar`, as every plugin does, so a mismatch resolves two copies of the kernel and the `Arc<SvgData>` a decoder here produces stops being the type the widget over there accepts — a type error naming one struct twice. It is the same lockstep `telar` and `telar-macros` already have, and for the same reason.
//!
//! Every type a decoder here hands back is re-exported from this crate too — `SvgData`, `ImageData`, `Catalog` — so two dependencies, `telar` and this one, are all an application needs to write down what it holds.
//!
//! Be clear about what the split does and does not buy. It costs the same to compile: `telar-dynamic/svg-text` turns on `telar/dynamic-svg-text` and links nothing beyond it. What it buys is that `telar` carries no decoder, no client and none of the per-format knobs most applications never touch, and that a third-party decoder arrives through the same door as ours.
//!
//! ```ignore
//! use std::{rc::Rc, sync::Arc};
//! use telar::AssetLoader;
//! use telar::remote::DiskCache; // with `telar`'s `remote-storage`
//! use telar_dynamic::{HttpTransport, SvgDecoder};
//!
//! let icons = AssetLoader::new(
//!     Rc::new(HttpTransport::new("https://api.iconify.design/{name}.svg")),
//!     Some(Rc::new(DiskCache::new(
//!         telar::paths::cache().unwrap_or_else(std::env::temp_dir).join("icons"),
//!     ))),
//!     Arc::new(SvgDecoder),
//! );
//! // In a view: `Loading` until it lands, then the parsed SVG, re-rendering whoever read it.
//! match icons.get("mdi/home") { /* .. */ }
//! ```
//!
//! # Feature flags
#![cfg_attr(
    feature = "document-features",
    doc = document_features::document_features!()
)]
#![warn(rustdoc::broken_intra_doc_links)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_auto_cfg))]

#[cfg(feature = "catalog")]
mod catalog;
#[cfg(feature = "dir")]
mod dir;
#[cfg(feature = "font")]
mod font;
#[cfg(feature = "http")]
mod http;
#[cfg(feature = "image")]
mod image;
#[cfg(feature = "svg")]
mod svg;

#[cfg(feature = "catalog")]
pub use catalog::CatalogDecoder;
#[cfg(feature = "dir")]
pub use dir::DirTransport;
#[cfg(feature = "font")]
pub use font::FontDecoder;
#[cfg(feature = "http")]
pub use http::HttpTransport;
#[cfg(feature = "image")]
pub use image::{ImageDecoder, ThumbnailDecoder};
#[cfg(feature = "svg")]
pub use svg::SvgDecoder;

pub use telar::{AssetDecoder, AssetError, AssetKey, AssetTransport};

// What the decoders above hand back, re-exported so an application that names this crate and `telar` can write down what it holds.
#[cfg(feature = "image")]
pub use telar::ImageData;
#[cfg(feature = "svg")]
pub use telar::SvgData;
#[cfg(feature = "catalog")]
pub use telar::i18n::Catalog;

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
