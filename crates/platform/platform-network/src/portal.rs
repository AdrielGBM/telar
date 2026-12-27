//! The freedesktop network monitor portal over D-Bus.

use platform_core::Connection;
use zbus::blocking::Proxy;

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.NetworkMonitor";

pub fn watch_system(on_change: impl Fn(Connection) + Send + 'static) {
    std::thread::Builder::new()
        .name("telar-network".to_string())
        .spawn(move || follow(on_change))
        .ok();
}

/// Returns where there is no session bus or no portal to listen to.
fn follow(on_change: impl Fn(Connection)) -> Option<()> {
    let connection = zbus::blocking::Connection::session().ok()?;
    let monitor = Proxy::new(&connection, DESTINATION, PATH, INTERFACE).ok()?;
    // Listened to before the first question, so a change between the two is not missed.
    let changes = monitor.receive_signal("changed").ok()?;
    on_change(available(&monitor)?);
    for _ in changes {
        on_change(available(&monitor).unwrap_or(Connection::Unknown));
    }
    Some(())
}

fn available(monitor: &Proxy) -> Option<Connection> {
    let available = monitor.call::<_, _, bool>("GetAvailable", &()).ok()?;
    Some(match available {
        true => Connection::Online,
        false => Connection::Offline,
    })
}
