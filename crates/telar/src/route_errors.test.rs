//! What a route type is refused for by the types of its fields, checked by compile-fail doctests; what its patterns are refused for is checked where the derives are.

/// The same declaration with nothing wrong in it, which also proves the paths the blocks below use resolve.
///
/// ```
/// #[derive(Clone, Copy, Debug, Default, PartialEq, telar::RouteValue)]
/// enum Sort {
///     #[default]
///     Newest,
/// }
///
/// #[derive(Clone, Debug, Default, PartialEq, telar::RouteParams)]
/// struct Filters {
///     sort: Option<Sort>,
/// }
///
/// #[derive(Clone, Debug, PartialEq, telar::Route)]
/// enum Shop {
///     #[route("/products/:id")]
///     Product { id: u32, #[params] filters: Filters },
///     #[not_found]
///     Missing(telar::Location),
/// }
/// ```
pub struct ARouteTypeCompiles;

/// ```compile_fail,E0277
/// #[derive(Clone, PartialEq, telar::RouteParams)]
/// struct Filters {
///     page: u32,
/// }
/// ```
pub struct ParamsNeedADefault;

/// ```compile_fail,E0277
/// #[derive(Clone, Default, telar::RouteParams)]
/// struct Filters {
///     page: u32,
/// }
/// ```
pub struct ParamsAreCompared;

/// ```compile_fail,E0277
/// #[derive(Clone, Default, PartialEq)]
/// struct Range(u32, u32);
///
/// #[derive(Clone, Default, PartialEq, telar::RouteParams)]
/// struct Filters {
///     price: Range,
/// }
/// ```
pub struct AParameterIsAValue;

/// ```compile_fail,E0277
/// #[derive(Clone)]
/// struct Id(u32);
///
/// #[derive(Clone, telar::Route)]
/// enum Shop {
///     #[route("/products/:id")]
///     Product { id: Id },
/// }
/// ```
pub struct ASegmentIsAValue;

/// ```compile_fail,E0308
/// #[derive(Clone, telar::Route)]
/// enum Shop {
///     #[not_found]
///     Missing(String),
/// }
/// ```
pub struct TheUnknownAddressIsALocation;
