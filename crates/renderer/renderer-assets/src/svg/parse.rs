use super::SvgError;

const MAX_EMBEDDED_IMAGE_BYTES: usize = 8 * 1024 * 1024;

pub(crate) fn parse(svg: &str) -> Result<usvg::Tree, SvgError> {
    usvg::Tree::from_str(svg, &usvg::Options::default(), resolvers())
        .map_err(|e| SvgError(e.to_string()))
}

// SVG comes from untrusted sources, and usvg's default string resolver would read any href that names a local file.
fn resolvers() -> &'static usvg::Resolvers<'static> {
    static RESOLVERS: std::sync::OnceLock<usvg::Resolvers<'static>> = std::sync::OnceLock::new();
    RESOLVERS.get_or_init(|| {
        let default_data = usvg::ImageHrefResolver::default_data_resolver();
        let mut resolvers = usvg::Resolvers::default();
        resolvers.image_href.resolve_data = Box::new(move |mime, data, options, resolvers| {
            if data.len() > MAX_EMBEDDED_IMAGE_BYTES {
                None
            } else {
                default_data(mime, data, options, resolvers)
            }
        });
        resolvers.image_href.resolve_string = Box::new(|_, _, _| None);
        resolvers
    })
}

#[cfg(test)]
#[path = "parse.test.rs"]
mod tests;
