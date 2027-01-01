//! What the tests that look at an exported site in Chrome share: the site served as a static host would, and a browser of their own driven over WebDriver.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::served_site::served_at;

/// What `telar-platform-web` keeps on the app's host while its loop has no frame coming (its `IDLE_ATTRIBUTE`).
const IDLE_ATTRIBUTE: &str = "data-telar-idle";

/// How long the host has to stay idle, with every font loaded, before the page counts as drawn: a caret's blink or a face landing late wakes the loop for a frame, and that frame must not be taken for the last one.
const QUIET: Duration = Duration::from_millis(300);

/// How long a page has to load its module and settle.
const SETTLE_LIMIT: Duration = Duration::from_secs(30);

/// Answers with the host once it has stayed idle for the quiet period, or with why it did not within the limit.
const SETTLE: &str = r#"
const [attribute, quiet, limit, done] = arguments;
const started = performance.now();
let idled = false;
let since = null;
const check = () => {
  const now = performance.now();
  const host = document.querySelector(`[${attribute}]`);
  idled = idled || host !== null;
  if (host === null || document.fonts.status !== "loaded") {
    since = null;
  } else if (since === null) {
    since = now;
  } else if (now - since >= quiet) {
    return done(host);
  }
  if (now - started >= limit) {
    return done(idled
      ? `the app never stayed idle for ${quiet} ms in ${limit} ms: something wakes it over and over`
      : `the app never went idle in ${limit} ms: it did not start, or it animates without end though the page prefers reduced motion`);
  }
  setTimeout(check, 25);
};
check();
"#;

/// Serves `site` as a static host would, on a loopback port, and answers with its origin. An address no file answers gets the site's `404.html`. Nothing is written to the site while it is audited, so a browser may keep all it is sent, and compiles the app once rather than once a page.
pub fn serve(site: PathBuf) -> String {
    let listener =
        TcpListener::bind(("127.0.0.1", 0)).expect("a loopback port to serve the site on");
    let origin = format!(
        "http://127.0.0.1:{}",
        listener.local_addr().expect("a bound address").port()
    );
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let site = site.clone();
            std::thread::spawn(move || answer(stream, &site));
        }
    });
    origin
}

fn answer(mut stream: TcpStream, site: &Path) {
    let Ok(reading) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(reading);
    let mut request = String::new();
    if reader.read_line(&mut request).is_err() {
        return;
    }
    let target = request.split_whitespace().nth(1).unwrap_or("/").to_string();
    let mut header = String::new();
    while reader.read_line(&mut header).is_ok_and(|read| read > 0) && !header.trim().is_empty() {
        header.clear();
    }
    let (status, file) = match served_at(site, &target).filter(|file| file.is_file()) {
        Some(file) => ("200 OK", file),
        None => ("404 Not Found", site.join("404.html")),
    };
    let body = std::fs::read(&file).unwrap_or_default();
    let head = format!(
        "HTTP/1.1 {status}\r\ncontent-type: {}\r\ncontent-length: {}\r\ncache-control: max-age=86400\r\nconnection: close\r\n\r\n",
        media_type(&file),
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&body);
}

fn media_type(file: &Path) -> &'static str {
    match file.extension().and_then(|extension| extension.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("woff2") => "font/woff2",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// A chromedriver of its own, on a loopback port, stopped when dropped.
pub struct Driver {
    process: Child,
    client: Client,
    opening: Mutex<()>,
}

impl Driver {
    pub fn start() -> Self {
        let program = std::env::var_os("CHROMEDRIVER").unwrap_or_else(|| "chromedriver".into());
        let port = TcpListener::bind(("127.0.0.1", 0))
            .and_then(|listener| listener.local_addr())
            .expect("a free loopback port for the driver")
            .port();
        let process = Command::new(&program)
            .arg(format!("--port={port}"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|e| {
                panic!(
                    "could not start {} (set CHROMEDRIVER, as the dev shell does): {e}",
                    Path::new(&program).display()
                )
            });
        let driver = Self {
            process,
            client: Client::new(format!("http://127.0.0.1:{port}")),
            opening: Mutex::new(()),
        };
        let deadline = Instant::now() + Duration::from_secs(20);
        while driver
            .client
            .send("GET", "/status", None)
            .ok()
            .and_then(|status| status["ready"].as_bool())
            != Some(true)
        {
            assert!(
                Instant::now() < deadline,
                "chromedriver did not come up on port {port}"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        driver
    }

    /// A headless Chrome that prefers reduced motion, under which a looping animation stops rather than keeping the app from ever going idle: an app that loops on regardless fails the audit.
    ///
    /// Each is opened on its own, over a connection it keeps: the driver resets those past the few it lets wait at once.
    pub fn session(&self) -> Session {
        let _opening = self.opening.lock().unwrap_or_else(PoisonError::into_inner);
        let client = Client::new(self.client.origin.clone());
        let capabilities = json!({
            "capabilities": {
                "alwaysMatch": {
                    "browserName": "chrome",
                    "goog:chromeOptions": {
                        "args": ["--headless=new", "--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage", "--window-size=1280,900", "--force-prefers-reduced-motion"]
                    },
                    "goog:loggingPrefs": { "browser": "ALL" }
                }
            }
        });
        let created = client
            .send("POST", "/session", Some(capabilities))
            .unwrap_or_else(|e| panic!("chromedriver opened no browser: {e}"));
        let id = created["sessionId"]
            .as_str()
            .expect("a new session names itself")
            .to_string();
        let session = Session {
            client,
            path: format!("/session/{id}"),
        };
        let wait = SETTLE_LIMIT + Duration::from_secs(60);
        session
            .send(
                "POST",
                "/timeouts",
                json!({ "script": wait.as_millis() as u64, "pageLoad": wait.as_millis() as u64 }),
            )
            .unwrap_or_else(|e| panic!("the session took no timeouts: {e}"));
        session
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// One browser, driven over WebDriver, closed when dropped.
pub struct Session {
    client: Client,
    path: String,
}

impl Session {
    pub fn send(&self, method: &str, path: &str, body: Value) -> Result<Value, String> {
        self.client
            .send(method, &format!("{}{path}", self.path), Some(body))
    }

    /// Loads the page at `url`.
    pub fn open(&self, url: &str) -> Result<(), String> {
        self.send("POST", "/url", json!({ "url": url })).map(drop)
    }

    /// What `script`, the body of a function, returns when called with `args` in the page.
    pub fn run(&self, script: &str, args: Value) -> Result<Value, String> {
        let body = json!({ "script": script, "args": args });
        self.send("POST", "/execute/sync", body)
    }

    /// What `script`, the body of a function, hands the callback it is given after `args`.
    pub fn wait_for(&self, script: &str, args: Value) -> Result<Value, String> {
        let body = json!({ "script": script, "args": args });
        self.send("POST", "/execute/async", body)
    }

    /// The app's host once the app has settled, or why it did not.
    pub fn settled(&self) -> Result<Value, String> {
        let limits = [QUIET, SETTLE_LIMIT].map(|limit| limit.as_millis() as u64);
        let host = self.wait_for(SETTLE, json!([IDLE_ATTRIBUTE, limits[0], limits[1]]))?;
        match host.as_str() {
            Some(reason) => Err(format!("  {reason}\n{}", self.console())),
            None => Ok(host),
        }
    }

    /// What the page wrote to its console, which is where a panic in the app ends up.
    pub fn console(&self) -> String {
        let entries = self
            .send("POST", "/se/log", json!({ "type": "browser" }))
            .unwrap_or_default();
        let lines: Vec<String> = entries
            .as_array()
            .into_iter()
            .flatten()
            .map(|entry| {
                format!(
                    "    {} {}",
                    entry["level"].as_str().unwrap_or("?"),
                    entry["message"].as_str().unwrap_or("")
                )
            })
            .collect();
        match lines.is_empty() {
            true => "  the console is empty".to_string(),
            false => format!("  console:\n{}", lines.join("\n")),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.client.send("DELETE", &self.path, None);
    }
}

/// A WebDriver endpoint, spoken to in JSON.
struct Client {
    agent: ureq::Agent,
    origin: String,
}

impl Client {
    fn new(origin: String) -> Self {
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(SETTLE_LIMIT + Duration::from_secs(120)))
            .build()
            .into();
        Self { agent, origin }
    }

    /// The `value` of the answer to one command, or the error the driver answered with.
    fn send(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
        let url = format!("{}{path}", self.origin);
        let sent = match (method, body) {
            ("GET", _) => self.agent.get(&url).call(),
            ("DELETE", _) => self.agent.delete(&url).call(),
            (_, body) => self
                .agent
                .post(&url)
                .content_type("application/json")
                .send(body.unwrap_or_else(|| json!({})).to_string()),
        };
        let mut response = sent.map_err(|e| format!("{method} {path}: {e}"))?;
        let text = response
            .body_mut()
            .with_config()
            .limit(64 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| format!("{method} {path}: {e}"))?;
        let mut answer: Value =
            serde_json::from_str(&text).map_err(|e| format!("{method} {path}: {e}: {text}"))?;
        let value = answer["value"].take();
        match value["error"].as_str() {
            Some(error) => Err(format!(
                "{method} {path}: {error}: {}",
                value["message"].as_str().unwrap_or("")
            )),
            None => Ok(value),
        }
    }
}
