use super::*;

/// A text arriving in a log, and what a reader is told of it a frame at a time.
struct Told {
    shown: Shown,
    written: RwSignal<String>,
    arriving: RwSignal<bool>,
    last: Option<telar::Utterance>,
}

impl Told {
    fn new(written: &str) -> Self {
        let (written, arriving) = (signal(written.to_owned()), signal(true));
        let props = MarkdownProps::props()
            .source(written.read_only())
            .streaming(arriving.read_only())
            .announced(true);
        Self {
            shown: Shown::new(props.build()),
            written,
            arriving,
            last: None,
        }
    }

    /// What is said in the frame that follows.
    fn frame(&mut self) -> Option<String> {
        telar::testing::settle_motion();
        self.shown.settle();
        let mut statuses = self.shown.all(Role::Status).into_iter();
        let status = statuses.rfind(|status| status.utterance.is_some())?;
        let is_new = status.utterance != self.last;
        self.last = status.utterance;
        is_new.then_some(status.name)
    }

    fn write(&mut self, more: &str) -> Option<String> {
        self.written.update(|written| written.push_str(more));
        self.frame()
    }

    fn end(&mut self) -> Option<String> {
        self.arriving.set(false);
        self.frame()
    }
}

#[test]
fn each_paragraph_is_said_once_as_it_settles_whatever_the_pieces_it_came_in() {
    let reply = "One *two* three.\n\nFour[^a] five.\n\nSix.\n";
    for size in [1, 3, 7] {
        let mut told = Told::new("");
        let mut said = Vec::new();
        let letters: Vec<char> = reply.chars().collect();
        for piece in letters.chunks(size) {
            said.extend(told.write(&piece.iter().collect::<String>()));
        }
        said.extend(told.end());
        assert_eq!(said, ["One two three.", "Four[^a] five.", "Six."], "{size}");
        assert_eq!(told.frame(), None);
    }
}

#[test]
fn what_settles_in_one_frame_is_said_together() {
    let mut told = Told::new("");
    told.written.set("# Plan\n\nFirst".to_owned());
    told.written.set("# Plan\n\nFirst this\n\nThen".to_owned());
    told.arriving.set(false);
    assert_eq!(told.frame().as_deref(), Some("Plan. First this. Then"));
}

#[test]
fn code_and_tables_are_said_by_their_size() {
    let mut told = Told::new("");
    let first = told.write("```rust\nlet a = 1;\nlet b = 2;\n```\n\n```\nls\n```\n\n| a | b |\n| - | - |\n| 1 | 2 |\n| 3 | 4 |\n| 5 | 6 |\n\n> [!WARNING]\n> Hot\n\n- One\n- Two\n");
    let said: Vec<String> = first.into_iter().chain(told.end()).collect();
    assert_eq!(
        said.join(". "),
        "rust code, 2 lines. Code, 1 line. Table, 2 columns, 3 rows. Warning. Hot. One. Two"
    );
}

#[test]
fn a_text_whole_when_it_is_drawn_is_only_there_to_be_read() {
    let source = signal(String::from("Already here.\n"));
    let props = MarkdownProps::props()
        .source(source.read_only())
        .announced(true);
    let shown = Shown::new(props.build());
    let said = || {
        telar::testing::settle_motion();
        shown.settle();
        shown.all(Role::Status).pop().expect("a status").name
    };
    assert_eq!(said(), "");
    source.set("Already here.\n\nAnd more.\n".to_owned());
    assert_eq!(said(), "And more.");
}

#[test]
fn what_is_still_arriving_is_silent() {
    let (written, arriving) = (signal(String::from("One")), signal(true));
    let shown = Shown::arriving(written, arriving);
    let is_silent = || {
        let heard = shown.heard();
        let words = heard.iter().find(|node| node.name.starts_with("One"));
        words.expect("the words are drawn").silent
    };
    assert!(is_silent());
    assert!(
        shown.all(Role::Status).is_empty(),
        "nothing says it unless it is asked for"
    );
    arriving.set(false);
    shown.settle();
    assert!(!is_silent());
}
