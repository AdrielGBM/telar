//! How long a host keeps a page it built.

/// What a page's identity and lifetime are tied to, set on a [`nav_host`](crate::nav_host) or a [`tab_host`](crate::tab_host) with `policy`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, telar::PreviewArg)]
pub enum PagePolicy {
    /// Identity is the **route**: one page per route for the life of the host. Revisiting reuses that subtree and everything in it — scroll position, form state, in-flight work — at the cost of never releasing a screen the user left, and of a route that appears twice on the stack sharing one page between both positions. Right for a small fixed set of destinations, wrong for an unbounded stack.
    #[default]
    KeepAlive,
    /// Identity is the **stack entry**: pushing builds a page, popping releases it, and the same route pushed at two depths gets two independent pages — the semantics of a native page stack, which pushes instances rather than routes. Going back still finds the screen you left as you left it, because its entry never went away. Releasing the page drops its widgets, and with them their signals and effects, which is the framework's only cascading teardown.
    Transient,
}
