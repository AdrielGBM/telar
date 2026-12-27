//! Whether there is a network to ask.

use platform_core::Connection;

reactive_core::surface_scoped! {
    /// The active surface's own connection, in place of the application's while it has one.
    scoped connection: Connection = Connection::Unknown;
    context ConnectionContext;
}

/// Says whether there is a network, for every surface without a connection of its own. The runner calls this as the platform reports it, and an application that knows better may, such as one whose own server stopped answering: the last to say is the one believed.
pub fn set_connection(now: Connection) {
    connection().set(now);
}

/// Gives the active surface a connection of its own, or with `None` hands it back to the application's.
pub fn set_surface_connection(now: Option<Connection>) {
    connection().set_surface(now.as_ref());
}

/// Whether there is a network, as far as the system can say: [`Connection::Unknown`] until the platform reports it, and where it cannot. Subscribes the caller.
pub fn use_connection() -> Connection {
    connection().get()
}

/// Non-reactive [`use_connection`], for event handlers and bridges.
pub fn peek_connection() -> Connection {
    connection().peek()
}

#[cfg(test)]
#[path = "connection.test.rs"]
mod tests;
