//! Commands as an application declares them: a set derived from an enum, and one written by hand for what is only known as the program runs.

use std::borrow::Cow;

use telar::{
    CommandSet, Commands, DeclaredCommand, KeySequence, Reactive, keys, locale_tag, set_locale,
    use_locale,
};

fn spoken(english: &str, spanish: &str) -> String {
    let is_spanish = use_locale().is_some_and(|locale| locale.to_string() == "es");
    if is_spanish { spanish } else { english }.to_owned()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Commands)]
#[commands(name = "editor")]
enum Edit {
    #[command(label = spoken("Save", "Guardar"), group = spoken("File", "Archivo"), keys("Mod+S", "F2"))]
    Save,
    #[command(label = "Zoom in", keys("Mod+="), unlisted("Mod+NumAdd"), repeats)]
    ZoomIn,
    #[command(label = "Go to line")]
    GoToLine,
}

#[test]
fn a_derived_set_says_of_each_command_what_was_declared() {
    assert_eq!(Edit::all(), [Edit::Save, Edit::ZoomIn, Edit::GoToLine]);
    let names: Vec<_> = Edit::all().iter().map(DeclaredCommand::name).collect();
    assert_eq!(
        names,
        ["editor.save", "editor.zoom_in", "editor.go_to_line"]
    );

    assert_eq!(Edit::Save.keys(), [keys!("Mod+S"), keys!("F2")]);
    assert!(Edit::Save.unlisted_keys().is_empty());
    assert_eq!(Edit::ZoomIn.keys(), [keys!("Mod+=")]);
    assert_eq!(Edit::ZoomIn.unlisted_keys(), [keys!("Mod+NumAdd")]);
    assert!(Edit::GoToLine.keys().is_empty());

    assert!(Edit::ZoomIn.repeats());
    assert!(!Edit::Save.repeats());
}

#[test]
fn a_command_s_words_follow_the_language_in_force() {
    set_locale(locale_tag!("en"));
    let label = Reactive::<String>::follow(|| Edit::Save.label());
    let group = Reactive::<Option<String>>::follow(|| Edit::Save.group());
    assert_eq!(label.get(), "Save");
    assert_eq!(group.get().as_deref(), Some("File"));

    set_locale(locale_tag!("es"));
    assert_eq!(label.get(), "Guardar");
    assert_eq!(group.get().as_deref(), Some("Archivo"));
    assert_eq!(Edit::Save.name(), "editor.save", "its name stays the same");
    assert_eq!(Edit::ZoomIn.group(), None, "and one with no group has none");
}

#[derive(Clone, Debug, PartialEq)]
struct Script {
    file: &'static str,
    keys: Option<KeySequence>,
}

impl DeclaredCommand for Script {
    fn name(&self) -> Cow<'static, str> {
        format!("script.{}", self.file).into()
    }

    fn label(&self) -> String {
        format!("Run {}", self.file)
    }

    fn keys(&self) -> Vec<KeySequence> {
        self.keys.iter().cloned().collect()
    }
}

#[test]
fn a_command_known_only_as_the_program_runs_says_as_much_as_it_has() {
    let bound = Script {
        file: "tidy",
        keys: KeySequence::parse("Mod+Alt+T").ok(),
    };
    let unbound = Script {
        file: "export",
        keys: None,
    };
    assert_eq!(bound.name(), "script.tidy");
    assert_eq!(bound.label(), "Run tidy");
    assert_eq!(bound.keys(), [keys!("Mod+Alt+T")]);
    assert!(unbound.keys().is_empty());
    assert_eq!(unbound.group(), None);
    assert!(!unbound.repeats());
}
