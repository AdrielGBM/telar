use super::*;
use telar_project::protocol::{
    HotEvent, WorkshopChannelFile, WorkshopSession, workshop_channel_file, workshop_server_file,
};
use test_process::OwnProcess;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "cargo-telar-workshop-channel-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// A loopback port bound by a socket that never listens: while it is held nothing else can listen there, so a connection to it is refused.
struct UnansweredPort(socket2::Socket);

impl UnansweredPort {
    fn hold() -> Self {
        let socket = socket2::Socket::new(
            socket2::Domain::IPV4,
            socket2::Type::STREAM,
            Some(socket2::Protocol::TCP),
        )
        .unwrap();
        socket
            .bind(&SocketAddr::from((Ipv4Addr::LOCALHOST, 0)).into())
            .unwrap();
        Self(socket)
    }

    fn port(&self) -> u16 {
        self.0.local_addr().unwrap().as_socket().unwrap().port()
    }
}

#[test]
fn an_id_opens_its_preview_and_a_link_opens_as_written() {
    assert_eq!(
        location_of("telar_components--button--primary"),
        "/preview/telar_components--button--primary"
    );
    assert_eq!(
        location_of("/preview/demo--card--a?args=label:%22Hi%22"),
        "/preview/demo--card--a?args=label:%22Hi%22"
    );
    assert!(is_preview_id("demo--card--a"));
    assert!(!is_preview_id("/docs/Inputs/Button"));
}

#[test]
fn a_running_session_takes_each_request_and_says_so() {
    let dir = scratch("accepted");
    let file = workshop_channel_file(&dir, "demo");
    let channel = WorkshopChannel::open(file.clone()).expect("a loopback port");
    assert!(goto(&file, "/preview/demo--card--a"));
    assert_eq!(
        channel.take(None),
        Some(HotEvent::Goto("/preview/demo--card--a".into()))
    );
    assert!(focus(&file));
    assert_eq!(channel.take(None), Some(HotEvent::Focus));
    assert_eq!(channel.take(None), None, "each request is taken once");
}

#[test]
fn a_request_waits_for_the_workshop_and_the_latest_location_wins() {
    let dir = scratch("waiting");
    let file = workshop_channel_file(&dir, "demo");
    let channel = WorkshopChannel::open(file.clone()).expect("a loopback port");
    assert!(goto(&file, "/preview/demo--card--a"));
    assert!(goto(&file, "/preview/demo--card--b"));
    assert!(focus(&file));
    assert_eq!(
        channel.take(None),
        Some(HotEvent::Goto("/preview/demo--card--b".into()))
    );
}

#[test]
fn a_focus_does_not_replace_a_location_still_waiting() {
    let goto = || HotEvent::Goto("/preview/a".to_string());
    assert_eq!(supersede(Some(goto()), HotEvent::Focus), Some(goto()));
    assert_eq!(supersede(Some(HotEvent::Focus), goto()), Some(goto()));
    assert_eq!(supersede(None, HotEvent::Focus), Some(HotEvent::Focus));
}

#[test]
fn a_session_that_stopped_taking_requests_is_answered_as_not_running() {
    let dir = scratch("stopped");
    let file = workshop_channel_file(&dir, "demo");
    let channel = WorkshopChannel::open(file.clone()).expect("a loopback port");
    let port = std::fs::read_to_string(&file).unwrap();
    drop(channel);
    assert!(!file.exists(), "closing the channel removes its file");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, port).unwrap();
    assert!(!goto(&file, "/preview/x"));
}

#[test]
fn a_line_that_is_no_request_is_refused() {
    let dir = scratch("refused");
    let file = workshop_channel_file(&dir, "demo");
    let channel = WorkshopChannel::open(file.clone()).expect("a loopback port");
    assert!(!request(
        &file,
        &HotEvent::Reload("/target/debug/libdemo.so".into())
    ));
    assert_eq!(channel.take(None), None);
}

#[test]
fn no_file_means_no_session() {
    let dir = scratch("absent");
    assert!(!goto(&workshop_channel_file(&dir, "demo"), "/preview/x"));
}

/// Writes a channel file at `file` naming `port` and a session that is gone.
fn write_stale(file: &Path, port: u16) -> WorkshopChannelFile {
    let named = WorkshopChannelFile {
        port,
        session: WorkshopSession::from_bytes([7; 16]),
    };
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, named.text()).unwrap();
    named
}

/// A process that took over a port: answers the first line of one connection with `reply`, and hands back everything that connection sent before it closed.
fn listen_as_another_process(reply: &'static str) -> (u16, std::thread::JoinHandle<String>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let heard = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        let mut client = BufReader::new(stream);
        let mut heard = String::new();
        client.read_line(&mut heard).unwrap();
        client.get_mut().write_all(reply.as_bytes()).unwrap();
        client.read_to_string(&mut heard).unwrap();
        heard
    });
    (port, heard)
}

#[test]
fn a_file_left_by_a_session_that_is_gone_is_removed() {
    let dir = scratch("stale");
    let file = workshop_channel_file(&dir, "demo");
    let gone = UnansweredPort::hold();
    write_stale(&file, gone.port());
    assert!(!focus(&file));
    assert!(!file.exists());
}

#[test]
fn another_process_on_the_port_is_sent_no_request_and_its_file_is_removed() {
    let dir = scratch("taken-over");
    let file = workshop_channel_file(&dir, "demo");
    let (port, heard) = listen_as_another_process("HTTP/1.1 400 Bad Request\r\n\r\n");
    let stale = write_stale(&file, port);
    assert!(!goto(&file, "/preview/demo--card--a"));
    assert!(!file.exists());
    assert_eq!(
        heard.join().unwrap(),
        format!("{}\n", stale.session.hello_line()),
        "only the hello reaches it"
    );
}

#[test]
fn another_session_on_the_port_takes_no_request_and_keeps_its_own_file() {
    let dir = scratch("other-session");
    let other_file = workshop_channel_file(&dir, "other");
    let other = WorkshopChannel::open(other_file.clone()).expect("a loopback port");
    let file = workshop_channel_file(&dir, "demo");
    write_stale(&file, read_channel_file(&other_file).unwrap().port);
    assert!(!goto(&file, "/preview/demo--card--a"));
    assert!(!file.exists());
    assert_eq!(other.take(None), None);
    assert!(focus(&other_file));
    assert_eq!(other.take(None), Some(HotEvent::Focus));
}

#[test]
fn a_listener_that_never_answers_the_hello_is_taken_for_a_session_that_is_gone() {
    let dir = scratch("silent");
    let file = workshop_channel_file(&dir, "demo");
    let silent = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    write_stale(&file, silent.local_addr().unwrap().port());
    assert!(!focus(&file));
    assert!(!file.exists());
}

#[test]
fn a_session_that_writes_its_file_after_a_failed_connect_keeps_it() {
    let dir = scratch("fresh-after-failure");
    let file = workshop_channel_file(&dir, "demo");
    let gone = UnansweredPort::hold();
    let stale = write_stale(&file, gone.port());
    assert!(greet(&stale).is_none());
    let fresh = WorkshopChannel::open(file.clone()).expect("a loopback port");
    retire(&file, &stale.session);
    assert!(goto(&file, "/preview/demo--card--a"));
    assert_eq!(
        fresh.take(None),
        Some(HotEvent::Goto("/preview/demo--card--a".into()))
    );
}

#[test]
fn a_removal_waits_for_a_write_under_way_and_keeps_what_it_wrote() {
    let dir = scratch("write-under-way");
    let file = workshop_channel_file(&dir, "demo");
    let gone = UnansweredPort::hold();
    let stale = write_stale(&file, gone.port());
    let writing = lock_channel_file(&file).unwrap();
    let removal = {
        let file = file.clone();
        std::thread::spawn(move || retire(&file, &stale.session))
    };
    let fresh = WorkshopChannelFile {
        port: gone.port(),
        session: WorkshopSession::from_bytes([9; 16]),
    };
    std::fs::write(&file, fresh.text()).unwrap();
    drop(writing);
    removal.join().unwrap();
    assert_eq!(read_channel_file(&file), Some(fresh));
}

#[test]
fn closing_a_channel_leaves_the_file_a_later_session_wrote() {
    let dir = scratch("later-session");
    let file = workshop_channel_file(&dir, "demo");
    let first = WorkshopChannel::open(file.clone()).expect("a loopback port");
    let later = WorkshopChannel::open(file.clone()).expect("a loopback port");
    drop(first);
    assert!(focus(&file));
    assert_eq!(later.take(None), Some(HotEvent::Focus));
}

#[test]
fn silent_connections_hold_up_no_client() {
    let dir = scratch("silent-neighbors");
    let file = workshop_channel_file(&dir, "demo");
    let channel = WorkshopChannel::open(file.clone()).expect("a loopback port");
    let port = read_channel_file(&file).unwrap().port;
    let _silent: Vec<TcpStream> = (0..3)
        .map(|_| TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap())
        .collect();
    assert!(focus(&file));
    assert!(file.exists());
    assert_eq!(channel.take(None), Some(HotEvent::Focus));
}

#[test]
fn closing_a_channel_keeps_a_later_one_on_the_same_file_taken_back_on_interrupt() {
    let dir = scratch("later-interrupt");
    let file = workshop_channel_file(&dir, "demo");
    let first = WorkshopChannel::open(file.clone()).expect("a loopback port");
    let later = WorkshopChannel::open(file.clone()).expect("a loopback port");
    drop(first);
    assert!(later._taken_back.is_held());
}

#[test]
fn every_session_draws_its_own_id() {
    let dir = scratch("ids");
    let [a, b] = ["a", "b"].map(|package| workshop_channel_file(&dir, package));
    let _first = WorkshopChannel::open(a.clone()).expect("a loopback port");
    let _second = WorkshopChannel::open(b.clone()).expect("a loopback port");
    assert_ne!(
        read_channel_file(&a).unwrap().session,
        read_channel_file(&b).unwrap().session
    );
}

/// Answers every connection the way the development server answers its build counter.
fn serve_build_counter() -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut request = [0; 512];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 1\r\n\r\n1");
        }
    });
    port
}

#[test]
fn an_open_channel_is_taken_back_on_an_interruption() {
    let dir = scratch("channel-interrupt");
    let file = workshop_channel_file(&dir, "demo");
    let channel = WorkshopChannel::open(file).expect("a loopback port");
    assert!(channel._taken_back.is_held());
}

#[test]
fn a_claim_marks_the_server_file_with_its_process_and_serves_nothing_yet() {
    let dir = scratch("starting");
    let file = workshop_server_file(&dir, "demo");
    let claim = ServerClaim::claim(&file).expect("an unclaimed file");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        format!("starting {}\n", std::process::id())
    );
    assert!(claim._taken_back.is_held());
}

#[test]
fn a_second_session_finds_the_first_still_starting() {
    let dir = scratch("second-while-starting");
    let file = workshop_server_file(&dir, "demo");
    let _first = ServerClaim::claim(&file).expect("an unclaimed file");
    assert_eq!(
        ServerClaim::claim(&file).err(),
        Some(ServedElsewhere::Starting {
            pid: Some(std::process::id())
        })
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        format!("starting {}\n", std::process::id()),
        "the second session leaves the file to the first"
    );
}

#[test]
fn a_second_session_finds_the_first_at_the_address_it_serves() {
    let dir = scratch("second-while-serving");
    let file = workshop_server_file(&dir, "demo");
    let first = ServerClaim::claim(&file).expect("an unclaimed file");
    let address = format!("http://localhost:{}/", serve_build_counter());
    first.serve(&address);
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        format!("{address}\n")
    );
    assert_eq!(
        ServerClaim::claim(&file).err(),
        Some(ServedElsewhere::Serving(address))
    );
}

#[test]
fn an_address_the_holder_has_not_overwritten_yet_reads_as_starting() {
    let dir = scratch("held-stale-address");
    let file = workshop_server_file(&dir, "demo");
    let first = ServerClaim::claim(&file).expect("an unclaimed file");
    let unserved = UnansweredPort::hold();
    std::fs::write(&file, format!("http://localhost:{}/\n", unserved.port())).unwrap();
    assert_eq!(
        ServerClaim::claim(&file).err(),
        Some(ServedElsewhere::Starting { pid: None })
    );
    drop(first);
}

#[test]
fn a_file_left_by_a_session_that_is_gone_is_claimed_over() {
    let dir = scratch("unserved");
    let file = workshop_server_file(&dir, "demo");
    let gone = UnansweredPort::hold();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, format!("http://localhost:{}/\n", gone.port())).unwrap();
    let _claim = ServerClaim::claim(&file).expect("no live session holds it");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        format!("starting {}\n", std::process::id())
    );
}

#[test]
fn serving_at_an_address_forgets_whoever_named_it_before() {
    let dir = scratch("announce");
    let earlier = workshop_server_file(&dir, "gallery");
    let elsewhere = workshop_server_file(&dir, "other");
    std::fs::create_dir_all(earlier.parent().unwrap()).unwrap();
    std::fs::write(&earlier, "http://localhost:8080/\n").unwrap();
    std::fs::write(&elsewhere, "http://localhost:8081/\n").unwrap();

    let file = workshop_server_file(&dir, "catalogue");
    let claim = ServerClaim::claim(&file).expect("an unclaimed file");
    claim.serve("http://localhost:8080/");
    assert!(!earlier.exists());
    assert!(elsewhere.exists());
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "http://localhost:8080/\n"
    );
}

#[test]
fn a_session_that_ends_removes_its_server_file_and_frees_the_workshop() {
    let _no_forks = CHILD_PROCESSES.read().unwrap();
    let dir = scratch("retired");
    let file = workshop_server_file(&dir, "demo");
    let claim = ServerClaim::claim(&file).expect("an unclaimed file");
    drop(claim);
    assert!(!file.exists());
    assert!(ServerClaim::claim(&file).is_ok());
}

const HELD_FILE_VAR: &str = "TELAR_TEST_HELD_SERVER_FILE";
const HOLDER: &str = "hold_a_server_file_until_interrupted";

/// Not a test of its own: the process [`an_interrupted_session_removes_its_server_file`] interrupts, which claims the file it is given and waits.
#[test]
#[ignore = "run by an_interrupted_session_removes_its_server_file"]
fn hold_a_server_file_until_interrupted() {
    if !OwnProcess::new(module_path!(), HOLDER).is_current() {
        return;
    }
    let file = std::env::var_os(HELD_FILE_VAR).expect("the file to hold");
    let _claim = ServerClaim::claim(Path::new(&file)).expect("an unclaimed file");
    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(unix)]
#[test]
fn an_interrupted_session_removes_its_server_file() {
    for signal in ["INT", "TERM", "HUP"] {
        let spawning = CHILD_PROCESSES.write().unwrap();
        let dir = scratch(&format!("interrupted-{signal}"));
        let file = workshop_server_file(&dir, "demo");
        let mut session = OwnProcess::new(module_path!(), HOLDER)
            .env(HELD_FILE_VAR, &file)
            .command()
            .arg("--test-threads=1")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        drop(spawning);
        let starting = format!("starting {}\n", session.id());
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while std::fs::read_to_string(&file).ok().as_deref() != Some(starting.as_str()) {
            assert!(
                std::time::Instant::now() < deadline,
                "the session never claimed its file"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            ServerClaim::claim(&file).err(),
            Some(ServedElsewhere::Starting {
                pid: Some(session.id())
            }),
            "another process finds the session running"
        );

        let _forking = CHILD_PROCESSES.write().unwrap();
        let sent = std::process::Command::new("kill")
            .args([format!("-{signal}"), session.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
        let status = session.wait().unwrap();
        assert_eq!(status.code(), Some(130), "SIG{signal} ends the session");
        assert!(!file.exists(), "SIG{signal} leaves no server file");
        assert!(
            ServerClaim::claim(&file).is_ok(),
            "SIG{signal} frees the workshop"
        );
    }
}
