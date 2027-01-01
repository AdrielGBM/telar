//! [`AppId`]: the name the system knows an application by.

use std::fmt;

use serde::Deserialize;

/// The id the system knows an application by, in reverse domain notation (`org.example.Notes`): the class of its windows, the name of its `.desktop` file, its macOS bundle id and its Android package.
///
/// Two or more parts joined by dots, each a letter followed by letters, digits, `_` and `-`, up to 255 characters. Android takes no `-` in the id of an APK, and macOS no `_` in that of a bundle.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct AppId(String);

const UNOWNED_DOMAIN: &str = "com.example";

impl AppId {
    /// The id spelled `text`, or an [`AppIdError`] when it is not one.
    pub fn parse(text: &str) -> Result<Self, AppIdError> {
        let is_part = |part: &str| {
            part.starts_with(|c: char| c.is_ascii_alphabetic())
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        };
        let valid = text.len() <= 255 && text.contains('.') && text.split('.').all(is_part);
        match valid {
            true => Ok(Self(text.to_owned())),
            false => Err(AppIdError(text.to_owned())),
        }
    }

    /// The id of an application that names none, under `com.example`, a domain nobody owns: `package`'s letters and digits alone, which every system takes.
    pub fn for_package(package: &str) -> Self {
        let name: String = package
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .skip_while(char::is_ascii_digit)
            .collect();
        match name.as_str() {
            "" => Self(format!("{UNOWNED_DOMAIN}.app")),
            name => Self(format!("{UNOWNED_DOMAIN}.{name}")),
        }
    }

    /// Whether it is under the domain nobody owns, as the one of an application that has yet to name its own is. What the system keeps under it is out of reach once the application names one.
    pub fn is_placeholder(&self) -> bool {
        self.0
            .strip_prefix(UNOWNED_DOMAIN)
            .is_some_and(|rest| rest.starts_with('.'))
    }

    /// The id as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AppId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for AppId {
    type Error = AppIdError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text)
    }
}

/// The text that is not an application id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppIdError(pub String);

impl fmt::Display for AppIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is not an application id: two or more parts joined by dots, each a letter followed by letters, digits, `_` or `-`, as in `org.example.Notes`",
            self.0
        )
    }
}

impl std::error::Error for AppIdError {}

#[cfg(test)]
#[path = "app_id.test.rs"]
mod tests;
