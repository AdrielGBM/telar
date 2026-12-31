use geometry_core::Size;
use layout_core::LayoutStyle;
use platform_core::{Delivery, Event, PointerButton, PointerSource};
use reactive_core::{RwSignal, signal};
use renderer_core::{Color, RectStyle, TextStyle};

use super::*;
use crate::context::reset_layout_runtime;
use crate::focus::{self, FocusId, Role};
use crate::test_support::{hearing_warnings, install_thread_clipboard, take_copied};
use crate::{
    CommandScope, ComponentList, Input, LayoutItem, Lines, StyledContainer, WindowRoot, box_item,
    commands_from, set_surface_size,
};

#[test]
fn the_entries_are_sorted_so_every_one_is_found() {
    CATALOG.assert_sorted();
}

fn boxed(children: Vec<Box<dyn LayoutItem>>) -> StyledContainer {
    StyledContainer::new(
        LayoutStyle::new().flex_column(),
        |_| RectStyle::default(),
        children,
    )
    .unwrap()
}

/// An Edit bar, a button for every command, over what a test puts under it.
struct Page {
    tree: ComponentList,
    bar: Vec<(EditCommand, FocusId)>,
}

impl Page {
    fn over(held: impl FnOnce() -> Vec<Box<dyn LayoutItem>>) -> Self {
        reset_layout_runtime();
        focus::clear();
        install_thread_clipboard();
        set_surface_size(Size::new(300.0, 300.0));
        let mut bar = Vec::new();
        let mut children = Vec::new();
        for command in EditCommand::all() {
            let button = StyledContainer::new(
                LayoutStyle::new().width(40.0).height(20.0),
                |_| RectStyle::default(),
                vec![],
            )
            .unwrap()
            .stop(Role::Button)
            .command(command);
            bar.push((command, button.focus_id().expect("a button holds focus")));
            children.push(box_item(button));
        }
        children.extend(held());
        let mut tree = ComponentList::new(WindowRoot::new(box_item(boxed(children))));
        tree.on_event(&Event::WindowResized {
            width: 300,
            height: 300,
        });
        crate::relayout_if_dirty();
        Self { tree, bar }
    }

    fn button(&self, command: EditCommand) -> focus::Exposed {
        let (_, id) = self.bar[command as usize];
        let mut controls = focus::exposed().into_iter();
        controls
            .find(|control| control.id == id)
            .expect("the bar is shown")
    }

    fn enabled(&self) -> Vec<EditCommand> {
        let mut all = EditCommand::all();
        all.retain(|command| self.button(*command).enabled);
        all
    }

    fn click(&mut self, command: EditCommand) {
        let rect =
            crate::use_absolute_rect(self.button(command).node).expect("the bar is laid out");
        self.click_at((rect.x + 1.0, rect.y + 1.0));
    }

    fn click_at(&mut self, (x, y): (f32, f32)) {
        let (x, y) = (f64::from(x), f64::from(y));
        let (button, source) = (PointerButton::Primary, PointerSource::Mouse);
        self.tree.on_event(&Event::PointerPressed {
            x,
            y,
            button,
            source: source.clone(),
            count: None,
        });
        self.tree.on_event(&Event::PointerReleased {
            x,
            y,
            button,
            source,
            delivery: Delivery::Direct,
        });
    }
}

fn field(value: RwSignal<String>) -> Input {
    Input::new(
        value,
        Lines::One,
        LayoutStyle::new().width(200.0).height(20.0),
        || TextStyle::new(16.0, Color::BLACK),
    )
    .unwrap()
}

#[test]
fn the_edit_commands_act_on_the_field_that_had_the_keyboard_and_leave_it_there() {
    let value = signal("telar".to_string());
    let mut id = None;
    let mut page = Page::over(|| {
        let field = field(value);
        id = Some(field.focus_id());
        vec![box_item(field)]
    });
    let id = id.expect("a field holds focus");
    assert_eq!(page.enabled(), [], "no field has the keyboard");
    focus::request(id);
    assert_eq!(
        page.enabled(),
        [EditCommand::Paste, EditCommand::SelectAll],
        "nothing is selected"
    );

    page.click(EditCommand::SelectAll);
    assert_eq!(focus::current(), Some(id));
    take_copied();
    page.click(EditCommand::Cut);
    assert_eq!(value.get(), "");
    assert_eq!(page.enabled(), [EditCommand::Paste]);
    for _ in 0..2 {
        page.click(EditCommand::Paste);
    }
    assert_eq!(value.get(), "telartelar");
    page.click(EditCommand::SelectAll);
    page.click(EditCommand::Copy);
    assert_eq!(take_copied().as_deref(), Some("telartelar"));
    assert_eq!(value.get(), "telartelar");
}

/// What a secret field holds is never put on the clipboard, by its keys or by a menu.
#[test]
fn a_secret_field_offers_neither_cut_nor_copy() {
    let mut id = None;
    let mut page = Page::over(|| {
        let field = field(signal("secret".to_string())).masked('•');
        id = Some(field.focus_id());
        vec![box_item(field)]
    });
    focus::request(id.expect("a field holds focus"));
    page.click(EditCommand::SelectAll);
    assert_eq!(page.enabled(), [EditCommand::Paste, EditCommand::SelectAll]);
}

/// A canvas binds what its shapes are cut and copied with, and an undo of its own, and its keyboard answers the same menu as a field does.
#[test]
fn a_box_that_binds_an_edit_command_answers_it_while_the_keyboard_is_in_it() {
    let shapes = signal(3);
    let mut id = None;
    let mut page = Page::over(|| {
        let canvas = StyledContainer::new(
            LayoutStyle::new().width(40.0).height(20.0),
            |_| RectStyle::default(),
            vec![],
        )
        .unwrap()
        .stop(Role::Button)
        .commands(commands_from(
            CommandScope::Within,
            || vec![EditCommand::Undo, EditCommand::Cut],
            move |command| {
                let by = if command == EditCommand::Cut { -1 } else { 1 };
                shapes.set(shapes.peek() + by);
            },
        ));
        id = canvas.focus_id();
        vec![box_item(canvas), box_item(field(signal(String::new())))]
    });
    focus::request(id.expect("a canvas holds focus"));
    assert_eq!(page.enabled(), [EditCommand::Undo, EditCommand::Cut]);
    page.click(EditCommand::Cut);
    assert_eq!(shapes.get(), 2);
    page.click(EditCommand::Undo);
    assert_eq!(shapes.get(), 3);
}

#[test]
fn an_edit_command_nothing_answers_is_not_said_to_be_bound_nowhere() {
    hearing_warnings(
        module_path!(),
        "an_edit_command_nothing_answers_is_not_said_to_be_bound_nowhere",
        |warnings| {
            let _page = Page::over(Vec::new);
            let said = warnings.during(crate::report_unusable_commands);
            assert_eq!(said, [] as [String; 0]);
        },
    );
}
