//! The editor each arg gets, chosen by its control, and the two-way binding between what an editor shows and what its arg holds.

use std::cell::RefCell;
use std::rc::Rc;

use telar::__markup::{MarkupCall, markup};
use telar::preview::host::{ArgState, Args};
use telar::preview::{ArgValue, ControlKind, NumberControl, PreviewArg};
use telar::{
    Accessible, AlignItems, Children, Color, Container, LayoutError, LayoutItem, LayoutStyle,
    Reactive, ReadSignal, RwSignal, ShapeStyle, StyledContainer, Text, box_item, effect, signal,
};
use telar_components::{
    NumberButtons, NumberInputProps, OptionProps, SelectProps, SliderProps, SwitchProps, TabProps,
    TabsProps, TextInputProps, number_input, option, select, slider, switch, tab, tabs, text_input,
};
use telar_devtools::{WORKBENCH_GRID, workbench_card, workbench_mono};

use super::controls::ArgCell;
use crate::strings::{self, UNSET, UNSET_ARG};

/// The least an editor takes, so a column of them has a width of its own: an editor fills its cell, which gives a column measured by its content nothing to go by.
pub(super) const FIELD_WIDTH: f32 = 220.0;
const SLIDER_WIDTH: f32 = 160.0;
const SWATCH_SIZE: f32 = 20.0;
/// How many lines a multi-line arg's field grows to before it scrolls.
const MULTILINE_MAX_ROWS: u32 = 8;

type Current = Rc<dyn Fn() -> Option<ArgValue>>;

/// One arg as its row reaches it: the args to set it on, and the row's view of what it holds now.
#[derive(Clone)]
pub(super) struct Binding {
    pub(super) args: Args,
    pub(super) name: &'static str,
    pub(super) state: ArgView,
}

/// A live view of one arg, read through the cell of the table that carries it.
#[derive(Clone, Copy)]
pub(super) struct ArgView(ReadSignal<ArgCell>);

impl ArgView {
    pub(super) fn new(cell: ReadSignal<ArgCell>) -> Self {
        Self(cell)
    }

    pub(super) fn with<R>(self, f: impl FnOnce(&ArgState) -> R) -> R {
        self.0.with(|cell| f(&cell.arg))
    }

    pub(super) fn peek(self) -> ArgState {
        self.0.peek().arg
    }
}

/// An editor, and the value it would set its arg to now.
pub(super) struct Editor {
    pub(super) item: Box<dyn LayoutItem>,
    current: Current,
}

struct Bound<W: 'static> {
    shown: RwSignal<W>,
    current: Current,
}

impl Binding {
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

    fn value_text(&self) -> String {
        self.state.with(|arg| {
            arg.value
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default()
        })
    }
}

/// The editor `control` calls for, named by the arg it edits.
pub(super) fn editor(binding: &Binding, control: ControlKind) -> Result<Editor, LayoutError> {
    match control {
        ControlKind::Toggle => switch_editor(binding),
        ControlKind::Number(number) => number_editor(binding, number),
        ControlKind::Text { multiline } => text_editor(binding, multiline),
        ControlKind::Color => color_editor(binding),
        ControlKind::Choice { variants } => {
            choice_editor(binding, variants, control.is_segmented())
        }
        ControlKind::Optional(inner) => optional_editor(binding, *inner),
        _ => read_only(binding),
    }
}

fn switch_editor(binding: &Binding) -> Result<Editor, LayoutError> {
    let bound = binding.bind(
        false,
        |value| match value {
            ArgValue::Bool(on) => Some(*on),
            _ => None,
        },
        |on| Some(ArgValue::Bool(*on)),
    );
    let name = binding.name;
    let item = switch(
        SwitchProps::props()
            .label(name)
            .label_hidden(true)
            .selected(bound.shown)
            .build(),
    )?;
    Ok(Editor {
        item,
        current: bound.current,
    })
}

fn number_editor(binding: &Binding, number: NumberControl) -> Result<Editor, LayoutError> {
    let fallback = number.range.map_or(0.0, |(min, _)| min as f32);
    let bound = binding.bind(fallback, number_of, move |value| {
        number_value(number, *value)
    });
    let name = binding.name;
    let item = match number.range.filter(|_| number.slider) {
        Some((min, max)) => {
            let mut props = SliderProps::props()
                .value(bound.shown)
                .min(min as f32)
                .max(max as f32)
                .label(name)
                .label_hidden(true)
                .build();
            props.step = number
                .step
                .map(|step| step as f32)
                .or(number.integer.then_some(1.0));
            let slider = slider(props)?;
            telar::place_item(slider.layout_node(), |style| style.width(SLIDER_WIDTH))?;
            let shown = binding.clone();
            let value = Text::declaring(
                move || shown.value_text(),
                LayoutStyle::new(),
                workbench_mono,
            )?;
            inline(vec![slider, box_item(value)])?
        }
        None => {
            let props = NumberInputProps::props()
                .value(bound.shown)
                .label(name)
                .label_hidden(true)
                .buttons(NumberButtons::None);
            let props = match number.range {
                Some((min, max)) => props.min(min as f32).max(max as f32),
                None => props,
            };
            let props = match number
                .step
                .map(|step| step as f32)
                .or(number.integer.then_some(1.0))
            {
                Some(step) => props.step(step),
                None => props,
            };
            let props = match number.integer {
                true => props.parse(Rc::new(|text: &str| {
                    text.trim()
                        .parse::<f32>()
                        .ok()
                        .filter(|value| value.is_finite())
                        .map(f32::round)
                })),
                false => props,
            };
            number_input(props.build())?
        }
    };
    Ok(Editor {
        item,
        current: bound.current,
    })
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

fn text_editor(binding: &Binding, multiline: bool) -> Result<Editor, LayoutError> {
    let bound = binding.bind(
        String::new(),
        |value| match value {
            ArgValue::Text(text) => Some(text.clone()),
            _ => None,
        },
        |text| Some(ArgValue::Text(text.clone())),
    );
    let item = text_input(
        TextInputProps::props()
            .value(bound.shown)
            .label(binding.name)
            .label_hidden(true)
            .placeholder(binding.name)
            .multiline(multiline)
            .max_rows(MULTILINE_MAX_ROWS)
            .build(),
    )?;
    Ok(Editor {
        item,
        current: bound.current,
    })
}

fn color_editor(binding: &Binding) -> Result<Editor, LayoutError> {
    let bound = binding.bind(
        String::new(),
        |value| matches!(value, ArgValue::Color(_)).then(|| value.to_string()),
        |text| color_value(text),
    );
    let name = binding.name;
    let state = binding.state;
    let swatch = StyledContainer::new(
        LayoutStyle::new()
            .width(SWATCH_SIZE)
            .height(SWATCH_SIZE)
            .flex_shrink(0.0),
        move |_| {
            let color = match state.with(|arg| arg.value.clone()) {
                Some(ArgValue::Color(color)) => color,
                _ => Color::TRANSPARENT,
            };
            workbench_card().with_fill(color)
        },
        Vec::new(),
    )?
    .a11y_hidden();
    let field = text_input(
        TextInputProps::props()
            .value(bound.shown)
            .label(name)
            .label_hidden(true)
            .placeholder(name)
            .build(),
    )?;
    telar::place_item(field.layout_node(), grows)?;
    Ok(Editor {
        item: inline(vec![box_item(swatch), field])?,
        current: bound.current,
    })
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

fn choice_editor(
    binding: &Binding,
    variants: &'static [&'static str],
    segmented: bool,
) -> Result<Editor, LayoutError> {
    let position = move |value: &ArgValue| match value {
        ArgValue::Choice(chosen) => Some(variants.iter().position(|variant| variant == chosen)),
        _ => None,
    };
    let variant_at = move |index: usize| {
        let variant = variants.get(index)?;
        Some(ArgValue::Choice((*variant).to_string()))
    };
    let name = binding.name;
    let (item, current) = match segmented {
        true => {
            let bound = binding.bind(
                0,
                move |value| position(value).flatten(),
                move |index| variant_at(*index),
            );
            let item = tabs(
                TabsProps::props()
                    .value(bound.shown)
                    .label(name)
                    .children(Children::new(move || {
                        variants
                            .iter()
                            .enumerate()
                            .map(|(index, variant)| {
                                tab(TabProps::props().value(index).label(*variant).build())
                            })
                            .collect()
                    }))
                    .build(),
            )?;
            (item, bound.current)
        }
        false => {
            let bound = binding.bind(
                None,
                move |value| match value {
                    ArgValue::Choice(chosen) => {
                        Some(variants.iter().find(|variant| *variant == chosen).copied())
                    }
                    _ => None,
                },
                move |variant: &Option<&'static str>| {
                    Some(ArgValue::Choice((*variant)?.to_string()))
                },
            );
            let item = select(
                SelectProps::props()
                    .value(bound.shown)
                    .label(name)
                    .label_hidden(true)
                    .placeholder(name)
                    .children(markup(move |rows| {
                        for variant in variants.iter() {
                            let choice = OptionProps::props().value(*variant).label(*variant);
                            MarkupCall::call(rows, choice.build(), option)?;
                        }
                        Ok(())
                    }))
                    .build(),
            )?;
            (item, bound.current)
        }
    };
    Ok(Editor { item, current })
}

/// The inner control, beside a switch that leaves the arg unset. Turning the switch off sets what the inner control shows.
fn optional_editor(binding: &Binding, inner: ControlKind) -> Result<Editor, LayoutError> {
    let inner = editor(binding, inner)?;
    telar::place_item(inner.item.layout_node(), grows)?;
    let set = Rc::clone(&inner.current);
    let unset = binding.bind(
        false,
        |value| Some(matches!(value, ArgValue::Unset)),
        move |unset| match unset {
            true => Some(ArgValue::Unset),
            false => set(),
        },
    );
    let name = binding.name;
    let switch = switch(
        SwitchProps::props()
            .selected(unset.shown)
            .label(Reactive::of(|| strings::text(UNSET)))
            .build(),
    )?
    .a11y_label(move || strings::text_with(UNSET_ARG, name));
    Ok(Editor {
        item: inline(vec![inner.item, switch])?,
        current: unset.current,
    })
}

fn read_only(binding: &Binding) -> Result<Editor, LayoutError> {
    let state = binding.state;
    let shown = Text::declaring(
        move || state.with(|arg| arg.shown.clone().unwrap_or_else(|| "—".to_string())),
        LayoutStyle::new(),
        workbench_mono,
    )?;
    Ok(Editor {
        item: box_item(shown),
        current: Rc::new(|| None),
    })
}

fn inline(items: Vec<Box<dyn LayoutItem>>) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let row = Container::new(
        LayoutStyle::row()
            .align_items(AlignItems::CENTER)
            .gap(WORKBENCH_GRID),
        items,
    )?;
    Ok(box_item(row))
}

/// A field beside something else in its cell takes the room the cell leaves it.
fn grows(style: LayoutStyle) -> LayoutStyle {
    style.flex_grow(1.0).min_width(0.0)
}
