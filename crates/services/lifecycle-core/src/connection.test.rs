use reactive_core::reset_runtime;

use super::*;

#[test]
fn a_surface_may_be_offline_beside_an_application_that_is_not() {
    reset_runtime();
    set_connection(Connection::Online);
    let surface = ConnectionContext::new();
    surface.with_entered(|| {
        assert_eq!(use_connection(), Connection::Online);
        set_surface_connection(Some(Connection::Offline));
        assert_eq!(use_connection(), Connection::Offline);
    });
    assert_eq!(peek_connection(), Connection::Online);

    surface.with_entered(|| {
        set_surface_connection(None);
        assert_eq!(peek_connection(), Connection::Online);
    });
    set_connection(Connection::Unknown);
}

#[test]
fn only_a_system_that_says_there_is_no_network_is_offline() {
    assert!(!Connection::Offline.may_answer());
    assert!(Connection::Online.may_answer());
    assert!(Connection::Unknown.may_answer());
}
