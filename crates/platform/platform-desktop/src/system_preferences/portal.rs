//! The freedesktop settings portal over D-Bus: one read of the appearance namespace and of GNOME's, which carry the text scale, the clock and the first day of the week, and a watch for their change signal.

use std::collections::HashMap;

use platform_core::SystemPreferences;
use zbus::zvariant::{OwnedValue, Value};

use super::appearance::AppearanceSetting;

/// The namespace of the color scheme, contrast and motion keys.
const APPEARANCE_NAMESPACE: &str = "org.freedesktop.appearance";

/// The namespace GNOME's portal publishes its interface settings under, the text scale and the clock among them; another desktop's portal may leave it out.
const INTERFACE_NAMESPACE: &str = "org.gnome.desktop.interface";

/// The key of the text scale in [`INTERFACE_NAMESPACE`].
const TEXT_SCALING_FACTOR: &str = "text-scaling-factor";

/// The key of the hours GNOME's clock counts in [`INTERFACE_NAMESPACE`].
const CLOCK_FORMAT: &str = "clock-format";

/// The namespace GNOME's portal publishes its calendar settings under.
const CALENDAR_NAMESPACE: &str = "org.gnome.desktop.calendar";

/// The key of the first day of the week in [`CALENDAR_NAMESPACE`].
const WEEK_START_DAY: &str = "week-start-day";

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.Settings";

/// The keys the portal answers, with every field unknown where there is no session bus, no portal, or a portal too old to carry that key, and text at its designed size where the portal publishes no text scale. Blocking.
pub fn read() -> SystemPreferences {
    read_all().unwrap_or_default()
}

fn read_all() -> Option<SystemPreferences> {
    let connection = zbus::blocking::Connection::session().ok()?;
    let reply = connection
        .call_method(
            Some(DESTINATION),
            PATH,
            Some(INTERFACE),
            "ReadAll",
            &(vec![
                APPEARANCE_NAMESPACE,
                INTERFACE_NAMESPACE,
                CALENDAR_NAMESPACE,
            ],),
        )
        .ok()?;
    let namespaces: HashMap<String, HashMap<String, OwnedValue>> =
        reply.body().deserialize().ok()?;
    let desktop = Desktop::running();
    let mut preferences = SystemPreferences::default();
    for (namespace, settings) in &namespaces {
        for (key, value) in settings {
            if let Some(setting) = setting_of(desktop, namespace, key, value) {
                setting.apply(&mut preferences);
            }
        }
    }
    Some(preferences)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Desktop {
    Gnome,
    Other,
}

impl Desktop {
    fn running() -> Self {
        Self::named(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default())
    }

    fn named(desktops: &str) -> Self {
        match desktops.split(':').any(|name| name == "GNOME") {
            true => Self::Gnome,
            false => Self::Other,
        }
    }
}

/// What `key` says in `namespace`, or `None` for one the preferences do not carry.
fn setting_of(
    desktop: Desktop,
    namespace: &str,
    key: &str,
    value: &Value,
) -> Option<AppearanceSetting> {
    match (namespace, key) {
        (APPEARANCE_NAMESPACE, _) => AppearanceSetting::parse(key, as_u32(value)?),
        (INTERFACE_NAMESPACE, TEXT_SCALING_FACTOR) => {
            Some(AppearanceSetting::text_scaling_factor(as_f64(value)?))
        }
        // Under another desktop the key holds the default of a schema nobody was shown, whatever clock that desktop shows.
        (INTERFACE_NAMESPACE, CLOCK_FORMAT) if desktop == Desktop::Gnome => {
            Some(AppearanceSetting::clock_format(as_text(value)?))
        }
        (CALENDAR_NAMESPACE, WEEK_START_DAY) => {
            Some(AppearanceSetting::week_start_day(as_text(value)?))
        }
        _ => None,
    }
}

/// Calls `on_change` from a background thread for every key the portal reports changed. The thread lives for the process, and gives up quietly where there is no session bus to listen on.
pub fn spawn_watch(on_change: impl Fn(AppearanceSetting) + Send + 'static) {
    std::thread::Builder::new()
        .name("telar-system-preferences".to_string())
        .spawn(move || {
            let Ok(connection) = zbus::blocking::Connection::session() else {
                return;
            };
            let Ok(proxy) = zbus::blocking::Proxy::new(&connection, DESTINATION, PATH, INTERFACE)
            else {
                return;
            };
            let Ok(signals) = proxy.receive_signal("SettingChanged") else {
                return;
            };
            let desktop = Desktop::running();
            for message in signals {
                let Ok((namespace, key, value)) =
                    message.body().deserialize::<(String, String, OwnedValue)>()
                else {
                    continue;
                };
                if let Some(setting) = setting_of(desktop, &namespace, &key, &value) {
                    on_change(setting);
                }
            }
        })
        .ok();
}

// Older portals answer `Read` with the value wrapped in a second variant, and a few send signed integers, so both are accepted.
fn as_u32(value: &Value) -> Option<u32> {
    match value {
        Value::U32(n) => Some(*n),
        Value::U8(n) => Some(u32::from(*n)),
        Value::I32(n) => u32::try_from(*n).ok(),
        Value::Value(inner) => as_u32(inner),
        _ => None,
    }
}

fn as_f64(value: &Value) -> Option<f64> {
    match value {
        Value::F64(n) => Some(*n),
        Value::Value(inner) => as_f64(inner),
        _ => None,
    }
}

fn as_text<'a>(value: &'a Value) -> Option<&'a str> {
    match value {
        Value::Str(text) => Some(text.as_str()),
        Value::Value(inner) => as_text(inner),
        _ => None,
    }
}

#[cfg(test)]
#[path = "portal.test.rs"]
mod tests;
