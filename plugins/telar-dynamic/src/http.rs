//! Fetching asset bytes over HTTP, natively and in the browser.
//!
//! One feature (`http`) and two bodies: `ureq` off the web, `fetch` on it. Which client a target uses is not a choice an application should have to make, so it is not one it is offered — what differs between them is only how the request is issued and how waiting works.

use std::time::Duration;

use telar::remote::LocalFuture;
use telar::{AssetError, AssetKey, AssetTransport};
use web_time::{SystemTime, UNIX_EPOCH};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(15);
const DEFAULT_MAX_BODY_BYTES: u64 = 10 * 1024 * 1024;

/// An [`AssetTransport`] that resolves each id against a URL template.
///
/// `url_template` is the endpoint with `{name}` standing in for the id — `"https://api.iconify.design/{name}.svg"` resolves the id `"mdi/home"` to `https://api.iconify.design/mdi/home.svg`. What an id *means* stays with the application: a set-qualified icon name, a default set, a theme prefix are all decisions this cannot make for it, and all of them come out as the id it is handed.
///
/// It asks once. A failure that may pass, a request with no answer or a 408, 429 or 5xx, is asked for again by the loader, when the server's `Retry-After` says if it sent one; any other status is final. A request nobody waits for any more is given up on: at once in a browser, and elsewhere before the next piece of its body.
///
/// ```ignore
/// let transport = HttpTransport::new("https://api.iconify.design/{name}.svg")
///     .with_timeout(Duration::from_secs(5));
/// let icons = AssetLoader::new(Rc::new(transport), None, Arc::new(SvgDecoder));
/// ```
pub struct HttpTransport {
    url_template: String,
    #[cfg(target_arch = "wasm32")]
    timeout: Duration,
    max_body_bytes: u64,
    #[cfg(not(target_arch = "wasm32"))]
    agent: ureq::Agent,
}

impl HttpTransport {
    /// A transport that fetches from `url_template`. Give the loader a store beside it unless every run should ask for everything again.
    pub fn new(url_template: impl Into<String>) -> Self {
        Self {
            url_template: url_template.into(),
            #[cfg(target_arch = "wasm32")]
            timeout: DEFAULT_TIMEOUT,
            max_body_bytes: DEFAULT_MAX_BODY_BYTES,
            #[cfg(not(target_arch = "wasm32"))]
            agent: agent(DEFAULT_TIMEOUT),
        }
    }

    /// How long one request may take before it counts as a failure. Defaults to 15s.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        #[cfg(target_arch = "wasm32")]
        {
            self.timeout = timeout;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.agent = agent(timeout);
        }
        self
    }

    /// The largest response body accepted, 10 MiB by default. A body over it is a failure on every target: a browser hands the body over whole, so there it is read before it is refused unless its `Content-Length` says so.
    pub fn with_max_body_size(mut self, bytes: u64) -> Self {
        self.max_body_bytes = bytes;
        self
    }

    fn url_for(&self, id: &str) -> Result<String, AssetError> {
        Ok(self.url_template.replace("{name}", &encode_id(id)?))
    }
}

/// Mirrors `DirTransport`'s containment rules for a URL: `.` and `..` segments are refused, and every byte outside the unreserved set is escaped, so `?`, `#`, `%` and `\` can never change which path or query the request addresses. The `/` between segments is kept.
fn encode_id(id: &str) -> Result<String, AssetError> {
    let mut encoded = String::with_capacity(id.len());
    for (index, segment) in id.split('/').enumerate() {
        if segment == "." || segment == ".." {
            return Err(AssetError::permanent(format!(
                "asset id `{id}` is not a path inside the endpoint"
            )));
        }
        if index > 0 {
            encoded.push('/');
        }
        for byte in segment.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                    encoded.push(byte as char)
                }
                _ => encoded.push_str(&format!("%{byte:02X}")),
            }
        }
    }
    Ok(encoded)
}

fn too_large(url: &str, limit: u64) -> AssetError {
    AssetError::permanent(format!("{url}: response body exceeds {limit} bytes"))
}

/// A server that is busy or broken may answer later, when `retry_after` says if it does; any other status answers the same way every time.
fn status_error(url: &str, status: u16, retry_after: Option<Duration>) -> AssetError {
    let message = format!("{url}: HTTP {status}");
    if status < 500 && !matches!(status, 408 | 429) {
        return AssetError::permanent(message);
    }
    match retry_after {
        Some(time) => AssetError::transient_for(message, time),
        None => AssetError::transient(message),
    }
}

/// How long a `Retry-After` asks to wait: so many seconds, or what is left from `now` until a date.
fn retry_after(value: &str, now: SystemTime) -> Option<Duration> {
    if let Ok(seconds) = value.trim().parse() {
        return Some(Duration::from_secs(seconds));
    }
    let date = UNIX_EPOCH + Duration::from_secs(date_since_epoch(value.trim())?);
    Some(date.duration_since(now).unwrap_or_default())
}

/// The seconds from 1970 to a date as HTTP writes it: `Sun, 06 Nov 1994 08:49:37 GMT`.
fn date_since_epoch(date: &str) -> Option<u64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (_, date) = date.strip_suffix(" GMT")?.split_once(", ")?;
    let mut parts = date.split([' ', ':']);
    let day: u64 = parts.next()?.parse().ok()?;
    let month = parts.next()?;
    let month = MONTHS.iter().position(|name| *name == month)? as u64;
    let year: u64 = parts.next()?.parse().ok()?;
    let mut time = parts.map(|part| part.parse::<u64>().ok());
    let (hours, minutes, seconds) = (time.next()??, time.next()??, time.next()??);
    // Years are counted from March, so the day a leap year adds is the last of one.
    let (year, month) = match month {
        0 | 1 => (year.checked_sub(1)?, month + 10),
        _ => (year, month - 2),
    };
    let days = 365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + day;
    let days = days.checked_sub(719_469)?;
    Some(((days * 24 + hours) * 60 + minutes) * 60 + seconds)
}

/// Says in the log what came of `id` when it was not what was asked for.
fn told(id: &str, outcome: Result<Vec<u8>, AssetError>) -> Result<Vec<u8>, AssetError> {
    outcome.inspect_err(|error| match error.is_transient() {
        true => tracing::debug!("asset '{id}' did not arrive and may later ({error})"),
        false => {
            tracing::warn!(
                "asset '{id}' could not be had ({error}); check the name and the endpoint"
            );
        }
    })
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::io::Read;
    use std::sync::Arc;

    use telar::{Canceled, run_on_worker, wall_now};
    use ureq::tls::TlsConfig;

    use super::*;

    const PIECE_BYTES: u64 = 64 * 1024;

    impl AssetTransport for HttpTransport {
        fn load(&self, key: AssetKey) -> LocalFuture<Result<Vec<u8>, AssetError>> {
            let request = Request {
                url: self.url_for(&key.id),
                agent: self.agent.clone(),
                limit: self.max_body_bytes,
                asked_at: wall_now(),
            };
            Box::pin(async move {
                told(
                    &key.id,
                    run_on_worker(|given_up| request.get(given_up)).await,
                )
            })
        }

        fn needs_network(&self) -> bool {
            true
        }
    }

    struct Request {
        url: Result<String, AssetError>,
        agent: ureq::Agent,
        limit: u64,
        asked_at: SystemTime,
    }

    impl Request {
        fn get(self, given_up: &Canceled) -> Result<Vec<u8>, AssetError> {
            let (url, limit) = (self.url?, self.limit);
            let mut response = self
                .agent
                .get(&url)
                .call()
                .map_err(|e| classify(&url, &e))?;
            let status = response.status();
            if !status.is_success() {
                let header = response.headers().get("retry-after");
                let wait =
                    header.and_then(|value| retry_after(value.to_str().ok()?, self.asked_at));
                return Err(status_error(&url, status.as_u16(), wait));
            }
            let body = response.body_mut();
            if body.content_length().is_some_and(|length| length > limit) {
                return Err(too_large(&url, limit));
            }
            let mut reader = body.as_reader();
            let mut bytes = Vec::new();
            while !given_up.is_canceled() {
                let read = (&mut reader)
                    .take(PIECE_BYTES)
                    .read_to_end(&mut bytes)
                    .map_err(|e| classify(&url, &e.into()))?;
                if bytes.len() as u64 > limit {
                    return Err(too_large(&url, limit));
                }
                if read == 0 {
                    break;
                }
            }
            Ok(bytes)
        }
    }

    pub(super) fn classify(url: &str, error: &ureq::Error) -> AssetError {
        let message = format!("{url}: {error}");
        match error {
            ureq::Error::BadUri(_)
            | ureq::Error::Http(_)
            | ureq::Error::InvalidProxyUrl
            | ureq::Error::TooManyRedirects
            | ureq::Error::BodyExceedsLimit(_) => AssetError::permanent(message),
            _ => AssetError::transient(message),
        }
    }

    pub(super) fn agent(timeout: Duration) -> ureq::Agent {
        #[expect(
            deprecated,
            reason = "deprecated for lacking post-quantum key exchange, which fetching public assets does not need"
        )]
        let crypto = Arc::new(rustls::crypto::ring::default_provider());
        ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            // Read from the response, which says when to ask again as well.
            .http_status_as_error(false)
            .tls_config(
                TlsConfig::builder()
                    .unversioned_rustls_crypto_provider(crypto)
                    .build(),
            )
            .build()
            .into()
    }
}

#[cfg(not(target_arch = "wasm32"))]
use native::agent;
#[cfg(all(test, not(target_arch = "wasm32")))]
use native::classify;

#[cfg(target_arch = "wasm32")]
mod web {
    use super::*;

    use telar::wall_now;
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use wasm_bindgen_futures::JsFuture;

    impl AssetTransport for HttpTransport {
        fn load(&self, key: AssetKey) -> LocalFuture<Result<Vec<u8>, AssetError>> {
            let url = self.url_for(&key.id);
            let (timeout, limit) = (self.timeout, self.max_body_bytes);
            Box::pin(async move {
                let outcome = match url {
                    Ok(url) => get(&url, timeout, limit).await,
                    Err(error) => Err(error),
                };
                told(&key.id, outcome)
            })
        }

        fn needs_network(&self) -> bool {
            true
        }
    }

    fn window() -> Result<web_sys::Window, AssetError> {
        web_sys::window().ok_or_else(|| AssetError::permanent("no browser window to fetch from"))
    }

    /// Lives for the whole fetch, body read included, so a stalled body hits the same deadline as stalled headers.
    struct Deadline {
        window: web_sys::Window,
        controller: web_sys::AbortController,
        handle: Option<i32>,
        _callback: Closure<dyn FnMut()>,
    }

    impl Deadline {
        fn start(
            window: web_sys::Window,
            controller: web_sys::AbortController,
            timeout: Duration,
        ) -> Self {
            let aborter = controller.clone();
            let callback = Closure::once(move || aborter.abort());
            let handle = window
                .set_timeout_with_callback_and_timeout_and_arguments_0(
                    callback.as_ref().unchecked_ref(),
                    timeout.as_millis().min(i32::MAX as u128) as i32,
                )
                .ok();
            Self {
                window,
                controller,
                handle,
                _callback: callback,
            }
        }
    }

    impl Drop for Deadline {
        fn drop(&mut self) {
            if let Some(handle) = self.handle {
                self.window.clear_timeout_with_handle(handle);
            }
            self.controller.abort();
        }
    }

    /// The timeout is an `AbortController` fired by a timer, because `fetch` has no timeout of its own — a request left to the browser's own limits can outlive the frame that wanted it by minutes.
    async fn get(url: &str, timeout: Duration, limit: u64) -> Result<Vec<u8>, AssetError> {
        let window = window()?;
        let controller = web_sys::AbortController::new()
            .map_err(|e| AssetError::permanent(js_error(url, "AbortController", &e)))?;
        let options = web_sys::RequestInit::new();
        options.set_signal(Some(&controller.signal()));
        let request = web_sys::Request::new_with_str_and_init(url, &options)
            .map_err(|e| AssetError::permanent(js_error(url, "Request", &e)))?;

        let _deadline = Deadline::start(window.clone(), controller, timeout);
        let response: web_sys::Response = JsFuture::from(window.fetch_with_request(&request))
            .await
            .map_err(|e| AssetError::transient(js_error(url, "fetch", &e)))?
            .dyn_into()
            .map_err(|e| AssetError::permanent(js_error(url, "fetch", &e)))?;
        if !response.ok() {
            let header = response.headers().get("retry-after").ok().flatten();
            let wait = header.and_then(|value| retry_after(&value, wall_now()));
            return Err(status_error(url, response.status(), wait));
        }
        let declared = response
            .headers()
            .get("content-length")
            .ok()
            .flatten()
            .and_then(|value| value.parse::<u64>().ok());
        if declared.is_some_and(|length| length > limit) {
            return Err(too_large(url, limit));
        }
        let body = response
            .array_buffer()
            .map_err(|e| AssetError::transient(js_error(url, "body", &e)))?;
        let buffer = JsFuture::from(body)
            .await
            .map_err(|e| AssetError::transient(js_error(url, "body", &e)))?;
        let array = js_sys::Uint8Array::new(&buffer);
        if u64::from(array.length()) > limit {
            return Err(too_large(url, limit));
        }
        Ok(array.to_vec())
    }

    /// A rejected promise is whatever the page threw, and often not an `Error` at all, so it is stringified rather than downcast.
    fn js_error(url: &str, stage: &str, value: &JsValue) -> String {
        format!(
            "{url}: {stage}: {}",
            value.as_string().unwrap_or_else(|| format!("{value:?}"))
        )
    }
}

#[cfg(test)]
#[path = "http.test.rs"]
mod tests;
