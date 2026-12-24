//! Fetching asset bytes over HTTP, natively and in the browser.
//!
//! One feature (`http`) and two bodies: `ureq` off the web, `fetch` on it. Which client a target uses is not a choice an application should have to make, so it is not one it is offered — what differs between them is only how the request is issued and how waiting works.

use std::time::Duration;

use telar::{AssetError, AssetKey, AssetTransport, Reply};

/// A transient failure — the shell often starts before the network is up at login — is retried within one fetch, and once those attempts run out it is still reported as transient so the loader asks again later; a genuine 404 is permanent and is neither retried nor asked for again.
const DEFAULT_ATTEMPTS: u32 = 8;
const DEFAULT_RETRY_DELAY: Duration = Duration::from_secs(4);
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(15);
const DEFAULT_MAX_BODY_BYTES: u64 = 10 * 1024 * 1024;

/// An [`AssetTransport`] that resolves each id against a URL template.
///
/// `url_template` is the endpoint with `{name}` standing in for the id — `"https://api.iconify.design/{name}.svg"` resolves the id `"mdi/home"` to `https://api.iconify.design/mdi/home.svg`. What an id *means* stays with the application: a set-qualified icon name, a default set, a theme prefix are all decisions this cannot make for it, and all of them come out as the id it is handed.
///
/// Retrying within a fetch belongs here because what is worth retrying is a property of *this* source. The loader repeats the whole fetch across time only for a failure the transport reports as transient, and settles on a permanent one.
///
/// ```ignore
/// let transport = HttpTransport::new("https://api.iconify.design/{name}.svg")
///     .with_retry(3, Duration::from_secs(2));
/// let icons = AssetLoader::new(Arc::new(transport), None, Arc::new(SvgDecoder));
/// ```
pub struct HttpTransport {
    url_template: String,
    max_attempts: u32,
    retry_delay: Duration,
    timeout: Duration,
    max_body_bytes: u64,
    #[cfg(not(target_arch = "wasm32"))]
    agent: ureq::Agent,
}

impl HttpTransport {
    /// A transport that fetches from `url_template`. Pair it with a cache unless the assets genuinely should not touch disk — without one, every miss is a round trip and a restart re-downloads the lot. [`MemoryCache`](crate::MemoryCache) spares the repeat request within a run and works on every target; `DiskCache` also spares it across restarts, and exists only where there is a disk to write to.
    pub fn new(url_template: impl Into<String>) -> Self {
        Self {
            url_template: url_template.into(),
            max_attempts: DEFAULT_ATTEMPTS,
            retry_delay: DEFAULT_RETRY_DELAY,
            timeout: DEFAULT_TIMEOUT,
            max_body_bytes: DEFAULT_MAX_BODY_BYTES,
            #[cfg(not(target_arch = "wasm32"))]
            agent: agent(DEFAULT_TIMEOUT),
        }
    }

    /// How many times a failing fetch is retried, and how long between attempts. `attempts` counts the first try, so `1` disables retrying; running out reports the last failure, which settles the asset on `Failed`.
    pub fn with_retry(mut self, attempts: u32, delay: Duration) -> Self {
        self.max_attempts = attempts.max(1);
        self.retry_delay = delay;
        self
    }

    /// How long one request may take before it counts as a failure. Defaults to 15s.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.agent = agent(timeout);
        }
        self
    }

    /// The largest response body accepted, 10 MiB by default. A body over it is a failure on every target: native stops reading at the cap, the browser checks `Content-Length` and the buffered length.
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

/// A request that got no answer, or a server-side or throttling one, may succeed later; a 404 or an oversized body answers the same way every time.
fn status_error(url: &str, status: u16, text: &str) -> AssetError {
    let message = format!("{url}: HTTP {status} {text}");
    if retryable_status(status) {
        AssetError::transient(message)
    } else {
        AssetError::permanent(message)
    }
}

fn retryable_status(status: u16) -> bool {
    status >= 500 || matches!(status, 408 | 429)
}

/// Whether to stop, and the warning to leave behind when stopping. Shared so both bodies count attempts and classify failures identically — the only thing that differs between them is how the wait is spent.
fn give_up(id: &str, attempts: u32, max_attempts: u32, failure: &AssetError) -> bool {
    let error = failure;
    if !failure.is_transient() {
        tracing::warn!(
            "asset '{id}' failed without retrying ({error}); check the name and the endpoint"
        );
        return true;
    }
    let exhausted = attempts >= max_attempts;
    if exhausted {
        tracing::warn!(
            "asset '{id}' gave up after {attempts} attempts ({error}); check the name and the endpoint"
        );
    }
    exhausted
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::sync::Arc;

    use ureq::tls::TlsConfig;

    use super::*;

    impl HttpTransport {
        pub(super) fn fetch(&self, id: &str) -> Result<Vec<u8>, AssetError> {
            let url = self.url_for(id)?;
            let mut attempts = 1;
            loop {
                let error = match self.get(&url) {
                    Ok(bytes) => return Ok(bytes),
                    Err(error) => error,
                };
                if give_up(id, attempts, self.max_attempts, &error) {
                    return Err(error);
                }
                attempts += 1;
                std::thread::sleep(self.retry_delay);
            }
        }

        fn get(&self, url: &str) -> Result<Vec<u8>, AssetError> {
            let limit = self.max_body_bytes;
            let mut response = self.agent.get(url).call().map_err(|e| classify(url, &e))?;
            let body = response.body_mut();
            if body.content_length().is_some_and(|length| length > limit) {
                return Err(too_large(url, limit));
            }
            let bytes = body
                .with_config()
                .limit(limit.saturating_add(1))
                .read_to_vec()
                .map_err(|e| match e {
                    ureq::Error::BodyExceedsLimit(_) => too_large(url, limit),
                    e => classify(url, &e),
                })?;
            if bytes.len() as u64 > limit {
                return Err(too_large(url, limit));
            }
            Ok(bytes)
        }
    }

    impl AssetTransport for HttpTransport {
        /// Blocking on purpose, and only safe because of where it runs: a loader calls this from a job on Telar's task pool, which is elastic precisely so that work waiting on I/O still makes progress. Sleeping between retries parks that one pooled thread and nothing else — no timer, no second queue, and a burst of icons still costs one connection at a time.
        fn load(&self, key: &AssetKey, reply: Reply) {
            reply(self.fetch(&key.id));
        }
    }

    /// ureq 3 reports a 4xx/5xx as `Err(StatusCode)`, so the status decides, not the `Err`.
    pub(super) fn classify(url: &str, error: &ureq::Error) -> AssetError {
        let message = format!("{url}: {error}");
        match error {
            ureq::Error::StatusCode(status) => status_error(url, *status, ""),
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

    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use wasm_bindgen_futures::JsFuture;

    impl AssetTransport for HttpTransport {
        /// Returns before the request does. There is no pool to park here — the loader's job runs on the page's own event loop, where blocking freezes the frame — so this hands the whole exchange to `spawn_local` and lets `reply` fire from the completion callback.
        ///
        /// **The request is not aborted if the asset stops being wanted.** `Reply` is a one-shot `FnOnce` and carries no cancellation signal, so a transport cannot learn that the loader gave up; what it can do is finish and report into an emitter that has already been dropped, which is inert. So a canceled asset costs the rest of one download and nothing else — wrong for a page that scrolls through hundreds of them, and the reason the seam would need a cancellation hook before that becomes a real workload.
        fn load(&self, key: &AssetKey, reply: Reply) {
            let url = match self.url_for(&key.id) {
                Ok(url) => url,
                Err(error) => return reply(Err(error)),
            };
            let id = key.id.clone();
            let max_attempts = self.max_attempts;
            let retry_delay = self.retry_delay;
            let timeout = self.timeout;
            let max_body_bytes = self.max_body_bytes;
            wasm_bindgen_futures::spawn_local(async move {
                let mut attempts = 1;
                let result = loop {
                    let error = match get(&url, timeout, max_body_bytes).await {
                        Ok(bytes) => break Ok(bytes),
                        Err(error) => error,
                    };
                    if give_up(&id, attempts, max_attempts, &error) {
                        break Err(error);
                    }
                    attempts += 1;
                    sleep(retry_delay).await;
                };
                reply(result);
            });
        }
    }

    fn window() -> Result<web_sys::Window, AssetError> {
        web_sys::window().ok_or_else(|| AssetError::permanent("no browser window to fetch from"))
    }

    /// `setTimeout` as a future. The retry delay exists so a shell that starts before the network does not hammer the endpoint, and a busy-loop here would defeat it — but there is no thread to park, so the wait has to be a timer the event loop owns.
    async fn sleep(delay: Duration) {
        let Ok(window) = window() else { return };
        let promise = js_sys::Promise::new(&mut |resolve, _reject| {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                &resolve,
                delay.as_millis().min(i32::MAX as u128) as i32,
            );
        });
        let _ = JsFuture::from(promise).await;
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
            return Err(status_error(
                url,
                response.status(),
                &response.status_text(),
            ));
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
