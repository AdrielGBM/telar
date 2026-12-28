//! What the parameters of a route are refused for by the types of their fields, checked by compile-fail doctests; the rest is checked where the derives are.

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
/// ```
pub struct ParamsCompile;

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
