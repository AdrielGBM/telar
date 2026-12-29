//! A server of the guide's own, kept in memory: it answers after a while, and goes silent or refuses when it is told to.

use std::time::Duration;

use telar::remote::{Failure, Retry};
use telar::wait;

/// How long it takes to answer.
pub const ANSWERS_AFTER: Duration = Duration::from_millis(600);

const ROWS_A_PAGE: usize = 3;

const CITIES: [&str; 8] = [
    "Antofagasta",
    "Buenos Aires",
    "Cusco",
    "Durango",
    "Esquel",
    "Fortaleza",
    "Guayaquil",
    "Humahuaca",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerError {
    /// It did not answer, and may later.
    Unreachable,
    /// It said no, and will again.
    Refused,
}

impl Failure for ServerError {
    fn retry(&self) -> Retry {
        match self {
            Self::Unreachable => Retry::Backoff,
            Self::Refused => Retry::Never,
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct CityPage {
    pub names: Vec<&'static str>,
    pub is_last: bool,
}

struct Server {
    items: Vec<String>,
    visits: u32,
    is_down: bool,
    refuses: Option<String>,
}

impl Default for Server {
    fn default() -> Self {
        Self {
            items: vec!["Milk".to_owned(), "Rice".to_owned()],
            visits: 0,
            is_down: false,
            refuses: None,
        }
    }
}

telar::dropless_thread_local! {
    static SERVER: released Option<Server> = const { None };
}

fn with<R>(run: impl FnOnce(&mut Server) -> R) -> R {
    SERVER.with(|server| run(server.borrow_mut().get_or_insert_default()))
}

/// Has it start over, for a preview that depends on what it holds.
pub fn restart() {
    SERVER.with(|server| server.borrow_mut().take());
}

pub fn set_down(is_down: bool) {
    with(|server| server.is_down = is_down);
}

/// Has it say no to an item called `name`, or to none.
pub fn refuse(name: Option<&str>) {
    with(|server| server.refuses = name.map(str::to_owned));
}

async fn answer<T>(
    with_what: impl FnOnce(&mut Server) -> Result<T, ServerError>,
) -> Result<T, ServerError> {
    wait(ANSWERS_AFTER).await;
    with(|server| match server.is_down {
        true => Err(ServerError::Unreachable),
        false => with_what(server),
    })
}

/// How many times it was asked, this one included.
pub async fn visits() -> Result<u32, ServerError> {
    answer(|server| {
        server.visits += 1;
        Ok(server.visits)
    })
    .await
}

pub async fn items() -> Result<Vec<String>, ServerError> {
    answer(|server| Ok(server.items.clone())).await
}

pub async fn add_item(name: String) -> Result<(), ServerError> {
    answer(|server| {
        if server.refuses.as_ref() == Some(&name) {
            return Err(ServerError::Refused);
        }
        server.items.push(name);
        Ok(())
    })
    .await
}

pub async fn country_of(person: &'static str) -> Result<&'static str, ServerError> {
    answer(|_| {
        Ok(match person {
            "Ana" => "Chile",
            _ => "Peru",
        })
    })
    .await
}

pub async fn holidays(country: &'static str) -> Result<Vec<&'static str>, ServerError> {
    answer(|_| {
        Ok(match country {
            "Chile" => vec!["21 May", "18 September"],
            _ => vec!["24 June", "28 July"],
        })
    })
    .await
}

pub async fn cities(page: usize) -> Result<CityPage, ServerError> {
    answer(|_| {
        let from = (page - 1) * ROWS_A_PAGE;
        let names = CITIES.iter().skip(from).take(ROWS_A_PAGE);
        Ok(CityPage {
            names: names.copied().collect(),
            is_last: from + ROWS_A_PAGE >= CITIES.len(),
        })
    })
    .await
}
