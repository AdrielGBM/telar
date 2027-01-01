//! Media emitters: `image` and `svg`.

use telar_parser::{Attr, Element, Value};

use crate::registry;
use telar_project::{AssetContext, AssetKind};

use super::signals::substitute_reads;
use super::{ChildEmit, ViewGen, expr_marker};

/// The shared `fit:` attribute (CSS `object-fit`) for `image`/`svg`, as a reactive `ObjectFit` closure. An absent `fit:` preserves the aspect ratio and letterboxes, matching the widget default.
fn fit_closure(attributes: &[Attr]) -> String {
    let variant = attributes
        .iter()
        .find(|a| a.key == "fit")
        .and_then(|a| registry::keyword(registry::FIT_VALUES, a.value.text().trim()))
        .unwrap_or("ObjectFit::Contain");
    format!("move || {variant}")
}

impl ViewGen<'_> {
    pub(super) fn emit_image(&mut self, el: &Element) -> ChildEmit {
        let var = self.next_variable_name(&el.tag);
        let pad = self.indent_str();

        let source_fn = self.image_source(el.attributes.iter().find(|a| a.key == "src"));
        let alt = el.attributes.iter().find(|a| a.key == "alt");
        let alt_fn = alt.map_or_else(
            || "String::new".to_string(),
            |alt| self.annotation_text(alt),
        );
        let mut refused = String::new();
        if alt.is_none() {
            refused.push_str(&format!("{pad}::core::compile_error!(\"an `image` needs `alt:`, what it shows in words, or `alt:\\\"\\\"` where it only decorates\");\n"));
        }

        let raster = el
            .attributes
            .iter()
            .find(|a| a.key == "raster")
            .and_then(|a| registry::keyword(registry::RASTER_VALUES, a.value.text().trim()))
            .map_or_else(String::new, |raster| format!(".raster(move || {raster})"));

        let fit = fit_closure(&el.attributes);

        let layout_style = self.make_layout_style("image", &el.attributes);
        let styled_by = self.styled_by_read(&el.tag, &el.attributes, &layout_style);

        // The picture's own rounding, not a parent's: clipping to a rounded box would need a container per image, which costs most in a thumbnail grid.
        let corners: Vec<&Attr> = el
            .attributes
            .iter()
            .filter(|a| a.key == "radius" || super::signals::is_corner_key(&a.key))
            .collect();
        let radius = match corners.as_slice() {
            [] => String::new(),
            corners => format!(".radius({})", self.followed_radius(corners, &el.attributes)),
        };

        let priority = self.flag(el, "priority").chained(".priority()");

        let code = format!(
            "{refused}{pad}let {var} = {{\n\
             {pad}    Image::new(\n\
             {pad}        {layout_style},\n\
             {pad}        {source_fn},\n\
             {pad}        {alt_fn},\n\
             {pad}        {fit},\n\
             {pad}    )?{styled_by}{raster}{radius}{priority}\n\
             {pad}}};"
        );

        ChildEmit::Simple { name: var, code }
    }

    /// The radius `corners` name, followed while one is worked out at run time or is of a logical corner, whose side the writing direction decides.
    fn followed_radius(&self, corners: &[&Attr], attributes: &[Attr]) -> String {
        let radius = self.radius_expr(attributes);
        let read: Vec<&str> = corners
            .iter()
            .filter(|a| !self.is_fixed_value("image", a))
            .map(|a| a.value.text())
            .collect();
        let logical = corners
            .iter()
            .any(|a| matches!(a.key.as_str(), "radius_start" | "radius_end"));
        match read.is_empty() && !logical {
            true => radius,
            false => self.owning(&read, &format!("Reactive::follow(move || {radius})")),
        }
    }

    /// Builds an `svg`: the `src` resolves either to a build-time-baked static asset (quoted `src:"path"`) or a verbatim `Arc<SvgData>` expression (dynamic). `color` is optional and, unlike `src`, is embedded directly in its closure since a `Color` is cheap to recompute per call.
    pub(super) fn emit_svg(&mut self, el: &Element) -> ChildEmit {
        let var = self.next_variable_name(&el.tag);
        let pad = self.indent_str();

        let (setup, data_fn) = self.media_src_binding(
            el.attributes.iter().find(|a| a.key == "src"),
            AssetKind::Svg,
        );

        let color_fn = self.svg_color_closure(el.attributes.iter().find(|a| a.key == "color"));
        let stroke = el.attributes.iter().find(|a| a.key == "stroke_width");
        let stroke_call = match stroke {
            Some(_) => format!(".stroke_width({})", self.svg_stroke_closure(stroke)),
            None => String::new(),
        };

        let pixels_call = self.predicate_call(el, "stroke_in_pixels");

        let fit = fit_closure(&el.attributes);

        let layout_style = self.make_layout_style("svg", &el.attributes);
        let styled_by = self.styled_by_read(&el.tag, &el.attributes, &layout_style);

        let code = format!(
            "{pad}let {var} = {{\n\
             {setup}\
             {pad}    Svg::new(\n\
             {pad}        {layout_style},\n\
             {pad}        {data_fn},\n\
             {pad}        {color_fn},\n\
             {pad}        {fit},\n\
             {pad}    )?{styled_by}{stroke_call}{pixels_call}\n\
             {pad}}};"
        );

        ChildEmit::Simple { name: var, code }
    }

    /// Resolves `color:` into a `move || Option<Color>` closure, sharing `fill`/`stroke`/`color`'s [`color_expr`](ViewGen::color_expr) resolution: a `$theme` read (`color:$theme.accent`), a `$signal` read, an inline `#hex`, a CSS keyword, and an arbitrary color expression (`color:theme().primary`, recognized by its `(`) all resolve identically — so an icon takes its ink from a theme token the same way text takes `color:`. A `$theme` read follows the theme, so a runtime theme switch recolors the glyph; the closure takes its captures by [`ViewGen::owning`], so the outer handle stays usable, mirroring `box fill:$sig`. Missing or empty `color` keeps the SVG's own colors (`None`).
    fn svg_color_closure(&self, color_attr: Option<&Attr>) -> String {
        let Some(a) = color_attr else {
            return "|| None".to_string();
        };
        let v = a.value.text().trim();
        if v.is_empty() {
            return "|| None".to_string();
        }
        let color = self.color_expr(a.value.text(), Some(a.value_start));
        let read = match crate::style::color_may_be_absent(v) {
            true => crate::style::declared_option(color),
            false => format!("Some({color})"),
        };
        self.owning(&[v], &format!("move || {read}"))
    }

    /// `stroke:` on an `svg`, overriding the stroke width the document declares. A theme that draws its icons at one weight sets it here rather than editing every asset, which is why the override exists on `Svg` at all — it was simply unreachable from `[view]`.
    fn svg_stroke_closure(&self, stroke_attr: Option<&Attr>) -> String {
        let Some(a) = stroke_attr else {
            return "|| None".to_string();
        };
        let v = a.value.text().trim();
        if v.is_empty() {
            return "|| None".to_string();
        }
        let width =
            crate::style::format_number(v, self.theme_access).unwrap_or_else(|_| "1.0".to_string());
        let read = crate::style::declared_option(width);
        self.owning(&[v], &format!("move || {read}"))
    }

    /// Resolves a media widget's `src` attribute into `(setup, data_fn)` fragments that slot into its construction block.
    ///
    /// - Quoted, non-empty `src:"path"` is a static asset the CLI baked: `data_fn` clones the `Arc` the artifact's `static` holds, and `setup` is empty — the payload lives once per crate in the generated module, not once per use site as it did when the macro baked it.
    /// - Non-quoted `src:$signal` (or any expression referencing a `$signal`) is a *reactive* handle: `data_fn` re-reads it on every `view()` so the glyph/image swaps when the bound state changes — the path adaptive icons need (a battery/wifi glyph that tracks its level). The closure takes its captures by [`ViewGen::owning`], so the outer handle stays usable, mirroring `svg color:$sig` / `box fill:$sig`.
    /// - Non-quoted, `$`-free `src:expr` is an `Arc<Data>` handle worked out through `Reactive::follow`: held as it is when working it out read no state, and worked out again when what it read changes otherwise, so `src:icon_for(level)` follows `level` as `src:$icon` does. The verbatim span marker is preserved so the analyzer can resolve/rename the symbol inside `expr`.
    /// - Missing, empty, or written in a form that cannot name an asset (a bare flag, a `t"…"` key) falls back to an undefined placeholder identifier, so rustc's "cannot find value" error lands on this `.rsx` line via the source map.
    fn media_src_binding(&self, src_attr: Option<&Attr>, kind: AssetKind) -> (String, String) {
        let pad = self.indent_str();
        match src_attr.map(|a| (a, &a.value)) {
            Some((_, Value::Quoted(path))) if !path.as_str().trim().is_empty() => (
                String::new(),
                self.static_asset_data_fn(path.as_str().trim(), kind),
            ),
            Some((a, Value::Expr(expr) | Value::Directive(expr))) if !expr.trim().is_empty() => {
                let v = expr.trim();
                if v.contains('$') {
                    let (written, _) = super::unparenthesized(a);
                    let read = substitute_reads(written, self.theme_access);
                    let data_fn = self.owning(&[v], &format!("move || {read}"));
                    return (String::new(), data_fn);
                }
                let lead = expr.len() - expr.trim_start().len();
                let src = format!("{}{v}", expr_marker(a.value_start + lead, v.len()));
                let read = self.owning(&[v], &format!("move || {src}.clone()"));
                (
                    format!("{pad}    let __src = Reactive::follow({read});\n"),
                    "move || __src.get()".to_string(),
                )
            }
            _ => (
                format!("{pad}    let __src = {}.clone();\n", kind.placeholder()),
                "move || __src.clone()".to_string(),
            ),
        }
    }

    /// `src:` on an `image` as the closure it reads where its picture stands through: a baked path or a decoded picture is [`ImageSource::Ready`], and an expression yields anything that converts into an `ImageSource`, re-read when what it reads changes, since the image reads it inside the list that shows it.
    fn image_source(&self, src_attr: Option<&Attr>) -> String {
        match src_attr.map(|a| (a, &a.value)) {
            Some((_, Value::Quoted(path))) if !path.as_str().trim().is_empty() => format!(
                "move || ImageSource::Ready({})",
                self.static_asset(path.as_str().trim(), AssetKind::Image)
            ),
            Some((a, Value::Expr(expr) | Value::Directive(expr))) if !expr.trim().is_empty() => {
                let v = expr.trim();
                let read = match v.contains('$') {
                    true => substitute_reads(v, self.theme_access),
                    false => {
                        let lead = expr.len() - expr.trim_start().len();
                        format!("{}{v}", expr_marker(a.value_start + lead, v.len()))
                    }
                };
                self.owning(&[v], &format!("move || ImageSource::from({read}.clone())"))
            }
            _ => format!(
                "move || ImageSource::Ready({}.clone())",
                AssetKind::Image.placeholder()
            ),
        }
    }

    /// The `data_fn` for a static `src:"rel"`: what the `static` the baked artifact declares for it holds, read with `get`. Nothing is read or decoded here — an asset the artifact cannot answer for becomes a `compile_error!` naming the command that bakes it, and that call's `!`-typed result unifies with the widget's `Fn() -> Arc<Data>` bound, so no secondary type errors leak from it.
    fn static_asset_data_fn(&self, rel: &str, kind: AssetKind) -> String {
        format!("move || {}", self.static_asset(rel, kind))
    }

    /// What the `static` the baked artifact declares for `rel` holds, read with `get`, or the `compile_error!` naming the command that bakes it, whose `!` type takes the place of the asset's.
    fn static_asset(&self, rel: &str, kind: AssetKind) -> String {
        let resolved = match self.assets {
            Some(assets) => assets.resolve(kind, rel),
            None => Err(AssetContext::detached_message(kind, rel)),
        };
        match resolved {
            Ok(path) => format!("{path}.get()"),
            Err(msg) => format!("compile_error!({msg:?})"),
        }
    }
}
