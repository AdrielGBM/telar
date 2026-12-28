use std::cell::Cell;

use platform_core::NamedKey;
use test_generated::{Just, Strategy, any, collection, law, prop_oneof};
use unicode_segmentation::UnicodeSegmentation;

use super::tests::field;
use super::*;
use crate::Input;

const CASES: u32 = 1_000;
/// Pieces that join what stands around them: marks, halves of a flag, parts of a joined emoji, letters read right to left.
const PIECES: [&str; 14] = [
    "a",
    "Z",
    "7",
    " ",
    ".",
    "ñ",
    "e\u{301}",
    "\u{301}",
    "\u{1f1ea}",
    "\u{1f1f8}",
    "👩",
    "\u{200d}",
    "💻",
    "שלום",
];

#[derive(Clone, Copy, Debug)]
enum Step {
    Type(usize),
    Paste(usize, usize),
    Cluster(TextWay, bool),
    Word(TextWay, bool),
    Edge(TextWay, bool),
    All,
    Delete(TextWay),
    DeleteWord(TextWay),
}

/// The text with its caret and where a selection was begun, as a field of one line is understood to hold them.
#[derive(Clone, Debug, Default, PartialEq)]
struct Model {
    text: String,
    caret: usize,
    anchor: Option<usize>,
}

/// Where a caret may stand in `text`, from its start to its end.
fn stands(text: &str) -> Vec<usize> {
    let clusters = text.grapheme_indices(true).map(|(at, _)| at);
    clusters.chain([text.len()]).collect()
}

fn next(text: &str, at: usize, way: TextWay) -> usize {
    let stands = stands(text);
    let found = match way {
        TextWay::Back => stands.iter().rev().find(|&&stand| stand < at),
        TextWay::On => stands.iter().find(|&&stand| stand > at),
    };
    *found.unwrap_or(&at)
}

fn end(text: &str, way: TextWay) -> usize {
    match way {
        TextWay::Back => 0,
        TextWay::On => text.len(),
    }
}

impl Model {
    fn selected(&self) -> Option<Range<usize>> {
        let anchor = self.anchor.filter(|&anchor| anchor != self.caret)?;
        Some(anchor.min(self.caret)..anchor.max(self.caret))
    }

    /// Puts `with` in place of `gone`; the caret stands after what was put, past whatever joined it.
    fn put(&mut self, gone: Range<usize>, with: &str) {
        let at = gone.start + with.len();
        self.text.replace_range(gone, with);
        let after = stands(&self.text).into_iter().find(|&stand| stand >= at);
        self.caret = after.expect("the text ends somewhere");
        self.anchor = None;
    }

    fn put_at_caret(&mut self, with: &str) {
        self.put(self.selected().unwrap_or(self.caret..self.caret), with);
    }

    fn go(&mut self, to: usize, extending: bool) {
        self.anchor = extending
            .then(|| self.anchor.unwrap_or(self.caret))
            .filter(|&anchor| anchor != to);
        self.caret = to;
    }

    /// `word` is where a move by word goes, which the field answers and is held to land on past the caret.
    fn apply(&mut self, step: Step, word: usize) {
        match step {
            Step::Type(piece) => {
                let typed = PIECES[piece].chars().next();
                self.put_at_caret(&typed.expect("no piece is empty").to_string());
            }
            Step::Paste(one, other) => {
                self.put_at_caret(&[PIECES[one], PIECES[other]].concat());
            }
            Step::Cluster(way, false) if self.selected().is_some() => {
                let selected = self.selected().expect("just seen");
                self.go(
                    match way {
                        TextWay::Back => selected.start,
                        TextWay::On => selected.end,
                    },
                    false,
                );
            }
            Step::Cluster(way, extending) => {
                self.go(next(&self.text, self.caret, way), extending);
            }
            Step::Word(_, extending) => self.go(word, extending),
            Step::Edge(way, extending) => self.go(end(&self.text, way), extending),
            Step::All => {
                self.anchor = (!self.text.is_empty()).then_some(0);
                self.caret = self.text.len();
            }
            Step::Delete(_) | Step::DeleteWord(_) if self.selected().is_some() => {
                self.put_at_caret("");
            }
            Step::Delete(way) => self.take_to(next(&self.text, self.caret, way)),
            Step::DeleteWord(_) => self.take_to(word),
        }
    }

    fn take_to(&mut self, far: usize) {
        if far != self.caret {
            self.put(far.min(self.caret)..far.max(self.caret), "");
        }
    }
}

fn press(input: &mut Input, step: Step) {
    let mut modifiers = ModifiersState::default();
    let arrow = |way| match way {
        TextWay::Back => NamedKey::ArrowLeft,
        TextWay::On => NamedKey::ArrowRight,
    };
    let deletion = |way| match way {
        TextWay::Back => NamedKey::Backspace,
        TextWay::On => NamedKey::Delete,
    };
    let key = match step {
        Step::Type(piece) => Key::Char(PIECES[piece].chars().next().expect("a character")),
        Step::Paste(one, other) => {
            input.editor.paste(&[PIECES[one], PIECES[other]].concat());
            return;
        }
        Step::Cluster(way, extending) => {
            modifiers.is_shift = extending;
            Key::Named(arrow(way))
        }
        Step::Word(way, extending) => {
            modifiers = word_modifier();
            modifiers.is_shift = extending;
            Key::Named(arrow(way))
        }
        Step::Edge(way, extending) => {
            modifiers.is_shift = extending;
            Key::Named(match way {
                TextWay::Back => NamedKey::Home,
                TextWay::On => NamedKey::End,
            })
        }
        Step::All => {
            modifiers = keyboard_convention().primary();
            Key::Char('a')
        }
        Step::Delete(way) => Key::Named(deletion(way)),
        Step::DeleteWord(way) => {
            modifiers = word_modifier();
            Key::Named(deletion(way))
        }
    };
    input
        .editor
        .edit(&KeyPress::typed(key.clone()).with_modifiers(modifiers));
}

fn word_modifier() -> ModifiersState {
    let mac = keyboard_convention() == KeyboardConvention::Mac;
    ModifiersState {
        is_alt: mac,
        is_ctrl: !mac,
        ..ModifiersState::default()
    }
}

fn held(input: &Input) -> Model {
    let text = input.editor.value.peek();
    let selected = input.editor.selection(&text);
    let caret = input.editor.caret_at(&text);
    let anchor = selected.map(|(from, to)| if from == caret { to } else { from });
    Model {
        text,
        caret,
        anchor,
    }
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let piece = || 0..PIECES.len();
    let way = || prop_oneof![Just(TextWay::Back), Just(TextWay::On)];
    let step = prop_oneof![
        6 => piece().prop_map(Step::Type),
        3 => (piece(), piece()).prop_map(|(one, other)| Step::Paste(one, other)),
        5 => (way(), any::<bool>()).prop_map(|(way, extending)| Step::Cluster(way, extending)),
        2 => (way(), any::<bool>()).prop_map(|(way, extending)| Step::Word(way, extending)),
        1 => (way(), any::<bool>()).prop_map(|(way, extending)| Step::Edge(way, extending)),
        1 => Just(Step::All),
        2 => way().prop_map(Step::Delete),
        1 => way().prop_map(Step::DeleteWord),
    ];
    collection::vec(step, 1..24)
}

#[test]
fn a_field_holds_what_a_string_with_a_caret_does_after_the_same_keys() {
    law(CASES, steps(), |steps| {
        let (mut input, _, _built) = field("", 400.0, std::convert::identity);
        let mut model = Model::default();
        for step in steps {
            let word = match step {
                Step::Word(way, _) | Step::DeleteWord(way) => {
                    let to = input.editor.word_edge(&model.text, model.caret, way);
                    assert!(stands(&model.text).contains(&to), "{to} splits a cluster");
                    let gone = match way {
                        TextWay::Back => to < model.caret,
                        TextWay::On => to > model.caret,
                    };
                    let there = model.caret == end(&model.text, way);
                    assert!(gone || there, "a move by word stays at {to}");
                    match (step, model.selected()) {
                        (Step::Word(_, false), Some(selected)) => {
                            let edge = match way {
                                TextWay::Back => selected.start,
                                TextWay::On => selected.end,
                            };
                            input.editor.word_edge(&model.text, edge, way)
                        }
                        _ => to,
                    }
                }
                _ => 0,
            };
            press(&mut input, step);
            model.apply(step, word);
            assert_eq!(held(&input), model, "after {step:?}");
        }
        input.editor.view();
    });
}

#[test]
#[should_panic(expected = "does not hold for this input")]
fn a_model_that_steps_by_character_is_refuted() {
    law(CASES, steps(), |steps| {
        let (mut input, _, _built) = field("", 400.0, std::convert::identity);
        steps.iter().for_each(|&step| press(&mut input, step));
        press(&mut input, Step::Edge(TextWay::On, false));
        press(&mut input, Step::Cluster(TextWay::Back, false));
        let held = held(&input);
        assert!(held.text[held.caret..].chars().count() <= 1);
    });
}

#[test]
fn the_steps_generated_select_text_and_join_clusters() {
    let (selected, joined) = (Cell::new(0), Cell::new(0));
    law(CASES, steps(), |steps| {
        let (mut input, _, _built) = field("", 400.0, std::convert::identity);
        for step in steps {
            press(&mut input, step);
            let held = held(&input);
            selected.set(selected.get() + u32::from(held.anchor.is_some()));
            let clusters = held.text.graphemes(true).count();
            joined.set(joined.get() + u32::from(clusters < held.text.chars().count()));
        }
    });
    assert!(selected.get() > CASES, "{} selections", selected.get());
    assert!(joined.get() > CASES, "{} joined", joined.get());
}
