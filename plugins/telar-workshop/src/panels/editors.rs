//! The editor each arg gets, chosen by its control, and the two-way binding between what an editor shows and what its arg holds.

use std::cell::RefCell;
use std::rc::Rc;

use telar::preview::host::{ArgState, Args};
use telar::preview::{ArgValue, ControlKind, NumberControl, PreviewArg};
use telar::{ReadSignal, RwSignal, effect, signal};

type Current = Rc<dyn Fn() -> Option<ArgValue>>;

/// One arg as its row reaches it: the args to set it on, and the row's view of what it holds now.
#[derive(Clone)]
pub(super) struct Binding {
    args: Args,
    name: &'static str,
    pub(super) state: ArgView,
}

/// A live view of one arg, read through the row of the table that carries it.
#[derive(Clone, Copy)]
pub(crate) struct ArgView(ReadSignal<ArgState>);

impl ArgView {
    pub(super) fn with<R>(self, f: impl FnOnce(&ArgState) -> R) -> R {
        self.0.with(f)
    }

    fn peek(self) -> ArgState {
        self.0.peek()
    }

    pub(super) fn value_text(self) -> String {
        self.with(|arg| {
            arg.value
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default()
        })
    }

    /// The value of an arg no control edits.
    pub(super) fn shown_text(self) -> String {
        self.with(|arg| arg.shown.clone().unwrap_or_else(|| "—".to_string()))
    }
}

/// What an arg is edited with, and the value it would set the arg to now.
#[derive(Clone)]
pub(crate) struct Editor {
    pub(super) kind: EditorKind,
    current: Current,
}

/// A control, with what it shows and edits.
#[derive(Clone)]
pub(crate) enum EditorKind {
    Toggle(RwSignal<bool>),
    Slider {
        value: RwSignal<f32>,
        min: f32,
        max: f32,
        step: Option<f32>,
    },
    Number {
        value: RwSignal<f32>,
        range: Option<(f32, f32)>,
        step: Option<f32>,
        /// Takes whole numbers alone.
        whole: bool,
    },
    Text {
        value: RwSignal<String>,
        multiline: bool,
    },
    Color(RwSignal<String>),
    Tabs {
        value: RwSignal<usize>,
        variants: &'static [&'static str],
    },
    Select {
        value: RwSignal<Option<usize>>,
        variants: &'static [&'static str],
    },
    /// The control of the value, beside a switch that leaves the arg unset. Turning the switch off sets what the control shows.
    Optional {
        value: Box<Editor>,
        unset: RwSignal<bool>,
    },
    ReadOnly,
}

struct Bound<W: 'static> {
    shown: RwSignal<W>,
    current: Current,
}

impl Binding {
    pub(super) fn new(args: &Args, arg: ReadSignal<ArgState>) -> Self {
        Self {
            args: args.clone(),
            name: arg.peek_with(|arg| arg.name),
            state: ArgView(arg),
        }
    }

    /// A signal for an editor to show and edit, kept in step with the arg both ways: an edit sets the arg, and the arg moving for any other reason — a reset, the preview writing a live arg — moves the editor.
    ///
    /// `read` answers `None` for a value the editor cannot show, and `write` for one it cannot set yet, such as a color half typed. Only edits are written back, so an editor that shows a value inexactly, like an `f64` on an `f32` slider, never marks its arg edited by being shown.
    fn bind<W: Clone + PartialEq + 'static>(
        &self,
        fallback: W,
        read: impl Fn(&ArgValue) -> Option<W> + 'static,
        write: impl Fn(&W) -> Option<ArgValue> + 'static,
    ) -> Bound<W> {
        let initial = self
            .state
            .peek()
            .value
            .and_then(|value| read(&value))
            .unwrap_or(fallback);
        let shown = signal(initial.clone());
        let synced = Rc::new(RefCell::new(initial));
        let write = Rc::new(write);
        let show = {
            let synced = Rc::clone(&synced);
            Rc::new(move |value: &ArgValue| {
                if let Some(next) = read(value)
                    && next != shown.peek()
                {
                    *synced.borrow_mut() = next.clone();
                    shown.set(next);
                }
            })
        };
        {
            let (state, write, show) = (self.state, Rc::clone(&write), Rc::clone(&show));
            effect(move || {
                let Some(value) = state.with(|arg| arg.value.clone()) else {
                    return;
                };
                if write(&shown.peek()).as_ref() != Some(&value) {
                    show(&value);
                }
            });
        }
        {
            let (binding, write) = (self.clone(), Rc::clone(&write));
            effect(move || {
                let edited = shown.get();
                if synced.replace(edited.clone()) == edited {
                    return;
                }
                let Some(value) = write(&edited) else {
                    return;
                };
                let held = binding.state.peek().value;
                if held.as_ref() == Some(&value) {
                    return;
                }
                if binding.args.set(binding.name, value).is_err()
                    && let Some(held) = held
                {
                    show(&held);
                }
            });
        }
        Bound {
            shown,
            current: Rc::new(move || write(&shown.peek())),
        }
    }

    /// Puts the arg back to its default.
    pub(super) fn reset(&self) {
        if let Some(default) = self.state.peek().default {
            // A default the arg refuses leaves it as it was, which is all a reset could do anyway.
            let _ = self.args.set(self.name, default);
        }
    }
}

impl Editor {
    /// The editor `control` calls for, over the arg `binding` names.
    pub(super) fn new(binding: &Binding, control: ControlKind) -> Self {
        match control {
            ControlKind::Toggle => Self::toggle(binding),
            ControlKind::Number(number) => Self::number(binding, number),
            ControlKind::Text { multiline } => Self::text(binding, multiline),
            ControlKind::Color => Self::color(binding),
            ControlKind::Choice { variants } if control.is_segmented() => {
                Self::tabs(binding, variants)
            }
            ControlKind::Choice { variants } => Self::select(binding, variants),
            ControlKind::Optional(inner) => Self::optional(binding, *inner),
            _ => Self {
                kind: EditorKind::ReadOnly,
                current: Rc::new(|| None),
            },
        }
    }

    fn toggle(binding: &Binding) -> Self {
        let bound = binding.bind(
            false,
            |value| match value {
                ArgValue::Bool(on) => Some(*on),
                _ => None,
            },
            |on| Some(ArgValue::Bool(*on)),
        );
        Self {
            kind: EditorKind::Toggle(bound.shown),
            current: bound.current,
        }
    }

    fn number(binding: &Binding, number: NumberControl) -> Self {
        let range = number.range.map(|(min, max)| (min as f32, max as f32));
        let bound = binding.bind(range.map_or(0.0, |(min, _)| min), number_of, move |value| {
            number_value(number, *value)
        });
        let (value, whole) = (bound.shown, number.integer);
        let step = number.step.map(|step| step as f32).or(whole.then_some(1.0));
        let kind = match range.filter(|_| number.slider) {
            Some((min, max)) => EditorKind::Slider {
                value,
                min,
                max,
                step,
            },
            None => EditorKind::Number {
                value,
                range,
                step,
                whole,
            },
        };
        Self {
            kind,
            current: bound.current,
        }
    }

    fn text(binding: &Binding, multiline: bool) -> Self {
        let bound = binding.bind(
            String::new(),
            |value| match value {
                ArgValue::Text(text) => Some(text.clone()),
                _ => None,
            },
            |text| Some(ArgValue::Text(text.clone())),
        );
        Self {
            kind: EditorKind::Text {
                value: bound.shown,
                multiline,
            },
            current: bound.current,
        }
    }

    fn color(binding: &Binding) -> Self {
        let bound = binding.bind(
            String::new(),
            |value| matches!(value, ArgValue::Color(_)).then(|| value.to_string()),
            |text| color_value(text),
        );
        Self {
            kind: EditorKind::Color(bound.shown),
            current: bound.current,
        }
    }

    fn tabs(binding: &Binding, variants: &'static [&'static str]) -> Self {
        let bound = binding.bind(
            0,
            move |value| match value {
                ArgValue::Choice(chosen) => variants.iter().position(|variant| variant == chosen),
                _ => None,
            },
            move |index: &usize| Some(ArgValue::Choice((*variants.get(*index)?).to_string())),
        );
        Self {
            kind: EditorKind::Tabs {
                value: bound.shown,
                variants,
            },
            current: bound.current,
        }
    }

    fn select(binding: &Binding, variants: &'static [&'static str]) -> Self {
        let bound = binding.bind(
            None,
            move |value| match value {
                ArgValue::Choice(chosen) => {
                    Some(variants.iter().position(|variant| variant == chosen))
                }
                _ => None,
            },
            move |index: &Option<usize>| {
                Some(ArgValue::Choice((*variants.get((*index)?)?).to_string()))
            },
        );
        Self {
            kind: EditorKind::Select {
                value: bound.shown,
                variants,
            },
            current: bound.current,
        }
    }

    fn optional(binding: &Binding, inner: ControlKind) -> Self {
        let value = Self::new(binding, inner);
        let set = Rc::clone(&value.current);
        let unset = binding.bind(
            false,
            |value| Some(matches!(value, ArgValue::Unset)),
            move |unset| match unset {
                true => Some(ArgValue::Unset),
                false => set(),
            },
        );
        Self {
            kind: EditorKind::Optional {
                value: Box::new(value),
                unset: unset.shown,
            },
            current: unset.current,
        }
    }
}

/// The whole number `text` comes to, rounded; `None` where it is no number.
pub(super) fn whole_number(text: String) -> Option<f32> {
    text.trim()
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite())
        .map(f32::round)
}

fn number_of(value: &ArgValue) -> Option<f32> {
    match *value {
        ArgValue::Int(value) => Some(value as f32),
        ArgValue::Float(value) => Some(value as f32),
        _ => None,
    }
}

fn number_value(number: NumberControl, value: f32) -> Option<ArgValue> {
    if !value.is_finite() {
        return None;
    }
    if number.integer {
        return Some(ArgValue::Int(value.round() as i128));
    }
    Some(value.to_arg_value())
}

/// A color in any form an arg's text takes, with or without its leading `#`.
fn color_value(text: &str) -> Option<ArgValue> {
    let text = text.trim();
    let value: ArgValue = text
        .parse()
        .ok()
        .or_else(|| format!("#{text}").parse().ok())?;
    matches!(value, ArgValue::Color(_)).then_some(value)
}
