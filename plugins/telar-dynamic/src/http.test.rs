use telar::remote::{Failure, Retry};

use super::*;

#[test]
fn the_template_substitutes_the_whole_id() {
    let transport = HttpTransport::new("https://api.iconify.design/{name}.svg");
    assert_eq!(
        transport.url_for("mdi/home").unwrap(),
        "https://api.iconify.design/mdi/home.svg"
    );
}

#[test]
fn a_busy_or_broken_server_may_answer_later_and_any_other_status_is_final() {
    for status in [408, 429, 500, 502, 503, 504] {
        assert!(status_error("u", status, None).is_transient(), "{status}");
    }
    for status in [400, 401, 403, 404, 410, 422] {
        assert!(!status_error("u", status, None).is_transient(), "{status}");
    }
}

#[test]
fn a_server_that_says_when_to_come_back_is_asked_then() {
    let now = UNIX_EPOCH + Duration::from_secs(784_111_777 - 90);
    assert_eq!(retry_after("120", now), Some(Duration::from_secs(120)));
    assert_eq!(
        retry_after("Sun, 06 Nov 1994 08:49:37 GMT", now),
        Some(Duration::from_secs(90))
    );
    let error = status_error("u", 503, retry_after("120", now));
    assert_eq!(error.retry(), Retry::After(Duration::from_secs(120)));
}

#[test]
fn a_date_that_went_by_is_no_wait_and_one_that_cannot_be_read_says_nothing() {
    let now = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    assert_eq!(
        retry_after("Thu, 29 Feb 2024 00:00:00 GMT", now),
        Some(Duration::ZERO)
    );
    for unread in [
        "soon",
        "-3",
        "Sun, 06 Nov 1994",
        "Sun, 06 Foo 1994 08:49:37 GMT",
        "",
    ] {
        assert_eq!(retry_after(unread, now), None, "{unread:?}");
    }
}

#[test]
fn a_date_counts_the_days_of_leap_years() {
    let dates = [
        ("Thu, 01 Jan 1970 00:00:00 GMT", 0),
        ("Thu, 29 Feb 2024 00:00:00 GMT", 1_709_164_800),
        ("Fri, 01 Mar 2024 00:00:00 GMT", 1_709_251_200),
        ("Mon, 01 Mar 2100 00:00:00 GMT", 4_107_542_400),
    ];
    for (date, seconds) in dates {
        assert_eq!(date_since_epoch(date), Some(seconds), "{date}");
    }
}

fn url(id: &str) -> Result<String, AssetError> {
    HttpTransport::new("https://h.test/{name}.svg").url_for(id)
}

#[test]
fn dot_segments_are_refused_wherever_they_appear() {
    for id in ["..", ".", "../x", "a/../b", "a/./b", "a/.."] {
        assert!(url(id).is_err(), "`{id}` must not reach the URL");
    }
}

#[test]
fn query_and_fragment_delimiters_are_escaped() {
    assert_eq!(url("a?x=1#f").unwrap(), "https://h.test/a%3Fx%3D1%23f.svg");
}

#[test]
fn each_segment_is_encoded_and_slashes_between_them_are_kept() {
    assert_eq!(
        url("my set/ho me%").unwrap(),
        "https://h.test/my%20set/ho%20me%25.svg"
    );
    assert_eq!(url("a\\..\\b").unwrap(), "https://h.test/a%5C..%5Cb.svg");
    assert_eq!(
        url("..hidden/a..b").unwrap(),
        "https://h.test/..hidden/a..b.svg"
    );
}

#[cfg(not(target_arch = "wasm32"))]
mod native_classification {
    use super::*;

    #[test]
    fn network_errors_and_timeouts_are_retried() {
        assert!(classify("u", &ureq::Error::Timeout(ureq::Timeout::Global)).is_transient());
        assert!(classify("u", &ureq::Error::HostNotFound).is_transient());
        assert!(classify("u", &ureq::Error::ConnectionFailed).is_transient());
        let io = std::io::Error::from(std::io::ErrorKind::ConnectionReset);
        assert!(classify("u", &ureq::Error::Io(io)).is_transient());
    }

    #[test]
    fn a_malformed_url_is_not_retried() {
        assert!(!classify("u", &ureq::Error::BadUri("x".to_string())).is_transient());
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod over_a_loopback {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};
    use std::thread::Thread;

    use super::*;

    struct Unpark(Thread);

    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    /// What `transport` answers for `id`, with this thread asleep until it does.
    fn load(transport: HttpTransport, id: &str) -> Result<Vec<u8>, AssetError> {
        let mut loading = transport.load(AssetKey::new("text", id));
        let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
        loop {
            match loading.as_mut().poll(&mut Context::from_waker(&waker)) {
                Poll::Ready(answer) => return answer,
                Poll::Pending => std::thread::park(),
            }
        }
    }

    /// Hands the first connection to `answer` and refuses any other. Answers the port.
    fn listen(answer: impl FnOnce(TcpStream) + Send + 'static) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                drop(listener);
                answer(stream);
            }
        });
        port
    }

    fn serve(head: &str, body: Vec<u8>) -> HttpTransport {
        let head = format!("HTTP/1.1 {head}\r\nConnection: close\r\n\r\n");
        let port = listen(move |mut stream| {
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        });
        HttpTransport::new(format!("http://127.0.0.1:{port}/{{name}}"))
    }

    #[test]
    fn a_body_is_handed_over_whole_however_many_pieces_it_comes_in() {
        let body: Vec<u8> = (0..200_000u32).map(|at| at as u8).collect();
        let transport = serve("200 OK\r\nContent-Length: 200000", body.clone());
        assert!(load(transport, "x").unwrap() == body);
    }

    #[test]
    fn a_body_as_large_as_is_accepted_is_returned() {
        let transport = serve("200 OK\r\nContent-Length: 16", vec![7; 16]);
        let bytes = load(transport.with_max_body_size(16), "x");
        assert_eq!(bytes.unwrap(), vec![7; 16]);
    }

    #[test]
    fn a_body_over_what_is_accepted_is_refused_whether_or_not_it_says_its_length() {
        for head in ["200 OK\r\nContent-Length: 64", "200 OK"] {
            let transport = serve(head, vec![0; 64]).with_max_body_size(16);
            let error = load(transport, "x").unwrap_err();
            assert!(error.message().contains("exceeds 16 bytes"), "{error}");
            assert!(!error.is_transient());
        }
    }

    #[test]
    fn what_is_not_there_is_final() {
        let transport = serve("404 Not Found\r\nContent-Length: 0", Vec::new());
        let error = load(transport, "x").unwrap_err();
        assert!(error.message().contains("404"), "{error}");
        assert_eq!(error.retry(), Retry::Never);
    }

    #[test]
    fn a_busy_server_is_asked_again_when_it_says() {
        let head = "503 Service Unavailable\r\nRetry-After: 7\r\nContent-Length: 0";
        let error = load(serve(head, Vec::new()), "x").unwrap_err();
        assert!(error.message().contains("503"), "{error}");
        assert_eq!(error.retry(), Retry::After(Duration::from_secs(7)));
    }

    #[test]
    fn a_request_given_up_on_stops_reading() {
        let (hung_up, is_over) = std::sync::mpsc::channel();
        let (asked, is_asked) = std::sync::mpsc::channel();
        let port = listen(move |mut stream| {
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n");
            asked.send(()).unwrap();
            while stream.write_all(&[0; 1024]).is_ok() {}
            hung_up.send(()).unwrap();
        });
        let transport = HttpTransport::new(format!("http://127.0.0.1:{port}/{{name}}"))
            .with_max_body_size(u64::MAX);
        let mut loading = transport.load(AssetKey::new("text", "endless"));
        let polled = loading
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()));
        assert!(polled.is_pending());
        is_asked.recv().unwrap();
        drop(loading);
        is_over.recv().expect("the connection is closed");
    }

    #[test]
    fn an_https_address_is_asked_over_tls() {
        const TLS_HANDSHAKE: [u8; 2] = [0x16, 0x03];
        let (greeted, greeting) = std::sync::mpsc::channel();
        let port = listen(move |mut stream| {
            let mut record = [0u8; 2];
            stream.read_exact(&mut record).unwrap();
            greeted.send(record).unwrap();
        });
        let transport = HttpTransport::new(format!("https://127.0.0.1:{port}/{{name}}"));
        let error = load(transport, "x").unwrap_err();
        assert_eq!(greeting.recv().unwrap(), TLS_HANDSHAKE, "{error}");
    }
}
