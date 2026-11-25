use super::sample::at_width;
use telar::preview::{Layout, Matrix, PreviewEntry, by_role, preview};
use telar::{Children, Key, NamedKey, Reactive, Role, Variant, signal};

use crate::controls::text_input::text_input::{TextInputProps, text_input};
use crate::strings;
use crate::{ButtonProps, FieldProps, GlyphProps, Mark, button, field, glyph};
use telar::ControlSize;

const WRAPPED: &str = "Ring twice and leave the parcel with the neighbor at number twelve if nobody answers; the side gate is open until six.";
const RECEIPT: &str = "Only used to send your receipt.";
const ADDRESS_ERROR: &str = "Enter an address with an @.";
const HISTORY: &str = "Shown beside this version in the history.";
const LONG_NOTE: &str = "Moved the logo into the header and tightened its spacing";
const NOTE_LIMIT: usize = 40;
const NOTE_ERROR: &str = "Keep the note to 40 characters";
const SHARE_LINK: &str = "files.example.com/logo";

pub(crate) fn previews() -> Vec<PreviewEntry> {
    vec![
        preview!(text_input: TextInputProps, "Default", |p| {
            text_input(
                TextInputProps::props()
                    .on_submit(|| {})
                    .label(p.arg("label", "Name"))
                    .placeholder(p.arg("placeholder", "Type here"))
                    .size(p.arg("size", ControlSize::Regular))
                    .build(),
            )
            .map(|field| at_width(field, p.arg("width", 300.0f32)))
        })
        .title("Controls/Text input")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .play(|canvas| {
            canvas.expect_text("Type here")?;
            canvas.type_text(by_role(Role::TextInput).named("Name"), "Ada")?;
            canvas.expect_text("Ada")?;
            canvas.expect_no_text("Type here")?;
            canvas.press(Key::Named(NamedKey::Enter))?;
            canvas.expect_action("on_submit", 1)
        }),
        preview!(text_input: TextInputProps, "Bound value", |p| {
            let value = p.signal("value", String::new());
            text_input(
                TextInputProps::props()
                    .label("Name")
                    .placeholder("Type here")
                    .value(value)
                    .build(),
            )
        })
        .title("Controls/Text input")
        .layout(Layout::Centered)
        .tags(&["stateful"])
        .play(|canvas| {
            canvas.type_text(by_role(Role::TextInput), "Ada")?;
            canvas.expect_text("Ada")?;
            canvas.press(Key::Named(NamedKey::Backspace))?;
            canvas.expect_no_text("Ada")?;
            canvas.expect_text("Ad")
        }),
        preview!(text_input: TextInputProps, "Leading and trailing", |p| {
            let copied = p.signal("copied", false);
            text_input(
                TextInputProps::props()
                    .label(p.arg("label", "Share link"))
                    .value(signal(String::from(SHARE_LINK)))
                    .leading(Children::one(|| {
                        glyph(GlyphProps::props().shape(Mark::External).build())
                    }))
                    .trailing(Children::one(move || {
                        button(
                            ButtonProps::props()
                                .label(Reactive::of(move || match copied.get() {
                                    true => String::from("Copied"),
                                    false => String::from("Copy"),
                                }))
                                .variant(Variant::Ghost)
                                .size(ControlSize::Small)
                                .on_press(move || copied.set(true))
                                .build(),
                        )
                    }))
                    .build(),
            )
            .map(|field| at_width(field, p.arg("width", 300.0f32)))
        })
        .title("Controls/Text input")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .play(|canvas| {
            canvas.expect(by_role(Role::TextInput).named("Share link"))?;
            canvas.click(by_role(Role::Button).named("Copy"))?;
            canvas.expect(by_role(Role::Button).named("Copied"))?;
            canvas.expect_text(SHARE_LINK)
        }),
        preview!(text_input: TextInputProps, "Search", |p| {
            let value = p.signal("query", String::new());
            let size = p.arg("size", ControlSize::Regular);
            text_input(
                TextInputProps::props()
                    .on_submit(|| {})
                    .on_clear(|| {})
                    .value(value)
                    .placeholder(Reactive::of(|| strings::text(strings::SEARCH)))
                    .leading(Children::one(move || {
                        glyph(GlyphProps::props().shape(Mark::Search).size(size).build())
                    }))
                    .size(size)
                    .build(),
            )
            .map(|field| at_width(field, p.arg("width", 280.0f32)))
        })
        .title("Controls/Text input")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .tags(&["stateful"])
        .play(|canvas| {
            canvas.expect_absent(by_role(Role::Button).named("Clear"))?;
            canvas.type_text(by_role(Role::TextInput).named("Search"), "tree")?;
            canvas.press(Key::Named(NamedKey::Enter))?;
            canvas.expect_action("on_submit", 1)?;
            canvas.click(by_role(Role::Button).named("Clear"))?;
            canvas.expect_action("on_clear", 1)?;
            canvas.expect_absent(by_role(Role::Button).named("Clear"))?;
            canvas.type_text(by_role(Role::TextInput), "list")?;
            canvas.tab()?;
            canvas.expect_focused(by_role(Role::Button).named("Clear"))?;
            canvas.tab_back()?;
            canvas.press(Key::Named(NamedKey::Escape))?;
            canvas.expect_no_text("list")?;
            canvas.expect_action("on_clear", 2)
        }),
        preview!(text_input: TextInputProps, "Disabled", |p| {
            text_input(
                TextInputProps::props()
                    .label(p.arg("label", "Layer name"))
                    .value(signal(String::from("Logo")))
                    .disabled(p.arg("disabled", true))
                    .build(),
            )
            .map(|field| at_width(field, p.arg("width", 300.0f32)))
        })
        .title("Controls/Text input")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .play(|canvas| {
            let name = by_role(Role::TextInput).named("Layer name");
            canvas.expect_disabled(name, true)?;
            canvas.expect_text("Logo")
        }),
        preview!(text_input: TextInputProps, "Required with a description", |p| {
            let (label, placeholder) = (
                p.arg("label", "Email"),
                p.arg("placeholder", "name@example.com"),
            );
            field(
                FieldProps::props()
                    .description(p.arg(
                        "description",
                        Some("Only used to send your receipt.".to_string()),
                    ))
                    .required(p.arg("required", true))
                    .children(Children::one(move || {
                        text_input(
                            TextInputProps::props()
                                .label(label)
                                .placeholder(placeholder)
                                .build(),
                        )
                    }))
                    .build(),
            )
            .map(|field| at_width(field, p.arg("width", 300.0f32)))
        })
        .title("Controls/Text input")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .play(|canvas| {
            let email = by_role(Role::TextInput).named("Email");
            canvas.expect_text("Only used to send your receipt.")?;
            canvas.expect_described(email.clone(), "Only used to send your receipt.")?;
            canvas.expect_required(email.clone(), true)?;
            canvas.expect_invalid(email, false)
        }),
        preview!(text_input: TextInputProps, "Error", |p| {
            let value = p.signal("value", "ada.example.com".to_string());
            let error = Reactive::of(move || match value.get() {
                typed if typed.is_empty() || typed.contains('@') => Vec::new(),
                _ => vec![ADDRESS_ERROR.to_string()],
            });
            field(
                FieldProps::props()
                    .description(RECEIPT)
                    .error(error)
                    .required(true)
                    .children(Children::one(move || {
                        text_input(TextInputProps::props().label("Email").value(value).build())
                    }))
                    .build(),
            )
            .map(|field| at_width(field, p.arg("width", 300.0f32)))
        })
        .title("Controls/Text input")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .play(|canvas| {
            let email = by_role(Role::TextInput).named("Email");
            canvas.expect_text(ADDRESS_ERROR)?;
            canvas.expect_text(RECEIPT)?;
            canvas.expect_invalid(email.clone(), true)?;
            canvas
                .expect_described(email.clone(), format!("{RECEIPT} {ADDRESS_ERROR}").as_str())?;
            canvas.type_text(email.clone(), "@")?;
            canvas.expect_no_text(ADDRESS_ERROR)?;
            canvas.expect_invalid(email.clone(), false)?;
            canvas.expect_described(email.clone(), RECEIPT)?;
            canvas.press(Key::Named(NamedKey::Backspace))?;
            canvas.expect_text(ADDRESS_ERROR)?;
            canvas.expect_invalid(email, true)
        }),
        preview!(text_input: TextInputProps, "Counted in a field", |p| {
            let value = p.signal("value", String::from(LONG_NOTE));
            let error = Reactive::of(move || {
                match value.with(|note| note.chars().count() > NOTE_LIMIT) {
                    true => vec![NOTE_ERROR.to_string()],
                    false => Vec::new(),
                }
            });
            field(
                FieldProps::props()
                    .description(HISTORY)
                    .error(error)
                    .children(Children::one(move || {
                        text_input(
                            TextInputProps::props()
                                .label("Version note")
                                .value(value)
                                .counter(true)
                                .max_length(NOTE_LIMIT)
                                .build(),
                        )
                    }))
                    .build(),
            )
            .map(|field| at_width(field, p.arg("width", 300.0f32)))
        })
        .title("Controls/Text input")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .play(|canvas| {
            let note = by_role(Role::TextInput).named("Version note");
            canvas.expect_text(HISTORY)?;
            canvas.expect_text(NOTE_ERROR)?;
            canvas.expect_text("56 / 40")?;
            canvas.expect_invalid(note.clone(), true)?;
            canvas.type_text(note.clone(), "")?;
            canvas.press(Key::Named(NamedKey::End))?;
            for _ in NOTE_LIMIT..LONG_NOTE.chars().count() {
                canvas.press(Key::Named(NamedKey::Backspace))?;
            }
            canvas.expect_text("40 / 40")?;
            canvas.expect_no_text(NOTE_ERROR)?;
            canvas.expect_invalid(note, false)
        }),
        preview!(text_input: TextInputProps, "Multiline", |p| {
            text_input(
                TextInputProps::props()
                    .label(p.arg("label", "Notes"))
                    .placeholder(p.arg("placeholder", "Anything we should know?"))
                    .multiline(true)
                    .rows(3)
                    .max_rows(6)
                    .counter(p.arg("counter", true))
                    .max_length(120)
                    .build(),
            )
            .map(|field| at_width(field, p.arg("width", 300.0f32)))
        })
        .title("Controls/Text input")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .play(|canvas| {
            canvas.expect_text("Anything we should know?")?;
            canvas.expect_text("0 / 120")?;
            canvas.type_text(
                by_role(Role::MultilineTextInput).named("Notes"),
                "Ring twice",
            )?;
            canvas.press(Key::Named(NamedKey::Enter))?;
            canvas.type_text(by_role(Role::MultilineTextInput), "Leave it by the door")?;
            canvas.expect_text("31 / 120")?;
            canvas.expect_no_text("Anything we should know?")
        }),
        preview!(text_input: TextInputProps, "Multiline wrapped", |p| {
            let value = p.signal("value", WRAPPED.to_string());
            text_input(
                TextInputProps::props()
                    .label("Delivery notes")
                    .value(value)
                    .multiline(true)
                    .rows(2)
                    .max_rows(6)
                    .build(),
            )
            .map(|field| at_width(field, p.arg("width", 300.0f32)))
        })
        .title("Controls/Text input")
        .layout(Layout::Centered)
        .matrix(Matrix::Named("themes"))
        .play(|canvas| {
            canvas.expect_text(WRAPPED)?;
            canvas.type_text(
                by_role(Role::MultilineTextInput).named("Delivery notes"),
                "",
            )?;
            for _ in 0..6 {
                canvas.press(Key::Named(NamedKey::ArrowDown))?;
            }
            canvas.press(Key::Char('!'))?;
            canvas.expect_text(&format!("{WRAPPED}!"))
        }),
    ]
}
