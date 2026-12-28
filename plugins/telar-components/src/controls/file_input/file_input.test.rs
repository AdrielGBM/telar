use std::collections::VecDeque;
use std::io;
use std::sync::{Arc, Mutex, Once};
use std::time::{Duration, Instant};

use telar::backend::drain_tasks;
use telar::files::{FileDialog, FileDialogs, PickedFile, PickedSource, Reply, set_file_dialogs};
use telar::testing::{Scoped, center, lay_out, press, release, route, scoped};
use telar::{AccessNode, ComponentList, Role, RwSignal, relayout_if_dirty, signal};

use crate::{FileInputProps, file_input};

static ANSWERS: Mutex<VecDeque<Vec<(&'static str, u64)>>> = Mutex::new(VecDeque::new());
static ASKED: Mutex<Vec<bool>> = Mutex::new(Vec::new());
static CHOOSER: Once = Once::new();

struct Blank;

impl PickedSource for Blank {
    fn read(&self, reply: Reply<io::Result<Vec<u8>>>) {
        reply(Ok(Vec::new()));
    }
}

fn picked(name: &str, size: u64) -> PickedFile {
    PickedFile::new(name, Some(size), Arc::new(Blank))
}

/// A chooser that answers each request with the next of [`ANSWERS`], recording whether it was asked for several files.
struct Scripted;

impl FileDialogs for Scripted {
    fn open(&self, _request: FileDialog, multiple: bool, reply: Reply<Vec<PickedFile>>) {
        ASKED.lock().unwrap().push(multiple);
        let answer = ANSWERS.lock().unwrap().pop_front().unwrap_or_default();
        reply(
            answer
                .into_iter()
                .map(|(name, size)| picked(name, size))
                .collect(),
        );
    }

    fn open_folder(&self, _request: FileDialog, reply: Reply<Option<std::path::PathBuf>>) {
        reply(None);
    }

    fn save(&self, _request: FileDialog, _contents: Vec<u8>, reply: Reply<bool>) {
        reply(false);
    }
}

struct Mounted {
    tree: Scoped<ComponentList>,
    value: RwSignal<Vec<PickedFile>>,
}

impl Mounted {
    fn new(multiple: bool, holding: Vec<PickedFile>) -> Self {
        CHOOSER.call_once(|| set_file_dialogs(Arc::new(Scripted)));
        crate::test_support::fresh_layout_runtime();
        telar::backend::set_system_preferences(telar::SystemPreferences::headless());
        telar::set_locale("en".parse().unwrap());
        let value = signal(holding);
        let tree = scoped(|| {
            let props = FileInputProps::props()
                .label("Attachments")
                .value(value)
                .multiple(multiple)
                .build();
            let item = file_input(props).unwrap();
            lay_out(item.layout_node(), 800.0, 600.0);
            ComponentList::new(item)
        });
        Self { tree, value }
    }

    fn nodes(&mut self) -> Vec<AccessNode> {
        relayout_if_dirty();
        telar::inspect::snapshot(&self.tree.commands())
    }

    fn read_as(&mut self, role: Role) -> Vec<String> {
        self.nodes()
            .into_iter()
            .filter(|node| node.role == role)
            .map(|node| node.name)
            .collect()
    }

    fn buttons(&mut self) -> Vec<String> {
        self.read_as(Role::Button)
    }

    fn says(&mut self, text: &str) -> bool {
        relayout_if_dirty();
        self.tree.commands().iter().any(|command| {
            matches!(command, telar::DrawCommand::Text { text: drawn, .. } if drawn.contains(text))
        })
    }

    fn click(&mut self, name: &str) {
        let node = self
            .nodes()
            .into_iter()
            .find(|node| node.role == Role::Button && node.name == name)
            .unwrap_or_else(|| panic!("no button named {name}"));
        let (x, y) = center(node.rect);
        route(&mut self.tree, &press(x, y));
        route(&mut self.tree, &release(x, y));
    }

    fn pick(&mut self, button: &str, answer: Vec<(&'static str, u64)>) {
        let before = ASKED.lock().unwrap().len();
        ANSWERS.lock().unwrap().push_back(answer);
        self.click(button);
        let deadline = Instant::now() + Duration::from_secs(5);
        while ASKED.lock().unwrap().len() == before && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(20));
        drain_tasks();
    }

    fn names(&self) -> Vec<String> {
        self.value
            .with(|files| files.iter().map(|file| file.name().to_string()).collect())
    }
}

/// An empty field says no file is chosen and offers only the button that opens the picker; a file picked into it is named in its frame, with a button that clears it.
#[test]
fn a_file_picked_is_named_in_the_frame_and_can_be_cleared() {
    let mut mounted = Mounted::new(false, Vec::new());
    assert!(mounted.says("No file chosen"));
    assert_eq!(mounted.buttons(), ["Choose file"]);
    mounted.pick("Choose file", vec![("report.pdf", 48_200)]);
    assert_eq!(mounted.names(), ["report.pdf"]);
    assert!(mounted.says("report.pdf"));
    assert_eq!(mounted.buttons(), ["Clear", "Choose file"]);
    mounted.click("Clear");
    assert!(mounted.names().is_empty());
    assert!(mounted.says("No file chosen"));
}

/// Canceling the picker leaves what the field held.
#[test]
fn canceling_the_picker_keeps_what_was_held() {
    let mut mounted = Mounted::new(false, vec![picked("notes.txt", 10)]);
    mounted.pick("Choose file", Vec::new());
    assert_eq!(mounted.names(), ["notes.txt"]);
}

/// A field of several files asks the picker for several, replaces what it held with what was picked, counts them in its frame and lists each, a reader hearing an item of a list named by its file, with its size and a button that removes it alone.
#[test]
fn several_files_are_listed_with_their_sizes_and_removed_one_at_a_time() {
    let mut mounted = Mounted::new(true, vec![picked("old.png", 5)]);
    mounted.pick(
        "Choose files",
        vec![("cover.png", 812), ("draft.docx", 2_450_000)],
    );
    assert_eq!(ASKED.lock().unwrap().last(), Some(&true));
    assert_eq!(mounted.names(), ["cover.png", "draft.docx"]);
    assert!(mounted.says("2 files"));
    assert!(mounted.says("1 KB"));
    assert!(mounted.says("2.5 MB"));
    assert_eq!(mounted.read_as(Role::List).len(), 1);
    assert_eq!(mounted.read_as(Role::ListItem), ["cover.png", "draft.docx"]);
    mounted.click("Remove cover.png");
    assert_eq!(mounted.names(), ["draft.docx"]);
    assert_eq!(mounted.read_as(Role::ListItem), ["draft.docx"]);
    assert!(!mounted.buttons().contains(&"Remove cover.png".to_string()));
}
