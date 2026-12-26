use super::*;

/// What is written after `[words](address)` alone in its paragraph.
fn told(words: &str, address: &str) -> Option<String> {
    let uri = Uri::parse(address).unwrap();
    elsewhere(words, 0..words.len(), &uri)
}

#[track_caller]
fn assert_told(words: &str, address: &str, place: &str) {
    assert_eq!(told(words, address).as_deref(), Some(place), "{words:?}");
}

#[test]
fn words_that_name_no_address_or_the_one_they_go_to_say_enough() {
    for (words, address) in [
        ("the guide", "https://example.com/guide"),
        ("Read this. Then that", "https://example.com"),
        ("version 1.2.3", "https://example.com"),
        ("example.com", "https://example.com/a?b.c#d.e"),
        ("Example.COM.", "http://www.example.com/"),
        (
            "https://www.example.com/index.html",
            "https://example.com:8080",
        ),
        ("https://intranet/x", "https://intranet/y"),
        ("see (example.com)", "https://example.com"),
        (
            "Someone@Example.com",
            "mailto:someone@example.com?subject=Hi",
        ),
        ("call us", "tel:+15550100"),
        ("192.168.0.1:80", "http://192.168.0.1/"),
    ] {
        assert_eq!(told(words, address), None, "{words:?}");
    }
}

#[test]
fn words_that_name_another_host_are_told_apart() {
    for words in [
        "bank.com",
        "https://bank.com/login",
        "HTTPS://BANK.COM",
        "www.bank.com",
        "go to bank.com now",
        "\"bank.com\"",
        "(bank.com)",
        "bank.com:443",
        "bank.com/evil.example",
        "evil.example.bank.com",
        "login.evil.example",
        "10.0.0.1",
        "localhost:3000",
        "someone@bank.com",
        "README.md",
        "evil.example or bank.com",
    ] {
        assert_told(words, "https://evil.example/bank.com", "evil.example");
    }
}

#[test]
fn a_name_before_a_host_does_not_pass_for_it() {
    let address = "https://bank.com@evil.example/";
    assert_told(address, address, "evil.example");
    assert_told("bank.com", address, "evil.example");
    assert_told(
        "bank.com",
        "https://bank.com:pass@evil.example",
        "evil.example",
    );
    assert_told(
        "evil.example",
        "https://bank.com%2F@evil.example",
        "evil.example",
    );
}

#[test]
fn a_host_is_read_as_a_browser_reads_it() {
    assert_told("bank.com", "https:evil.example", "evil.example");
    assert_told(
        "bank.com",
        "https:/\\evil.example\\@bank.com",
        "evil.example",
    );
    assert_told("bank.com", "https://%65vil.example", "evil.example");
    assert_told("bank.com", "https://evil.example?bank.com", "evil.example");
    assert_told("bank.com", "https://evil.example#@bank.com", "evil.example");
}

#[test]
fn letters_that_look_like_others_are_written_as_the_network_knows_them() {
    let homograph = "https://b%D0%B0nk.com/";
    assert_told("https://b\u{430}nk.com/", homograph, "xn--bnk-6cd.com");
    assert_told("bank.com", homograph, "xn--bnk-6cd.com");
    assert_told(
        "m\u{FC}nchen.de",
        "https://m%C3%BCnchen.de",
        "xn--mnchen-3ya.de",
    );
    assert_told(
        "\u{43F}\u{440}\u{430}\u{432}\u{434}\u{430}.\u{440}\u{444}",
        "https://%D0%BF%D1%80%D0%B0%D0%B2%D0%B4%D0%B0.%D1%80%D1%84",
        "xn--80aafi6cg.xn--p1ai",
    );
}

#[test]
fn letters_nobody_sees_hide_no_address() {
    for words in [
        "bank\u{200B}.com",
        "ba\u{AD}nk.c\u{2060}om",
        "bank\u{3002}com",
        "bank\u{2024}com",
        "\u{FF42}\u{FF41}\u{FF4E}\u{FF4B}\u{FF0E}\u{FF43}\u{FF4F}\u{FF4D}",
        "https:\u{2215}\u{2215}bank.com",
        "\u{2066}bank.com\u{2069}",
    ] {
        assert_told(words, "https://evil.example", "evil.example");
    }
}

#[test]
fn words_turned_around_are_never_taken_at_their_word() {
    assert_told("\u{202E}moc.knab", "https://evil.example", "evil.example");
    assert_told("\u{202E}knab eht", "https://evil.example", "evil.example");
}

#[test]
fn what_touches_a_link_is_read_with_it() {
    let uri = Uri::parse("https://evil.example").unwrap();
    let read = |text: &str, link: &str| {
        let start = text.find(link).unwrap();
        elsewhere(text, start..start + link.len(), &uri)
    };
    assert!(read("at bank.com now", ".com").is_some());
    assert!(read("at https://bank.com now", "bank").is_some());
    assert_eq!(read("bank.com is here", "here"), None);
    assert_eq!(read("bank.com, here", "here"), None);
}

#[test]
fn a_mailbox_or_a_number_is_told_whole() {
    assert_told(
        "help@bank.com",
        "mailto:help@evil.example?cc=a",
        "help@evil.example",
    );
    assert_told("bank.com", "mailto:help@evil.example", "help@evil.example");
    assert_told("bank.com", "tel:+15550100", "tel:+15550100");
}

#[test]
fn a_long_host_keeps_its_end() {
    let host = format!("bank.com.{}.evil.example", "a".repeat(60));
    let told = told("bank.com", &format!("https://{host}/")).unwrap();
    assert!(told.starts_with('\u{2026}') && told.ends_with(".evil.example"));
    assert!(told.chars().count() < 60, "{told}");
}

#[test]
fn any_words_and_any_address_are_read() {
    let words = [
        "",
        "%",
        "%f",
        "\u{FFFD}.\u{202E}",
        "a@",
        "@",
        "://",
        "...",
        "\u{1F600}.com",
        "[::1]",
    ];
    let addresses = [
        "https:",
        "https://",
        "https://@",
        "https://%",
        "https://%ff%fe.com",
        "https://[::1]:80/",
        "https://%E2%80%AE.com",
        "https://a%20b.com",
        "https://:80",
        "mailto:?",
        "x:y",
    ];
    for address in addresses {
        let Ok(uri) = Uri::parse(address) else {
            continue;
        };
        for words in words {
            if let Some(place) = elsewhere(words, 0..words.len(), &uri) {
                assert!(place.is_ascii() || place.contains('\u{2026}'), "{place:?}");
            }
        }
    }
}
