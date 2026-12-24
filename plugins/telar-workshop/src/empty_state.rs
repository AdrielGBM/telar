//! What a panel shows while it has nothing to: what is missing, what the panel is for, and how a preview gives it something, in Rust and in `.rsx`.

use telar::{
    Children, Container, Handler, JustifyContent, LayoutError, LayoutItem, LayoutScrollArea,
    LayoutStyle, Press, Reactive, SizeDimension, Text, box_item, children, place_item,
};
use telar_components::{
    ButtonProps, CodeLanguage, CodeViewProps, EmptyStateProps, button, code_view, empty_state,
};
use telar_devtools::{WORKBENCH_GRID, workbench_fill, workbench_muted};

use crate::strings;

/// A snippet showing how a preview fills the panel, captioned with the language it is written in.
#[derive(Clone, Copy)]
pub(crate) struct Example {
    pub(crate) language: Snippet,
    pub(crate) code: &'static str,
}

/// The languages a preview is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Snippet {
    Rust,
    Rsx,
}

impl Snippet {
    fn caption(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::Rsx => ".rsx",
        }
    }

    fn code(self) -> CodeLanguage {
        match self {
            Self::Rust => CodeLanguage::Rust,
            Self::Rsx => CodeLanguage::Rsx,
        }
    }
}

struct Action {
    label: &'static str,
    on_press: Handler<fn(Press)>,
}

pub(crate) struct EmptyState {
    title: &'static str,
    about: Option<&'static str>,
    examples: &'static [Example],
    action: Option<Action>,
}

impl EmptyState {
    /// Titled with the string `title` names.
    pub(crate) fn new(title: &'static str) -> Self {
        Self {
            title,
            about: None,
            examples: &[],
            action: None,
        }
    }

    pub(crate) fn about(mut self, about: &'static str) -> Self {
        self.about = Some(about);
        self
    }

    pub(crate) fn examples(mut self, examples: &'static [Example]) -> Self {
        self.examples = examples;
        self
    }

    pub(crate) fn action(
        mut self,
        label: &'static str,
        on_press: impl Into<Handler<fn(Press)>>,
    ) -> Self {
        self.action = Some(Action {
            label,
            on_press: on_press.into(),
        });
        self
    }

    /// Centered in the panel while it fits, and scrolled from the top once it does not, its title heard as a status as it appears.
    pub(crate) fn build(self) -> Result<Box<dyn LayoutItem>, LayoutError> {
        let Self {
            title,
            about,
            examples,
            action,
        } = self;
        let offers_something = !examples.is_empty() || action.is_some();
        let offers = Children::new(move || {
            let mut items = Vec::new();
            if !examples.is_empty() {
                items.push(snippets(examples)?);
            }
            if let Some(Action { label, on_press }) = &action {
                let label = *label;
                items.push(button(
                    ButtonProps::props()
                        .label(Reactive::of(move || strings::text(label)))
                        .maybe_on_press(Some(on_press.clone()))
                        .build(),
                )?);
            }
            Ok(items)
        });
        let state = EmptyStateProps::props()
            .title(Reactive::of(move || strings::text(title)))
            .description(Reactive::of(move || about.map(strings::text)))
            .announced(true);
        let state = match offers_something {
            true => state.children(offers).build(),
            false => state.build(),
        };
        let content = empty_state(state)?;
        let scroll =
            LayoutScrollArea::new(LayoutStyle::new().flex_shrink(1.0).min_height(0.0), content)?;
        let centered = Container::new(
            workbench_fill().justify_content(JustifyContent::CENTER),
            children![scroll],
        )?;
        Ok(box_item(centered))
    }
}

/// Side by side as tall as each other where they fit, and else one under the other as wide as each other: the row stretches its snippets across a line of their own, the action under them, and each grows along the line it is on.
fn snippets(examples: &'static [Example]) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let snippets = examples
        .iter()
        .map(|example| snippet(*example))
        .collect::<Result<Vec<_>, _>>()?;
    let row = Container::new(
        LayoutStyle::row()
            .width(SizeDimension::Percent(1.0))
            .flex_wrap()
            .justify_content(JustifyContent::CENTER)
            .gap(WORKBENCH_GRID * 2.0),
        snippets,
    )?;
    Ok(box_item(row))
}

fn snippet(example: Example) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let caption = Text::declaring(
        move || example.language.caption().to_string(),
        LayoutStyle::new(),
        workbench_muted,
    )?;
    let code = code_view(
        CodeViewProps::props()
            .code(example.code.to_string())
            .line_numbers(false)
            .language(example.language.code())
            .label(example.language.caption().to_string())
            .build(),
    )?;
    place_item(code.layout_node(), |style| style.flex_grow(1.0))?;
    let column = Container::new(
        LayoutStyle::column()
            .flex_grow(1.0)
            .min_width(0.0)
            .gap(WORKBENCH_GRID / 2.0),
        vec![box_item(caption), code],
    )?;
    Ok(box_item(column))
}

#[cfg(test)]
#[path = "empty_state.test.rs"]
mod tests;
