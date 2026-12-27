use telar::backend::SourceSpot;

pub const HANDLE_CODE: &str = "\
pub fn resize(frame: &mut Frame, drag: &Drag) {
    frame.size = (frame.size + drag.step).round();
}";

pub const REFUSED_ARGUMENTS: &str = "{ \"path\": \"src/handles.rs\", \"lines\": \"two\" }";
pub const ARGUMENTS: &str = "\
{
  \"path\": \"src/handles.rs\",
  \"find\": \"frame.size + drag.step\",
  \"replace\": \"drag.start_size + drag.offset\"
}";
pub const RESULT: &str = "Replaced 1 of 1 in src/handles.rs";

pub const COMMAND: &str = "cargo build --release";
pub const COMMAND_OUTPUT: [&str; 9] = [
    "\u{1b}[32m   Compiling\u{1b}[0m geometry v0.4.0",
    "\u{1b}[32m   Compiling\u{1b}[0m layers v0.4.0",
    "\u{1b}[32m   Compiling\u{1b}[0m handles v0.4.0",
    "\u{1b}[33mwarning\u{1b}[0m: unused variable: `step`",
    "  --> src/handles.rs:42:9",
    "\u{1b}[32m   Compiling\u{1b}[0m panels v0.4.0",
    "\u{1b}[32m   Compiling\u{1b}[0m editor v0.4.0",
    "\u{1b}[31merror\u{1b}[0m: could not write `target/release/editor`",
    "exit code 1",
];

pub const SITES: [&str; 3] = ["guide.atlas.example", "drag.example", "rounding.example"];

#[derive(Debug, PartialEq)]
pub struct Source {
    pub title: &'static str,
    pub site: &'static str,
    pub address: &'static str,
}

pub const SOURCES: [Source; 3] = [
    Source {
        title: "Handles",
        site: "guide.atlas.example",
        address: "https://guide.atlas.example/handles",
    },
    Source {
        title: "Dragging without drift",
        site: "drag.example",
        address: "https://drag.example/drift",
    },
    Source {
        title: "When to round",
        site: "rounding.example",
        address: "https://rounding.example/when",
    },
];

#[derive(Debug, PartialEq)]
pub struct Case {
    pub name: &'static str,
    pub failure: Option<Failure>,
}

#[derive(Debug, PartialEq)]
pub struct Failure {
    pub message: &'static str,
    pub frames: &'static [Frame],
}

#[derive(Debug, PartialEq)]
pub struct Frame {
    pub function: &'static str,
    pub file: &'static str,
    pub line: u32,
    pub is_own: bool,
}

impl Frame {
    pub fn place(&self) -> String {
        format!("{}:{}", self.file, self.line)
    }

    pub fn spot(&self) -> SourceSpot {
        SourceSpot {
            file: self.file.to_owned(),
            line: self.line,
            columns: None,
        }
    }
}

impl Failure {
    pub fn written(&self) -> String {
        let frames = self.frames.iter();
        let frames = frames.map(|frame| format!("  at {} ({})", frame.function, frame.place()));
        let lines = std::iter::once(self.message.to_owned()).chain(frames);
        lines.collect::<Vec<_>>().join("\n")
    }
}

#[derive(Debug, PartialEq)]
pub struct Suite {
    pub file: &'static str,
    pub cases: &'static [Case],
}

impl Suite {
    pub fn failed(&self) -> usize {
        let failed = self.cases.iter().filter(|case| case.failure.is_some());
        failed.count()
    }
}

const fn passes(name: &'static str) -> Case {
    Case {
        name,
        failure: None,
    }
}

pub const SUITES: [Suite; 2] = [
    Suite {
        file: "src/handles.test.rs",
        cases: &[
            passes("a drag keeps the size it began with"),
            passes("a turned frame resizes along its own edge"),
            Case {
                name: "a frame drawn at half a pixel is rounded once",
                failure: Some(Failure {
                    message: "assertion failed: left is 101 px, right is 100 px",
                    frames: &[
                        Frame {
                            function: "handles::drawn",
                            file: "src/handles.rs",
                            line: 48,
                            is_own: true,
                        },
                        Frame {
                            function: "handles::tests::rounded_once",
                            file: "src/handles.test.rs",
                            line: 31,
                            is_own: true,
                        },
                        Frame {
                            function: "core::ops::function::FnOnce::call_once",
                            file: "library/core/src/ops/function.rs",
                            line: 250,
                            is_own: false,
                        },
                        Frame {
                            function: "test::run_test",
                            file: "library/test/src/lib.rs",
                            line: 632,
                            is_own: false,
                        },
                    ],
                }),
            },
        ],
    },
    Suite {
        file: "src/layers.test.rs",
        cases: &[
            passes("a group moves with what it holds"),
            passes("a locked layer stays where it is"),
        ],
    },
];

pub fn cases() -> usize {
    SUITES.iter().map(|suite| suite.cases.len()).sum()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Added,
    Edited,
    Removed,
}

#[derive(Debug, PartialEq)]
pub struct ChangedFile {
    pub path: &'static str,
    pub change: Change,
    pub counts: &'static str,
    pub code: &'static str,
    pub added: &'static [u32],
    pub removed: &'static [u32],
}

pub const CHANGED: [ChangedFile; 3] = [
    ChangedFile {
        path: "src/handles.rs",
        change: Change::Edited,
        counts: "+4 −1",
        code: "\
pub fn resize(frame: &mut Frame, drag: &Drag) {
    frame.size = (frame.size + drag.step).round();
    frame.size = drag.start_size + drag.offset;
}

pub fn drawn(frame: &Frame) -> Size {
    frame.size.round()
}",
        added: &[3, 6, 7, 8],
        removed: &[2],
    },
    ChangedFile {
        path: "src/handles.test.rs",
        change: Change::Added,
        counts: "+5",
        code: "\
#[test]
fn a_drag_keeps_the_size_it_began_with() {
    let frame = drag_by(40);
    assert_eq!(frame.width(), 140);
}",
        added: &[1, 2, 3, 4, 5],
        removed: &[],
    },
    ChangedFile {
        path: "src/rounding.rs",
        change: Change::Removed,
        counts: "−3",
        code: "\
pub fn settle(size: f32) -> f32 {
    size.round()
}",
        added: &[],
        removed: &[1, 2, 3],
    },
];

pub fn changed(path: &str) -> Option<&'static ChangedFile> {
    CHANGED.iter().find(|file| file.path == path)
}
