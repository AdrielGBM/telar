use platform_core::{FullscreenMode, WindowPosition};

use super::*;

#[test]
fn the_channel_file_is_per_package_under_the_workshop_directory() {
    assert_eq!(
        workshop_channel_file(Path::new("/ws"), "catalogue"),
        PathBuf::from("/ws/.telar/workshop/catalogue.channel")
    );
}

#[test]
fn a_channel_file_names_its_port_and_session_and_reads_back() {
    let session = WorkshopSession::from_bytes([0xab; 16]);
    assert_eq!(session.as_str(), "ab".repeat(16));
    let named = WorkshopChannelFile {
        port: 40123,
        session: session.clone(),
    };
    assert_eq!(named.text(), format!("40123 {}\n", "ab".repeat(16)));
    assert_eq!(WorkshopChannelFile::parse(&named.text()), Some(named));
}

#[test]
fn a_channel_file_without_a_session_is_not_parsed() {
    assert_eq!(WorkshopChannelFile::parse("40123\n"), None);
    assert_eq!(WorkshopChannelFile::parse("40123 \n"), None);
    assert_eq!(WorkshopChannelFile::parse("40123 not-an-id\n"), None);
    assert_eq!(WorkshopChannelFile::parse("port 00ff\n"), None);
}

#[test]
fn a_hello_names_a_session_in_this_version_only() {
    let session = WorkshopSession::parse("00ff").unwrap();
    assert_eq!(session.hello_line(), "hello:1:00ff");
    assert_eq!(
        WorkshopSession::from_hello(&session.hello_line()),
        Some(session)
    );
    assert_eq!(WorkshopSession::from_hello("hello:2:00ff"), None);
    assert_eq!(WorkshopSession::from_hello("00ff"), None);
    assert_eq!(WorkshopSession::from_hello("hello:1:"), None);
    assert_eq!(HotEvent::parse("hello:1:00ff"), None);
}

#[test]
fn a_package_names_its_workshop_files_by_its_package_name_under_its_workspace() {
    let root = std::env::temp_dir().join(format!("telar-protocol-{}", std::process::id()));
    let member = root.join("apps").join("demo");
    std::fs::create_dir_all(&member).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"apps/*\"]\n",
    )
    .unwrap();
    std::fs::write(
        member.join("Cargo.toml"),
        "[package]\nname = \"demo-app\"\nversion = \"0.1.0\"\n\n[lib]\nname = \"demo_lib\"\n",
    )
    .unwrap();

    assert_eq!(
        package_workshop_files(&member),
        Some(WorkshopFiles {
            channel: root.join(".telar/workshop/demo-app.channel"),
            server: root.join(".telar/workshop/demo-app.server"),
        })
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_package_outside_a_workspace_keeps_its_workshop_files_under_itself() {
    let root = std::env::temp_dir().join(format!("telar-protocol-alone-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"solo\"\n").unwrap();

    assert_eq!(
        package_workshop_files(&root).map(|files| files.channel),
        Some(root.join(".telar/workshop/solo.channel"))
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_id_opens_its_preview() {
    assert_eq!(
        preview_location("telar_components--button--primary"),
        "/preview/telar_components--button--primary"
    );
}

#[test]
fn an_id_with_characters_a_path_cannot_hold_is_encoded() {
    assert_eq!(preview_location("a b/c"), "/preview/a%20b%2Fc");
    assert_eq!(
        preview_location("app--card--ñ"),
        "/preview/app--card--%C3%B1"
    );
}

fn listed(id: &str, title: &str) -> ListedPreview {
    ListedPreview {
        id: id.to_string(),
        package: None,
        title: title.to_string(),
    }
}

fn from_package(package: &str, id: &str, title: &str) -> ListedPreview {
    ListedPreview {
        id: id.to_string(),
        package: Some(package.to_string()),
        title: title.to_string(),
    }
}

fn segments(pages: &[PageLocation]) -> Vec<Vec<&str>> {
    pages
        .iter()
        .map(|page| page.segments.iter().map(String::as_str).collect())
        .collect()
}

#[test]
fn each_preview_has_a_canvas_and_a_matrix_page_and_each_title_one_docs_page() {
    let pages = workshop_pages(&[
        listed("app--button--primary", "Forms/Button"),
        listed("app--button--ghost", "Forms/Button"),
        listed("app--card--plain", "Card"),
    ]);
    assert_eq!(
        segments(&pages),
        vec![
            vec!["preview", "app--button--primary"],
            vec!["matrix", "app--button--primary"],
            vec!["docs", "Forms", "Button"],
            vec!["preview", "app--button--ghost"],
            vec!["matrix", "app--button--ghost"],
            vec!["preview", "app--card--plain"],
            vec!["matrix", "app--card--plain"],
            vec!["docs", "Card"],
        ]
    );
    assert!(pages.iter().all(|page| page.locale.is_none()));
}

#[test]
fn a_docs_page_is_written_as_the_workshop_writes_its_title() {
    let pages = workshop_pages(&[listed("a", " Forms / Text field /"), listed("b", " / ")]);
    assert_eq!(
        segments(&pages),
        vec![
            vec!["preview", "a"],
            vec!["matrix", "a"],
            vec!["docs", "Forms", "Text field"],
            vec!["preview", "b"],
            vec!["matrix", "b"],
        ]
    );
}

#[test]
fn a_listing_reads_back_what_it_wrote() {
    let previews = vec![from_package("app", "app--card--plain", "Card")];
    let json = serde_json::to_string(&previews).unwrap();
    assert_eq!(
        json,
        r#"[{"id":"app--card--plain","package":"app","title":"Card"}]"#
    );
    assert_eq!(
        serde_json::from_str::<Vec<ListedPreview>>(&json).unwrap(),
        previews
    );
}

#[test]
fn a_title_is_cut_into_trimmed_groups_and_has_one_canonical_form() {
    for (title, path) in [
        ("Forms / Button", vec!["Forms", "Button"]),
        ("Forms/Button", vec!["Forms", "Button"]),
        ("  Forms  /  Text field  ", vec!["Forms", "Text field"]),
        ("Formulários / Botão ñ", vec!["Formulários", "Botão ñ"]),
        ("100% / a?b#c", vec!["100%", "a?b#c"]),
        (" / ", vec![]),
    ] {
        assert_eq!(title_path(title).collect::<Vec<_>>(), path, "{title}");
        assert_eq!(docs_key(None, title), path.join("/"), "{title}");
    }
}

#[test]
fn a_listing_that_names_no_package_reads_as_one_whose_package_is_unknown() {
    let previews: Vec<ListedPreview> =
        serde_json::from_str(r#"[{"id":"app--card--plain","title":"Card"}]"#).unwrap();
    assert_eq!(previews, vec![listed("app--card--plain", "Card")]);
}

#[test]
fn a_docs_page_stands_under_the_package_of_its_previews() {
    let pages = workshop_pages(&[
        from_package("app", "app--button--primary", "Inputs/Button"),
        from_package(
            "telar-components",
            "telar_components--button--primary",
            "Inputs/Button",
        ),
        from_package("app", "app--blank--plain", " / "),
    ]);
    let docs: Vec<Vec<&str>> = segments(&pages)
        .into_iter()
        .filter(|page| page[0] == "docs")
        .collect();
    assert_eq!(
        docs,
        vec![
            vec!["docs", "app", "Inputs", "Button"],
            vec!["docs", "telar-components", "Inputs", "Button"],
        ]
    );
    assert_eq!(
        docs_key(Some("app"), "Inputs / Button"),
        "app/Inputs/Button"
    );
    assert_eq!(docs_key(Some("app"), " / "), "");
}

#[test]
fn a_docs_page_keeps_spaces_and_non_ascii_inside_its_segments() {
    let pages = workshop_pages(&[listed("a", "Forms / Botão ñ / 100%")]);
    assert_eq!(
        segments(&pages)[2],
        vec!["docs", "Forms", "Botão ñ", "100%"]
    );
}

#[test]
fn a_booting_session_names_its_process_and_a_serving_one_its_address() {
    assert_eq!(starting_server_line(4242), "starting 4242");
    assert_eq!(
        parse_server_file("starting 4242\n"),
        Some(ServerFile::Starting { pid: 4242 })
    );
    assert_eq!(
        parse_server_file("http://localhost:8081/\n"),
        Some(ServerFile::Serving("http://localhost:8081/".to_string()))
    );
}

#[test]
fn a_server_file_that_says_nothing_usable_is_not_parsed() {
    assert_eq!(parse_server_file(""), None);
    assert_eq!(parse_server_file("\n"), None);
    assert_eq!(parse_server_file("starting soon"), None);
}

/// A rustc code frame is mostly `|`, so a separator standing in for line breaks would cut it apart at every gutter.
#[test]
fn a_code_frame_survives_the_hot_reload_channel() {
    let frame =
        "error: mismatched types\n --> src/home.rsx:4\n  |\n4 | text \"{n}\" size:no\n  |\n";
    let escaped = escape_lines(frame);
    assert!(
        !escaped.contains('\n'),
        "the wire carries one line per event"
    );
    assert_eq!(unescape_lines(&escaped), frame);
}

/// A backslash in the message (a Windows path, an escaped quote rustc quoted back) is not a line break.
#[test]
fn a_literal_backslash_is_not_read_as_an_escape() {
    let message = "cannot find `C:\\src\\home.rsx`";
    assert_eq!(unescape_lines(&escape_lines(message)), message);
}

fn reply(library: &str, outcome: HotOutcome) -> HotReply {
    HotReply {
        library: library.to_owned(),
        outcome,
    }
}

#[test]
fn each_reload_reply_survives_the_channel_as_one_line_naming_its_library() {
    let library = "C:\\target\\debug\\app:\tdev.dll";
    let replies = [
        reply(library, HotOutcome::Loaded),
        reply(
            library,
            HotOutcome::Refused("it was built against another telar\nrestart the session".into()),
        ),
        reply(
            library,
            HotOutcome::Panicked("panicked at src/app.rs:4:9:\n\tno assets".into()),
        ),
        reply(
            library,
            HotOutcome::Unreadable(
                "answered in bytes this host cannot read:\nunknown Role tag 48".into(),
            ),
        ),
    ];
    for reply in replies {
        let line = reply.line();
        assert!(!line.contains('\n'), "one line per reply: {line:?}");
        assert_eq!(HotReply::parse(&line), Some(reply));
    }
}

#[test]
fn each_hot_event_survives_the_channel_as_one_line() {
    let events = [
        HotEvent::Reload(PathBuf::from("/t/debug/libapp.so")),
        HotEvent::Reload(PathBuf::from("/t/odd\nerr:forged\\dir/libapp.so")),
        HotEvent::Reload(PathBuf::from("/t/odd\rdir/libapp.so ")),
        HotEvent::BuildFailed(platform_core::build_report::BuildReport {
            errors: vec![platform_core::build_report::BuildError {
                message: "expected `;`".into(),
                at: Some(platform_core::build_report::SourceSpot {
                    file: "src/app.rsx".into(),
                    line: 4,
                    columns: Some(9..10),
                }),
                excerpt: Some(platform_core::build_report::SourceExcerpt {
                    first_line: 3,
                    lines: vec!["let x = 1".into(), "\terr:forged".into()],
                }),
                notes: vec![platform_core::build_report::BuildNote {
                    kind: platform_core::build_report::NoteKind::Help,
                    message: "add `;`\nhere".into(),
                }],
            }],
            text: "error: expected `;`\n --> src/app.rsx:4".into(),
        }),
        HotEvent::Goto("/preview/demo--card--a?args=label:%22Hi%22".into()),
        HotEvent::Goto("/preview/a\nfocus".into()),
        HotEvent::Focus,
        HotEvent::Building,
    ];
    for event in events {
        let line = event.line().expect("a text path has a line");
        assert!(!line.contains(['\n', '\r']), "one line per event: {line:?}");
        assert_eq!(HotEvent::parse(&line), Some(event));
    }
}

#[test]
fn an_open_request_survives_the_channel_as_one_line() {
    let request = HotRequest::Open(SourceSpot {
        file: "src/odd\nname.rsx".into(),
        line: 12,
        columns: Some(9..14),
    });
    let line = request.line();
    assert!(!line.contains(['\n', '\r']), "{line:?}");
    assert_eq!(HotRequest::parse(&line), Some(request));
    assert_eq!(HotRequest::parse("loaded:/t/libapp.so"), None);
}

#[test]
fn a_line_with_no_known_prefix_is_no_hot_event() {
    assert_eq!(HotEvent::parse("/target/debug/libapp.so"), None);
    assert_eq!(HotEvent::parse("focus now"), None);
    assert_eq!(HotEvent::parse(HOT_REPLIES_LINE), None);
}

#[cfg(unix)]
#[test]
fn a_reload_of_a_path_that_is_not_text_is_an_error() {
    use std::os::unix::ffi::OsStringExt;
    let path = PathBuf::from(std::ffi::OsString::from_vec(b"/t/\xff/libapp.so".to_vec()));
    assert_eq!(
        HotEvent::Reload(path.clone()).line(),
        Err(NonUtf8Path(path))
    );
}

#[test]
fn a_line_that_is_no_reply_is_not_read_as_one() {
    assert_eq!(HotReply::parse(HOT_REPLIES_LINE), None);
    assert_eq!(HotReply::parse("loaded"), None, "a reply of version 1");
    assert_eq!(HotReply::parse("refused:/t/libapp.so"), None, "no reason");
    assert_eq!(HotReply::parse("loaded:/t/libapp.so\tmore"), None);
    assert_eq!(HotReply::parse("hot:/t/libapp.so"), None);
}

#[test]
fn every_renderer_backend_reads_back_from_its_own_spelling() {
    for backend in RendererBackend::ALL {
        assert_eq!(RendererBackend::parse(backend.as_str()), Ok(backend));
    }
}

#[test]
fn an_unknown_renderer_backend_is_refused_with_the_choices() {
    let error = RendererBackend::parse("gpu").expect_err("not a backend");
    assert_eq!(
        error.to_string(),
        "unknown value `gpu`, expected `auto`, `hardware` or `software`"
    );
}

#[test]
fn a_build_names_each_renderer_backend_by_its_spelling_and_no_other() {
    const NAMED: Option<RendererBackend> = RendererBackend::named("software");
    assert_eq!(NAMED, Some(RendererBackend::Software));
    for backend in RendererBackend::ALL {
        assert_eq!(RendererBackend::named(backend.as_str()), Some(backend));
    }
    assert_eq!(RendererBackend::named("soft"), None);
    assert_eq!(RendererBackend::named("Software"), None);
}

#[test]
fn every_frontend_reads_back_from_its_own_spelling() {
    for frontend in Frontend::ALL {
        assert_eq!(Frontend::parse(frontend.as_str()), Ok(frontend));
    }
}

#[test]
fn an_unknown_frontend_is_refused_with_the_choices() {
    let error = Frontend::parse("tty").expect_err("not a frontend");
    assert_eq!(
        error.to_string(),
        "unknown value `tty`, expected `desktop` or `tui`"
    );
}

#[test]
fn the_renderer_backend_var_names_the_same_variable_as_its_literal() {
    assert_eq!(RENDERER_BACKEND_VAR, crate::renderer_backend_var!());
}

fn read_back(window: &WindowSection) -> Result<WindowSection, EnvError> {
    let env = dev_window_env(window);
    dev_window_from_env(|name| {
        env.iter()
            .find(|(var, _)| *var == name)
            .map(|(_, value)| value.clone())
    })
}

#[test]
fn a_dev_window_with_every_key_set_reads_back_from_its_env_vars() {
    let window = WindowSection {
        title: Some("dev, with a comma".to_string()),
        width: Some(1024),
        height: Some(0),
        decorations: Some(false),
        resizable: Some(true),
        transparent: Some(false),
        fullscreen: Some(FullscreenMode::Borderless),
        position: Some(WindowPosition::At(-10, 20)),
    };
    assert_eq!(read_back(&window), Ok(window));
}

#[test]
fn a_dev_window_with_no_key_set_sets_no_env_var() {
    assert_eq!(dev_window_env(&WindowSection::default()), Vec::new());
    assert_eq!(
        read_back(&WindowSection::default()),
        Ok(WindowSection::default())
    );
}

#[test]
fn every_fullscreen_mode_reads_back_from_its_env_var() {
    for mode in FullscreenMode::ALL {
        let window = WindowSection {
            fullscreen: Some(mode),
            ..WindowSection::default()
        };
        assert_eq!(read_back(&window), Ok(window));
    }
}

#[test]
fn every_kind_of_window_position_reads_back_from_its_env_var() {
    for position in [
        WindowPosition::Centered,
        WindowPosition::At(0, 0),
        WindowPosition::At(i32::MIN, i32::MAX),
    ] {
        let window = WindowSection {
            position: Some(position),
            ..WindowSection::default()
        };
        assert_eq!(read_back(&window), Ok(window));
    }
}

#[test]
fn an_unreadable_dev_window_var_is_an_error_naming_the_var_and_the_choices() {
    for (var, value, expected) in [
        (
            DEV_WINDOW_FULLSCREEN_VAR,
            "Borderless",
            "`disabled`, `borderless` or `exclusive`",
        ),
        (DEV_WINDOW_POSITION_VAR, "10 20", "`centered` or `<x>,<y>`"),
        (DEV_WINDOW_RESIZABLE_VAR, "yes", "`1` or `0`"),
        (DEV_WINDOW_WIDTH_VAR, "-1", "a whole number of pixels"),
    ] {
        let error = dev_window_from_env(|name| (name == var).then(|| value.to_string()))
            .expect_err("an unreadable value is refused, not dropped");
        assert_eq!(
            error.to_string(),
            format!("{var}: unknown value `{value}`, expected {expected}")
        );
    }
}
