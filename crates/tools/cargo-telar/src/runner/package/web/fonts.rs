//! The faces `[[telar.fonts]]` declares, as a browser loads them: hashed files, an `@font-face` per file, and a preload per file so none waits for CSS to ask.

use std::collections::BTreeMap;
use std::path::Path;

use renderer_core::{FontWeight, css_string};
use telar_project::FontDeclaration;

use super::assets::Assets;
use super::font_weights::weights_in;
use super::media::media_type;
use super::page::{Page, PageFont};

/// Where the faces go in the output, under their own names before hashing.
const FONTS_DIR: &str = "fonts";

/// Emits each declared face as a hashed file and links it from `page`, which writes its `@font-face` rule and preload.
///
/// Two entries naming one file share it — a variable face declared once per style is one download, preloaded once. Two different files with one name are refused rather than renamed, so a name in the network panel always says which file it is.
pub(crate) fn declare_fonts(
    page: &mut Page,
    assets: &mut Assets,
    package_root: &Path,
    fonts: &[FontDeclaration],
) -> Result<(), String> {
    let mut emitted: BTreeMap<String, Emitted> = BTreeMap::new();
    for font in fonts {
        let path = font.path(package_root);
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .ok_or_else(|| format!("the font {:?} names no file", font.family))?;
        let logical = format!("{FONTS_DIR}/{file_name}");
        let (file, preload) = match emitted.get(&logical) {
            Some(file) if file.src == font.src => (file.clone(), None),
            Some(file) => {
                return Err(format!(
                    "the fonts `{}` and `{}` share the file name `{file_name}`; rename one",
                    file.src, font.src
                ));
            }
            None => {
                let bytes = std::fs::read(&path).map_err(|e| {
                    format!(
                        "could not read the font {:?} at {}: {e}",
                        font.family,
                        path.display()
                    )
                })?;
                let file = Emitted {
                    src: font.src.clone(),
                    hashed: assets.emit(&logical, &bytes)?,
                    weight: weights_in(&bytes),
                };
                emitted.insert(logical, file.clone());
                (file, Some(media_type(&path).to_string()))
            }
        };
        let weight = font
            .weight()
            .expect("checked when the manifest was read")
            .or(file.weight)
            .ok_or_else(|| {
                format!(
                    "could not read which weights the font {:?} at {} has: it is no font file, or a broken one; if a browser reads it, declare its `weight`",
                    font.family,
                    path.display()
                )
            })?;
        page.fonts.push(PageFont {
            declaration: font.clone(),
            weight,
            path: file.hashed,
            preload,
        });
    }
    Ok(())
}

/// A face file already in the output, and the weights it has when it could be read.
#[derive(Clone)]
struct Emitted {
    src: String,
    hashed: String,
    weight: Option<FontWeight>,
}

/// One `@font-face` rule, for a face that covers `weight`.
pub(crate) fn font_face(font: &FontDeclaration, weight: FontWeight, url: &str) -> String {
    let mut rule = format!(
        "@font-face {{\n  font-family: {};\n  src: url({}) format(\"{}\");\n  font-weight: {};\n  font-style: {};\n",
        css_string(&font.family),
        css_string(url),
        font.format().css_name(),
        weight.to_css(),
        font.style.as_str(),
    );
    if let Some((low, high)) = font.stretch_range() {
        rule.push_str(&format!("  font-stretch: {low}% {high}%;\n"));
    }
    rule.push_str(&format!("  font-display: {};\n", font.display.as_str()));
    if let Some(factor) = font.size_adjust {
        rule.push_str(&format!("  size-adjust: {}%;\n", round_percent(factor)));
    }
    rule.push_str("}\n");
    rule
}

fn round_percent(factor: f32) -> f32 {
    (factor * 10_000.0).round() / 100.0
}

#[cfg(test)]
#[path = "fonts.test.rs"]
mod tests;
