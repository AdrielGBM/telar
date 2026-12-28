use crate::OwnedBuild;
use crate::context::reset_layout_runtime;
use crate::test_support::tick_at;
use layout_core::AvailableSpace;
use platform_core::PointerSource;
use renderer_core::{Color, DrawCommand, LineHeight, Paint, TextAlign};
use std::cell::RefCell;
use std::time::Duration;

use super::*;
use crate::context::{compute_layout, new_container};
use crate::layout_item::LayoutItem;
use crate::text_editor::{POINT_MARK, UNDERLINE_THICKNESS};
use crate::text_place::CARET_WIDTH;
use geometry_core::Rect;
use platform_core::{Delivery, Ime, KeyPress, NamedKey, PointerButton};
use reactive_core::signal;
use renderer_core::RectStyle;

fn key(k: Key) -> Event {
    Event::KeyPressed(KeyPress::typed(k))
}

/// `k` with the primary modifier held: Command on a Mac, Ctrl elsewhere.
fn chord(k: Key) -> Event {
    Event::KeyPressed(
        KeyPress::typed(k).with_modifiers(platform_core::keyboard_convention().primary()),
    )
}

fn shifted(k: Key) -> Event {
    Event::KeyPressed(KeyPress::typed(k).with_modifiers(ModifiersState {
        is_shift: true,
        ..ModifiersState::default()
    }))
}

#[test]
fn shift_arrows_grow_a_selection_and_a_plain_one_drops_it() {
    let (mut input, _, _built) = focused_input("hello");
    input.on_event(&shifted(Key::Named(NamedKey::ArrowLeft)));
    input.on_event(&shifted(Key::Named(NamedKey::ArrowLeft)));
    assert_eq!(
        input.editor.selection("hello"),
        Some((3, 5)),
        "two chars selected"
    );
    input.on_event(&key(Key::Named(NamedKey::ArrowRight)));
    assert_eq!(
        input.editor.selection("hello"),
        None,
        "a plain arrow drops it"
    );
}

/// The behavior that makes a selection worth having: what you type lands *instead of* it.
#[test]
fn typing_over_a_selection_replaces_it() {
    let (mut input, value, _built) = focused_input("hello");
    input.on_event(&chord(Key::Char('a')));
    input.on_event(&key(Key::Char('x')));
    assert_eq!(value.get(), "x");
}

#[test]
fn backspace_takes_the_selection_rather_than_one_character() {
    let (mut input, value, _built) = focused_input("hello");
    input.on_event(&shifted(Key::Named(NamedKey::ArrowLeft)));
    input.on_event(&shifted(Key::Named(NamedKey::ArrowLeft)));
    input.on_event(&key(Key::Named(NamedKey::Backspace)));
    assert_eq!(value.get(), "hel");
}

/// An unshifted arrow with a selection collapses to its edge — pressing Left with three characters selected puts the caret before them, not one step in from wherever the caret happened to be.
#[test]
fn a_plain_arrow_collapses_to_the_selection_edge() {
    let (mut input, _, _built) = focused_input("hello");
    input.on_event(&chord(Key::Char('a')));
    input.on_event(&key(Key::Named(NamedKey::ArrowLeft)));
    assert_eq!(input.editor.caret.get(), 0, "collapsed to the low edge");
}

#[test]
fn cut_removes_the_selection_and_copy_leaves_it() {
    let (mut input, value, _built) = focused_input("hello");
    input.on_event(&chord(Key::Char('a')));
    input.on_event(&chord(Key::Char('c')));
    assert_eq!(value.get(), "hello", "copy leaves the text alone");
    assert_eq!(
        input.editor.selection("hello"),
        Some((0, 5)),
        "and the selection"
    );
    input.on_event(&chord(Key::Char('x')));
    assert_eq!(value.get(), "", "cut takes it");
}

#[test]
fn a_field_edits_by_the_same_keys_where_they_print_another_script() {
    let (mut input, value, _built) = focused_input("привет");
    let command = |typed, position| {
        Event::KeyPressed(
            KeyPress::typed(Key::Char(typed))
                .with_modifiers(platform_core::keyboard_convention().primary())
                .with_position(position),
        )
    };
    let all = command('ф', platform_core::KeyPosition::KeyA);
    assert_eq!(input.on_event(&all), EventResult::Handled);
    let cut = command('ч', platform_core::KeyPosition::KeyX);
    assert_eq!(input.on_event(&cut), EventResult::Handled);
    assert_eq!(value.get(), "");
}

#[test]
fn a_character_typed_with_alt_graph_is_text_where_the_system_reports_it_as_ctrl_and_alt() {
    let (mut input, value, _built) = focused_input("");
    let at = KeyPress::typed(Key::Char('@'))
        .with_modifiers(ModifiersState {
            is_ctrl: true,
            is_alt: true,
            ..ModifiersState::default()
        })
        .through_alt_graph();
    assert_eq!(input.on_event(&Event::KeyPressed(at)), EventResult::Handled);
    assert_eq!(value.get(), "@");
}

/// Copy and cut with nothing selected report `Ignored`, so a global shortcut table still sees the chord instead of it being swallowed by a field that did nothing with it.
#[test]
fn copy_without_a_selection_is_not_consumed() {
    let (mut input, _, _built) = focused_input("hello");
    assert_eq!(input.on_event(&chord(Key::Char('c'))), EventResult::Ignored);
}

fn focused_input(initial: &str) -> (Input, RwSignal<String>, OwnedBuild) {
    focused_input_of(initial, 20.0)
}

/// A field `height` tall holding `initial`, focused, laid out at the top of a column.
fn focused_input_of(initial: &str, height: f32) -> (Input, RwSignal<String>, OwnedBuild) {
    reset_layout_runtime();
    let value = signal(initial.to_string());
    let ((input, root), built) = OwnedBuild::run(|| {
        let input = Input::new(
            value,
            Lines::One,
            LayoutStyle::new().width(200.0).height(height),
            || TextStyle::new(14.0, Color::BLACK),
        )
        .unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(200.0).height(100.0),
            &[input.layout_node()],
        )
        .unwrap();
        (input, root)
    });
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    focus::request(input.editor.id);
    (input, value, built)
}

/// A field styled to the given alignment, focused, with its rect laid out.
fn aligned_input(initial: &str, align: TextAlign) -> (Input, OwnedBuild) {
    reset_layout_runtime();
    let value = signal(initial.to_string());
    let ((input, root), built) = OwnedBuild::run(|| {
        let input = Input::new(
            value,
            Lines::One,
            LayoutStyle::new().width(200.0).height(20.0),
            move || {
                let mut style = TextStyle::new(14.0, Color::BLACK);
                style.text_align = align;
                style
            },
        )
        .unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(200.0).height(100.0),
            &[input.layout_node()],
        )
        .unwrap();
        (input, root)
    });
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    focus::request(input.editor.id);
    (input, built)
}

/// Where the caret was drawn, and how lit it was; `None` while it is out, when it paints nothing and is not drawn.
fn drawn_caret(input: &Input) -> Option<(Rect, f32)> {
    fn walk(node: &RenderNode, found: &mut Option<(Rect, f32)>) {
        match node {
            RenderNode::Primitive(DrawCommand::Rect { rect, style })
                if rect.width == CARET_WIDTH =>
            {
                let lit = match style.fill {
                    Some(Paint::Solid(color)) => color.a,
                    _ => 0.0,
                };
                *found = Some((*rect, lit));
            }
            RenderNode::Group { children }
            | RenderNode::Element { children, .. }
            | RenderNode::Transform { children, .. }
            | RenderNode::Clip { children, .. }
            | RenderNode::Layer { children, .. } => {
                for child in children.iter() {
                    walk(child, found);
                }
            }
            _ => {}
        }
    }
    let view = input.view();
    let mut found = None;
    walk(&view, &mut found);
    found
}

fn caret_of(input: &Input) -> (Rect, f32) {
    drawn_caret(input).expect("a focused field draws its caret")
}

/// How lit the caret is, out when it is not drawn at all.
fn caret_lit(input: &Input) -> f32 {
    drawn_caret(input).map_or(0.0, |(_, lit)| lit)
}

/// **The caret goes where the letters went.** A field inherits its alignment from the region around it — a centered column of chrome hands one down — and the text is placed by the shaper while the caret is placed here, so the two have to answer the same question. They did not: the letters sat in the middle of the box and the caret against its left edge, a whole field's width away from the text it was in.
#[test]
fn the_caret_follows_the_alignment_the_text_was_drawn_with() {
    let left = caret_of(&aligned_input("hola", TextAlign::Start).0).0.x;
    let middle = caret_of(&aligned_input("hola", TextAlign::Center).0).0.x;
    let at_the_end = caret_of(&aligned_input("hola", TextAlign::End).0).0;
    let right = at_the_end.x;

    assert!(
        middle > left && right > middle,
        "el cursor no sigue la alineación: {left} / {middle} / {right}"
    );
    assert!(
        (at_the_end.x + at_the_end.width - 200.0).abs() < 1.0,
        "alineado a la derecha el cursor queda contra el borde, no en {right}"
    );
}

/// **A caret that does not blink is a caret nobody finds** — a hairline of ink that may be sitting in an empty field, and the eye goes to what changes.
#[test]
fn the_caret_blinks_while_the_field_holds_the_keyboard() {
    let (input, _built) = aligned_input("hola", TextAlign::Start);
    motion_core::reset();
    input.editor.blink.follow(true);

    let start = reactive_core::thread_clock_now();
    tick_at(start);
    let lit = caret_lit(&input);
    tick_at(start + Duration::from_millis(700));
    let out = caret_lit(&input);

    assert!(lit > 0.9, "el cursor empieza encendido, no en {lit}");
    assert!(out < 0.1, "y se apaga a la mitad del ciclo, no en {out}");
}

/// And it is lit again by the key, so it is never missing at the moment somebody is looking for it.
#[test]
fn typing_lights_the_caret_again() {
    let (mut input, _, _built) = focused_input("hola");
    motion_core::reset();
    input.editor.blink.follow(true);
    let start = reactive_core::thread_clock_now();
    tick_at(start);
    tick_at(start + Duration::from_millis(700));
    assert!(caret_lit(&input) < 0.1, "el cursor debería estar apagado");

    input.on_event(&key(Key::Char('x')));

    assert!(
        caret_lit(&input) > 0.9,
        "la tecla no volvió a encender el cursor"
    );
}

/// **The caret stands in the line, not over it.** The height came from the face's natural leading while the text was laid out at whatever the tree declared, so under a `line_height: 1.0` — a pixel face kept on its own grid — the caret hung below the descenders of the very word it was standing in.
#[test]
fn the_caret_is_as_tall_as_the_line_the_text_is_laid_out_on() {
    reset_layout_runtime();
    let value = signal("hola".to_string());
    let input = Input::new(
        value,
        Lines::One,
        LayoutStyle::new().width(200.0).height(20.0),
        || {
            let mut style = TextStyle::new(14.0, Color::BLACK);
            style.line_height = LineHeight::Times(1.0);
            style
        },
    )
    .unwrap();
    focus::request(input.editor.id);

    let tall = caret_of(&input).0.height;

    assert!(
        (tall - 14.0).abs() < 0.01,
        "una línea de 1.0 sobre 14 mide 14, no {tall}"
    );
    assert!(
        crate::text_metrics::line_height(14.0) > 14.5,
        "la natural es más alta, que es lo que hacía el cursor demasiado largo"
    );
}

/// Escape is a key a focused field eats, so an application watching from the outside cannot tell it from a click elsewhere — and where losing focus commits, those are opposite answers.
#[test]
fn escape_says_so_before_it_hands_the_keyboard_back() {
    let (mut input, _, _built) = focused_input("hola");
    let given_up = Rc::new(std::cell::Cell::new(false));
    let said = Rc::clone(&given_up);
    input = input.on_cancel(move || said.set(true));

    input.on_event(&key(Key::Named(NamedKey::Escape)));

    assert!(given_up.get(), "el campo se rindió sin decirlo");
    assert!(!focus::is_focused(input.editor.id), "y soltó el teclado");
}

/// The other half of the blink, and the one that decides what the window costs: a sequence registered with the ticker is a standing request to redraw, so a field nobody is typing into must not be running one.
#[test]
fn a_field_without_the_keyboard_asks_for_no_frames() {
    motion_core::reset();
    let (input, _built) = aligned_input("hola", TextAlign::Start);
    input.editor.blink.follow(false);
    tick_at(reactive_core::thread_clock_now());
    assert!(
        !motion_core::has_active(),
        "un campo sin el teclado sigue pidiendo cuadros"
    );
}

/// The guard a global shortcut handler consults ([`focus::text_entry_takes_key`]) is a second list of what this editor eats, kept apart from `edit` because it has to answer without running the edit. A key added here and not there re-opens the bug it exists for: typing that also fires the app's shortcuts.
#[test]
fn the_shortcut_guard_covers_every_key_this_field_edits() {
    let plain = ModifiersState::default();
    let named = [
        NamedKey::Space,
        NamedKey::Backspace,
        NamedKey::Delete,
        NamedKey::ArrowLeft,
        NamedKey::ArrowRight,
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
        NamedKey::Home,
        NamedKey::End,
        NamedKey::Enter,
        NamedKey::Escape,
        NamedKey::Tab,
        NamedKey::PageUp,
        NamedKey::PageDown,
        NamedKey::F5,
        NamedKey::Insert,
    ];
    let keys: Vec<Key> = std::iter::once(Key::Char('3'))
        .chain(std::iter::once(Key::Char('s')))
        .chain(named.into_iter().map(Key::Named))
        .collect();
    for k in keys {
        let (mut input, _value, _built) = focused_input("hello");
        input.editor.caret.set(2);
        // Asked first, as dispatch does: a global handler decides before the field acts, and Escape proves it — the field answers by giving up the focus the guard reads.
        let guarded = focus::text_entry_takes_key(&k, plain);
        let edited = input
            .editor
            .edit(&KeyPress::typed(k.clone()).with_modifiers(plain))
            == EventResult::Handled;
        assert!(
            !edited || guarded,
            "{k:?} is edited by the field but the shortcut guard lets it through"
        );
        focus::clear();
    }
}

/// Alt with a caret key or Backspace is left to the host (back and forward through a browser's history) and the app's shortcuts wherever it is no word move: with every one of them on the PC convention, and with the vertical arrows, Home and End on a Mac, where Option moves by word along the line only.
#[test]
fn alt_with_a_caret_key_or_backspace_is_left_to_the_host_and_the_app_s_shortcuts() {
    use platform_core::{KeyboardConvention, set_keyboard_convention};
    let alt = ModifiersState {
        is_alt: true,
        ..ModifiersState::default()
    };
    let shift_alt = ModifiersState {
        is_shift: true,
        ..alt
    };
    let every = vec![
        NamedKey::ArrowLeft,
        NamedKey::ArrowRight,
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
        NamedKey::Home,
        NamedKey::End,
        NamedKey::Backspace,
    ];
    let along_no_line = vec![
        NamedKey::ArrowUp,
        NamedKey::ArrowDown,
        NamedKey::Home,
        NamedKey::End,
    ];
    for (convention, keys) in [
        (KeyboardConvention::Pc, every),
        (KeyboardConvention::Mac, along_no_line),
    ] {
        for k in keys {
            for held in [alt, shift_alt] {
                let (mut input, value, _built) = focused_input("hello");
                set_keyboard_convention(convention);
                input.editor.caret.set(2);
                let k = Key::Named(k.clone());
                assert!(!focus::text_entry_takes_key(&k, held), "{k:?} {held:?}");
                assert_eq!(
                    input
                        .editor
                        .edit(&KeyPress::typed(k.clone()).with_modifiers(held)),
                    EventResult::Ignored
                );
                assert_eq!(value.get(), "hello");
                assert_eq!(input.editor.caret.get(), 2, "{convention:?} {k:?} {held:?}");
                focus::clear();
            }
        }
    }
    set_keyboard_convention(KeyboardConvention::native());
}

#[test]
fn autofocus_makes_a_field_typable_without_a_tap() {
    reset_layout_runtime();
    focus::clear();
    let value = signal(String::new());
    let (mut input, built) = OwnedBuild::run(|| {
        Input::new(
            value,
            Lines::One,
            LayoutStyle::new().width(200.0).height(20.0),
            || TextStyle::new(14.0, Color::BLACK),
        )
        .unwrap()
        .focus_when_built()
    });
    assert!(
        focus::is_focused(input.editor.id),
        "the field holds focus from construction"
    );
    input.on_event(&key(Key::Char('x')));
    assert_eq!(value.get(), "x", "and the very first keystroke is text");
    drop(built);

    reset_layout_runtime();
    focus::clear();
    let untouched = signal(String::new());
    let (mut plain, _built) = OwnedBuild::run(|| {
        Input::new(
            untouched,
            Lines::One,
            LayoutStyle::new().width(200.0).height(20.0),
            || TextStyle::new(14.0, Color::BLACK),
        )
        .unwrap()
    });
    assert!(
        !focus::is_focused(plain.editor.id),
        "a field without autofocus is not focused for it"
    );
    plain.on_event(&key(Key::Char('x')));
    assert_eq!(untouched.get(), "");
}

/// A capital is typed with `Shift` down, as a keyboard sends it — and `Shift` is the selection modifier, so the anchor it left behind made the next keystroke replace the letter just typed. A name came out with every capital missing but the last, which no test that presses `M` where a hand presses `Shift`+`M` can see.
#[test]
fn a_capital_is_not_a_selection() {
    let (mut input, value, _built) = focused_input("");
    for (c, held) in [
        ('L', true),
        ('a', false),
        (' ', false),
        ('C', true),
        ('u', false),
        ('e', false),
        ('v', false),
        ('a', false),
    ] {
        let event = match (c, held) {
            (' ', _) => key(Key::Named(NamedKey::Space)),
            (c, true) => shifted(Key::Char(c)),
            (c, false) => key(Key::Char(c)),
        };
        input.on_event(&event);
    }
    assert_eq!(value.get(), "La Cueva");
}

/// `Shift` still selects when the key it is held with is a movement.
#[test]
fn a_shifted_arrow_still_selects() {
    let (mut input, value, _built) = focused_input("hola");
    input.on_event(&key(Key::Named(NamedKey::End)));
    for _ in 0..2 {
        input.on_event(&shifted(Key::Named(NamedKey::ArrowLeft)));
    }
    input.on_event(&key(Key::Char('y')));
    assert_eq!(value.get(), "hoy");
}

#[test]
fn typing_inserts_at_caret() {
    let (mut input, value, _built) = focused_input("");
    for c in "hi".chars() {
        input.on_event(&key(Key::Char(c)));
    }
    assert_eq!(value.get(), "hi");
    assert_eq!(input.editor.caret.get(), 2);
}

#[test]
fn backspace_and_arrows_edit_mid_string() {
    let (mut input, value, _built) = focused_input("abc");
    input.on_event(&key(Key::Named(NamedKey::ArrowLeft)));
    input.on_event(&key(Key::Named(NamedKey::ArrowLeft)));
    assert_eq!(input.editor.caret.get(), 1);
    input.on_event(&key(Key::Named(NamedKey::Backspace)));
    assert_eq!(value.get(), "bc");
    assert_eq!(input.editor.caret.get(), 0);
    input.on_event(&key(Key::Char('X')));
    assert_eq!(value.get(), "Xbc");
}

#[test]
fn keys_ignored_when_not_focused() {
    let (mut input, value, _built) = focused_input("a");
    focus::clear();
    let r = input.on_event(&key(Key::Char('z')));
    assert_eq!(r, EventResult::Ignored);
    assert_eq!(value.get(), "a", "an unfocused input must not edit");
}

#[test]
fn a_masked_field_hides_the_text_without_changing_it() {
    let (mut input, value, _built) = focused_input("");
    input = input.secret();
    for c in ['h', 'u', 'n', 't', 'e', 'r'] {
        input.on_event(&key(Key::Char(c)));
    }
    assert_eq!(
        value.get(),
        "hunter",
        "the bound signal keeps the real text, which is what a submit handler reads"
    );
    assert_eq!(
        input.editor.shown(&value.get()),
        "••••••",
        "and the screen does not"
    );

    // One per character, not per byte: a multi-byte password must not leak its length, and the caret is measured against this string.
    assert_eq!(input.editor.shown("mañana"), "••••••");
    assert_eq!(input.editor.shown(""), "");
}

#[test]
fn an_unmasked_field_is_unchanged() {
    let (input, value, _built) = focused_input("plain");
    assert_eq!(input.editor.shown(&value.get()), "plain");
}

#[test]
fn tap_focuses_and_ctrl_chord_is_ignored() {
    let (mut input, value, _built) = focused_input("hi");
    focus::clear();
    let r = input.on_event(&Event::PointerPressed {
        x: 10.0,
        y: 5.0,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    });
    assert_eq!(r, EventResult::Handled);
    assert!(
        focus::is_focused(input.editor.id),
        "a tap inside focuses the input"
    );
    let paste = chord(Key::Char('v'));
    assert_eq!(input.on_event(&paste), EventResult::Ignored);
    assert_eq!(value.get(), "hi");
}

/// A value opened for editing in place is replaced by what is typed, even when the text was written after the field was built.
#[test]
fn a_field_that_selects_on_focus_is_typed_over() {
    reset_layout_runtime();
    focus::clear();
    let value = signal(String::new());
    let mut input = Input::new(
        value,
        Lines::One,
        LayoutStyle::new().width(200.0).height(20.0),
        || TextStyle::new(14.0, Color::BLACK),
    )
    .unwrap()
    .select_on_focus();
    value.set("12.5".to_string());
    focus::request(input.editor.id);
    input.on_event(&key(Key::Char('7')));
    assert_eq!(value.get(), "7");
}

/// Building a field reads nothing on the builder's behalf, so a region that builds one is not built again each time the keyboard moves to it or a key is typed into it.
#[test]
fn a_field_is_not_built_again_as_it_takes_focus_or_is_typed_into() {
    reset_layout_runtime();
    focus::clear();
    let value = signal(String::new());
    let built = Rc::new(std::cell::Cell::new(0));
    let field = Rc::new(std::cell::Cell::new(None));
    let (counted, kept) = (Rc::clone(&built), Rc::clone(&field));
    effect(move || {
        counted.set(counted.get() + 1);
        let input = Input::new(
            value,
            Lines::One,
            LayoutStyle::new().width(200.0).height(20.0),
            || TextStyle::new(14.0, Color::BLACK),
        )
        .unwrap()
        .select_on_focus();
        kept.set(Some(input.editor.id));
        std::mem::forget(input);
    });
    focus::request(field.get().unwrap());
    value.set("7".to_string());
    assert_eq!(built.get(), 1);
}

/// A field with suggestions under it walks them with the arrows and chooses with Enter, keys the field would otherwise keep: the handler hears them first, and what it does not take still reaches the field.
#[test]
fn a_key_handler_hears_the_keys_first_and_takes_only_what_it_answers_for() {
    let (input, value, _built) = focused_input("ab");
    let submitted = Rc::new(std::cell::Cell::new(false));
    let said = Rc::clone(&submitted);
    let walked = Rc::new(std::cell::Cell::new(0));
    let counted = Rc::clone(&walked);
    let mut input = input
        .on_submit(move || said.set(true))
        .on_key(move |key, _| {
            let taken = matches!(
                key,
                Key::Named(NamedKey::ArrowDown) | Key::Named(NamedKey::Enter)
            );
            if taken {
                counted.set(counted.get() + 1);
            }
            taken
        });

    assert_eq!(
        input.on_event(&key(Key::Named(NamedKey::ArrowDown))),
        EventResult::Handled
    );
    input.on_event(&key(Key::Named(NamedKey::Enter)));
    assert!(!submitted.get(), "the handler took Enter from the field");
    input.on_event(&key(Key::Char('c')));
    assert_eq!(value.get(), "abc", "and left the letters to it");
    assert_eq!(walked.get(), 2);
}

/// What inserts at the caret reads it, and leaves it after what it inserted; moving it drops a selection, which would otherwise make the next letter replace text nobody chose.
#[test]
fn the_caret_is_read_and_moved_from_outside() {
    let (mut input, value, _built) = focused_input("hello");
    let caret = input.caret();
    input.on_event(&key(Key::Named(NamedKey::ArrowLeft)));
    assert_eq!(caret.get(), 4);
    input.on_event(&chord(Key::Char('a')));
    caret.set(2);
    assert_eq!(input.editor.selection("hello"), None);
    input.on_event(&key(Key::Char('x')));
    assert_eq!(value.get(), "hexllo");
    assert_eq!(caret.peek(), 3);
}

/// The underlines drawn in a field's view, left to right.
fn underlines_of(input: &Input) -> Vec<Rect> {
    fn walk(node: &RenderNode, found: &mut Vec<Rect>) {
        match node {
            RenderNode::Primitive(DrawCommand::Rect { rect, .. })
                if rect.height == UNDERLINE_THICKNESS =>
            {
                found.push(*rect);
            }
            RenderNode::Group { children }
            | RenderNode::Element { children, .. }
            | RenderNode::Transform { children, .. }
            | RenderNode::Clip { children, .. }
            | RenderNode::Layer { children, .. } => {
                for child in children.iter() {
                    walk(child, found);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    walk(&input.view(), &mut found);
    found.sort_by(|a, b| a.x.total_cmp(&b.x));
    found
}

/// An underline sits under the letters of its run, along the bottom of the line, focused or not; an empty run is a short mark where it starts, and a run past the end of the text is drawn at the end.
#[test]
fn an_underline_runs_under_the_letters_it_is_about() {
    let (input, _, _built) = focused_input("abcdef");
    let input = input.underline(|| {
        vec![
            Underline {
                range: 2..4,
                color: Color::BLACK,
            },
            Underline {
                range: 9..9,
                color: Color::BLACK,
            },
        ]
    });
    let drawn = underlines_of(&input);
    assert_eq!(drawn.len(), 2);
    let (run, mark) = (drawn[0], drawn[1]);
    let laid =
        crate::text_metrics::laid_lines("abcdef", None, 1.0e6, &TextStyle::new(14.0, Color::BLACK));
    let clusters = &laid[0].clusters;
    let before = |byte: usize| {
        clusters
            .iter()
            .find(|cluster| cluster.bytes.start == byte)
            .map(|cluster| cluster.leading_x())
            .unwrap_or_else(|| {
                clusters
                    .iter()
                    .find(|cluster| cluster.bytes.end == byte)
                    .expect("a cluster borders every letter boundary")
                    .trailing_x()
            })
    };
    assert!((run.x - before(2)).abs() < 0.01, "{run:?}");
    assert!((run.width - (before(4) - before(2))).abs() < 0.01);
    assert!((mark.x - before(6)).abs() < 0.01, "{mark:?}");
    assert_eq!(mark.width, POINT_MARK);
    let line = crate::text_metrics::line_box(&TextStyle::new(14.0, Color::BLACK));
    assert_eq!(run.y + run.height, drawn_line(&input).y + line);

    focus::clear();
    assert_eq!(
        underlines_of(&input).len(),
        2,
        "a field without the keyboard still shows what is wrong with it"
    );
}

/// A field inherits every text property but the case: its caret and selection index the value it shows, so it shows the value as typed.
#[test]
fn a_field_shows_what_was_typed_whatever_case_it_inherits() {
    reset_layout_runtime();
    let value = reactive_core::signal("typed".to_string());
    let field =
        Input::declaring(value, Lines::One, LayoutStyle::new(), |inherited| inherited).unwrap();
    let outer = new_container(LayoutStyle::new(), &[field.layout_node()]).unwrap();
    crate::inherit::declare(
        outer,
        renderer_core::Declared::default()
            .with_text_case(renderer_core::TextCase::Upper)
            .with_underline(true),
    );
    let style = (field.editor.style)();
    assert_eq!(style.text_case, renderer_core::TextCase::AsWritten);
    assert!(style.decoration.is_drawn(), "the rest still inherits");
}

/// A key belongs to whoever held focus when it arrived. A control before the field that hands it the caret on `/` without claiming the key — a handler answering `()` — must not have the field type the `/` it was summoned by, nor anything after it.
#[test]
fn a_key_that_moves_focus_to_a_field_is_not_typed_into_it() {
    use crate::layout_item::box_item;
    use crate::styled_container::StyledContainer;
    reset_layout_runtime();
    focus::clear();
    let value = signal(String::new());
    let field = Input::new(
        value,
        Lines::One,
        LayoutStyle::new().width(200.0).height(20.0),
        || TextStyle::new(14.0, Color::BLACK),
    )
    .unwrap();
    let field_focus = field.focus_id();
    let list = StyledContainer::new(
        LayoutStyle::new().width(200.0).height(100.0),
        |_| RectStyle::default(),
        vec![],
    )
    .unwrap()
    .stop(focus::Role::Tree)
    .consumes_keys(|| {
        focus::Role::Tree.consumed_keys() | platform_core::ConsumedKeys::character('/')
    })
    .on_key(move |key: &Key| {
        if matches!(key, Key::Char('/')) {
            focus::request(field_focus);
        }
    });
    let list_focus = list.focus_id().expect("a control is focusable");
    let root = crate::container::Container::new(
        LayoutStyle::new().flex_column().width(200.0).height(200.0),
        vec![box_item(list), box_item(field)],
    )
    .unwrap();
    compute_layout(
        root.layout_node(),
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(200.0),
    )
    .unwrap();
    let mut tree = ui_tree::ComponentList::new(root);
    focus::request(list_focus);

    tree.on_event(&key(Key::Char('/')));
    assert!(
        focus::is_focused(field_focus),
        "the list handed the field the caret"
    );
    assert_eq!(
        value.get(),
        "",
        "the key that did it was the list's, not the field's"
    );
    assert!(
        !focus::is_key_target(list_focus),
        "outside a key's dispatch, the key target is whoever holds focus now"
    );

    tree.on_event(&key(Key::Char('/')));
    assert_eq!(value.get(), "/", "the next one is typed");
    focus::clear();
}

/// The line a field draws its text on, in the field's own coordinates.
fn drawn_line(input: &Input) -> Rect {
    let mut line = None;
    walk_view(&input.view(), &mut |command| {
        if let DrawCommand::Text { rect, .. } = command {
            line = Some(*rect);
        }
    });
    line.expect("the field draws its line")
}

/// The cap band of the field's style as its line is drawn: `(top, height)` inside the line.
fn field_cap_band() -> (f32, f32) {
    let mut style = TextStyle::new(14.0, Color::BLACK);
    style.line_height = LineHeight::Times(crate::text_metrics::line_box(&style) / 14.0);
    crate::text_metrics::measure_ink_bounds("H", 1_000.0, &style)
}

/// A field taller than its line places that line as a text leaf would, with the cap band in the middle of the box, and the caret stands on the line drawn.
#[test]
fn a_field_taller_than_its_line_centers_its_cap_band_and_the_caret_stands_on_it() {
    let (top, height) = field_cap_band();
    assert!(height > 0.0, "the capital inks");
    for box_height in [20.0_f32, 28.0, 31.0, 40.0] {
        let (input, _, _built) = focused_input_of("hola", box_height);
        let line = drawn_line(&input);
        let middle = line.y + top + height / 2.0;
        assert!(
            (middle - box_height / 2.0).abs() <= 0.5,
            "a {box_height}px field puts its cap band's middle at {middle}"
        );
        let caret = caret_of(&input).0;
        assert_eq!(
            (caret.y, caret.height),
            (line.y, line.height),
            "the caret stands on the line"
        );
        focus::clear();
    }
}

/// A field leaving an odd number of rows around its cap band puts the spare one below it, as a label does.
#[test]
fn a_field_puts_an_odd_spare_row_below_the_cap_band() {
    let (top, height) = field_cap_band();
    for box_height in 20..32 {
        let box_height = box_height as f32;
        let (input, _, _built) = focused_input_of("hola", box_height);
        let above = drawn_line(&input).y + top;
        let below = box_height - above - height;
        assert_eq!(
            below - above,
            ((box_height - height) as u32 % 2) as f32,
            "a {box_height}px field leaves {above} above the cap band and {below} below"
        );
        focus::clear();
    }
}

/// A field and a label of one style side by side in a row, each as tall as the row, put their cap bands at one height, so a form's text lines up whatever is editable.
#[test]
fn a_field_and_a_label_beside_it_share_the_cap_band() {
    reset_layout_runtime();
    let style = || TextStyle::new(14.0, Color::BLACK);
    let label = crate::Text::new(|| "Name".to_string(), LayoutStyle::new(), style).unwrap();
    let input = Input::new(
        signal("Ada".to_string()),
        Lines::One,
        LayoutStyle::new().width(200.0),
        style,
    )
    .unwrap();
    let row = new_container(
        LayoutStyle::new().flex_row().gap(8.0).height(32.0),
        &[label.layout_node(), input.layout_node()],
    )
    .unwrap();
    compute_layout(
        row,
        AvailableSpace::Definite(400.0),
        AvailableSpace::Definite(32.0),
    )
    .unwrap();
    fn line_of(node: &RenderNode) -> Option<Rect> {
        let mut line = None;
        walk_view(node, &mut |command| {
            if let DrawCommand::Text { rect, .. } = command {
                line = Some(*rect);
            }
        });
        line
    }
    let label_line = line_of(&label.view()).expect("the label draws");
    let field_line = line_of(&input.view()).expect("the field draws");
    assert_eq!(
        (label_line.y, label_line.height),
        (field_line.y, field_line.height),
        "the label and the field draw their lines alike"
    );
}

/// The selection is drawn on the line the text is, in a field taller than it.
#[test]
fn the_selection_follows_the_line_the_text_is_drawn_on() {
    let (mut input, _, _built) = focused_input_of("hola", 40.0);
    input.on_event(&shifted(Key::Named(NamedKey::ArrowLeft)));
    input.on_event(&shifted(Key::Named(NamedKey::ArrowLeft)));
    let line = drawn_line(&input);
    let mut bands = Vec::new();
    walk_view(&input.view(), &mut |command| {
        if let DrawCommand::Rect { rect, .. } = command
            && rect.width > CARET_WIDTH
        {
            bands.push(*rect);
        }
    });
    assert_eq!(bands.len(), 1, "one band under the two letters: {bands:?}");
    assert_eq!((bands[0].y, bands[0].height), (line.y, line.height));
    focus::clear();
}

/// A press anywhere along the line lands between the letters drawn under it, in a field taller than its line.
#[test]
fn a_press_lands_on_the_letter_drawn_under_it() {
    let style = TextStyle::new(14.0, Color::BLACK);
    let before = crate::text_metrics::measure_text("ho", None, 1.0e6, &style).0;
    for row in [0.1_f32, 0.5, 0.9] {
        let (mut input, value, _built) = focused_input_of("hola", 40.0);
        let line = drawn_line(&input);
        let (x, y) = (
            f64::from(before + 0.5),
            f64::from(line.y + line.height * row),
        );
        input.on_event(&Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            count: None,
        });
        input.on_event(&Event::PointerReleased {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
            delivery: Delivery::Direct,
        });
        input.on_event(&key(Key::Char('X')));
        assert_eq!(
            value.get(),
            "hoXla",
            "a press at {y} on the line lands after \"ho\""
        );
        focus::clear();
    }
}

/// A part of a date pressed while it holds the keyboard is typed over whole, wherever the press lands, as it is when the keyboard comes to it.
#[test]
fn a_field_that_selects_on_press_is_typed_over_wherever_it_is_pressed() {
    let style = TextStyle::new(14.0, Color::BLACK);
    let before = crate::text_metrics::measure_text("0", None, 1.0e6, &style).0;
    let (input, value, _built) = focused_input_of("05", 40.0);
    let mut input = input.select_on_press();
    let line = drawn_line(&input);
    let (x, y) = (f64::from(before), f64::from(line.y + line.height / 2.0));
    input.on_event(&Event::PointerPressed {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        count: None,
    });
    input.on_event(&Event::PointerReleased {
        x,
        y,
        button: PointerButton::Primary,
        source: PointerSource::Mouse,
        delivery: Delivery::Direct,
    });
    input.on_event(&key(Key::Char('3')));
    assert_eq!(value.get(), "3");
    focus::clear();
}

fn ime(event: Ime) -> Event {
    Event::Ime(event)
}

fn walk_view(node: &RenderNode, visit: &mut impl FnMut(&DrawCommand)) {
    match node {
        RenderNode::Primitive(command) => visit(command),
        RenderNode::Group { children }
        | RenderNode::Element { children, .. }
        | RenderNode::Transform { children, .. }
        | RenderNode::Clip { children, .. }
        | RenderNode::Layer { children, .. } => {
            for child in children.iter() {
                walk_view(child, visit);
            }
        }
        _ => {}
    }
}

fn drawn_text(input: &Input) -> String {
    let mut drawn = String::new();
    walk_view(&input.view(), &mut |command| {
        if let DrawCommand::Text { text, .. } = command {
            drawn = text.to_string();
        }
    });
    drawn
}

/// The thin lines drawn under a composition, and the heavy one under the part being converted.
fn composition_lines(input: &Input) -> (Vec<Rect>, Vec<Rect>) {
    let (mut thin, mut heavy) = (Vec::new(), Vec::new());
    walk_view(&input.view(), &mut |command| {
        if let DrawCommand::Rect { rect, .. } = command {
            if rect.height == 1.0 {
                thin.push(*rect);
            } else if rect.height == 2.0 {
                heavy.push(*rect);
            }
        }
    });
    (thin, heavy)
}

/// **A composition is shown, not typed.** What the input method has not decided on is drawn in the field at the caret, underlined, while the value stays what was typed: an application reading it mid-word must not see half a kana.
#[test]
fn a_composition_is_drawn_at_the_caret_and_left_out_of_the_value() {
    let (mut input, value, _built) = focused_input("ab");
    input.editor.caret.set(1);
    assert_eq!(
        input.on_event(&ime(Ime::preedit("かな", Some((6, 6))))),
        EventResult::Handled
    );
    assert_eq!(drawn_text(&input), "aかなb");
    assert_eq!(value.get(), "ab");
    let (thin, heavy) = composition_lines(&input);
    assert_eq!(thin.len(), 1, "one line under the whole composition");
    assert!(heavy.is_empty(), "nothing is being converted");
    let caret = caret_of(&input).0;
    assert!(
        (caret.x - (thin[0].x + thin[0].width)).abs() < 0.5,
        "the caret stands where the input method put it, at the end of the composition"
    );
}

#[test]
fn the_part_being_converted_is_marked_and_has_no_caret() {
    let (mut input, _, _built) = focused_input("");
    input.on_event(&ime(Ime::preedit("日本語", Some((3, 9)))));
    let (thin, heavy) = composition_lines(&input);
    assert_eq!((thin.len(), heavy.len()), (1, 1));
    assert!(heavy[0].x > thin[0].x, "the converted part starts after 日");
    let mut caret = None;
    walk_view(&input.view(), &mut |command| {
        if let DrawCommand::Rect { rect, .. } = command
            && rect.width == CARET_WIDTH
        {
            caret = Some(*rect);
        }
    });
    assert_eq!(caret, None);
}

/// **A commit is typed once.** The composition goes and its text lands at the caret, which ends up after it.
#[test]
fn a_commit_inserts_its_text_once_at_the_caret() {
    let (mut input, value, _built) = focused_input("ab");
    input.editor.caret.set(1);
    input.on_event(&ime(Ime::preedit("か", Some((3, 3)))));
    input.on_event(&ime(Ime::preedit("", None)));
    input.on_event(&ime(Ime::Commit("可".into())));
    assert_eq!(value.get(), "a可b");
    assert_eq!(input.editor.caret.get(), 4);
    assert_eq!(drawn_text(&input), "a可b", "the composition is gone");
}

/// The behavior typing has, for the text an input method types: a selection gives way to the composition as soon as it starts.
#[test]
fn a_composition_replaces_the_selection() {
    let (mut input, value, _built) = focused_input("hello");
    input.on_event(&chord(Key::Char('a')));
    input.on_event(&ime(Ime::preedit("x", None)));
    assert_eq!(value.get(), "");
    assert_eq!(drawn_text(&input), "x");
    input.on_event(&ime(Ime::Commit("x".into())));
    assert_eq!(value.get(), "x");
}

/// What an input method sends for a letter it had nothing to compose for: a commit without a composition, typed over the selection like a key.
#[test]
fn a_commit_without_a_composition_types_over_the_selection() {
    let (mut input, value, _built) = focused_input("hello");
    input.on_event(&shifted(Key::Named(NamedKey::ArrowLeft)));
    input.on_event(&ime(Ime::Commit("p".into())));
    assert_eq!(value.get(), "hellp");
    assert_eq!(input.editor.selection("hellp"), None);
}

/// An abandoned composition leaves the text as it was.
#[test]
fn an_emptied_composition_inserts_nothing() {
    let (mut input, value, _built) = focused_input("ab");
    input.on_event(&ime(Ime::preedit("か", None)));
    input.on_event(&ime(Ime::preedit("", None)));
    input.on_event(&ime(Ime::Commit(String::new())));
    assert_eq!(value.get(), "ab");
    assert_eq!(drawn_text(&input), "ab");
}

/// While the input method composes, the keys are its own: a Backspace that reached the field anyway must not delete what is already typed.
#[test]
fn keys_that_reach_a_composing_field_edit_nothing() {
    let (mut input, value, _built) = focused_input("ab");
    input.on_event(&ime(Ime::preedit("か", None)));
    assert_eq!(
        input.on_event(&key(Key::Named(NamedKey::Backspace))),
        EventResult::Handled
    );
    assert_eq!(value.get(), "ab");
}

#[test]
fn a_single_line_field_keeps_the_first_line_of_a_commit() {
    let (mut input, value, _built) = focused_input("");
    input.on_event(&ime(Ime::Commit("one\ntwo".into())));
    assert_eq!(value.get(), "one");
}

#[test]
fn a_field_without_the_keyboard_hears_no_composition() {
    let (mut input, value, _built) = focused_input("ab");
    focus::clear();
    assert_eq!(
        input.on_event(&ime(Ime::Commit("x".into()))),
        EventResult::Ignored
    );
    assert_eq!(value.get(), "ab");
}

/// **The keyboard leaving keeps the word on screen.** The input method is turned off with the field, so it will never commit what it was composing: the field types it itself, as a browser's field does, rather than lose it.
#[test]
fn losing_the_keyboard_types_the_composition_in() {
    let (mut input, value, _built) = focused_input("ab");
    input.on_event(&ime(Ime::preedit("か", None)));
    focus::clear();
    assert_eq!(value.get(), "abか");
    focus::request(input.editor.id);
    assert_eq!(
        drawn_text(&input),
        "abか",
        "and shows it once, not as a composition"
    );
    assert_eq!(input.editor.caret.get(), 5);
}

/// A masked field masks what is composed too.
#[test]
fn a_masked_field_masks_its_composition() {
    let (input, _, _built) = focused_input("ab");
    let mut input = input.secret();
    input.on_event(&ime(Ime::preedit("か", None)));
    assert_eq!(drawn_text(&input), "•••");
}

/// The caret an input method is told about is the caret that is drawn, whichever way the surface and the text write.
#[test]
fn the_reported_caret_is_the_drawn_one_in_a_right_to_left_surface() {
    crate::context::set_direction(i18n_core::Direction::Rtl);
    let (input, _built) = aligned_input("\u{5e9}\u{5dc}\u{5d5}\u{5dd}", TextAlign::Start);
    let drawn = caret_of(&input).0;
    let reported = crate::peek_ime_target().expect("the field holds the keyboard");
    crate::context::set_direction(i18n_core::Direction::Ltr);
    assert_eq!(reported.caret, drawn);
    assert!(drawn.x > 100.0, "the line starts at the right: {drawn:?}");
}

/// What a document reads off the field's own element while it holds the keyboard.
fn editing_of(input: &Input) -> Option<renderer_core::Editing> {
    let document = crate::on_a_document();
    let mut editing = None;
    if let RenderNode::Element { element, .. } = input.view() {
        editing = element.editing.clone();
    }
    drop(document);
    editing
}

/// A document is told where the caret is on the field's own element, so the element the browser types into can stand there.
#[test]
fn a_document_reads_the_caret_off_the_field_s_element() {
    let (input, _, _built) = focused_input("ab");
    let editing = editing_of(&input).expect("the focused field says what it shows");
    assert_eq!(editing.caret(), caret_of(&input).0);
}

/// A document is told what the field holds and what is selected in it, which is what a screen reader reads back.
#[test]
fn a_document_reads_the_value_and_the_selection_off_the_field_s_element() {
    let (mut input, _, _built) = focused_input("señal");
    input.on_event(&key(Key::Named(NamedKey::End)));
    input.on_event(&shifted(Key::Named(NamedKey::ArrowLeft)));
    input.on_event(&shifted(Key::Named(NamedKey::ArrowLeft)));
    let editing = editing_of(&input).expect("the focused field says what it shows");
    assert_eq!(editing.text(), "señal");
    assert_eq!((editing.anchor(), editing.focus()), (6, 4));
}

/// A secret field tells a document its mask, never what was typed, with the selection counted in mask characters.
#[test]
fn a_secret_field_shows_a_document_only_its_mask() {
    let (input, _, _built) = focused_input("mañana");
    let input = input.secret();
    let editing = editing_of(&input).expect("the focused field says what it shows");
    assert!(editing.secret());
    assert_eq!(editing.text(), "••••••");
    let end = "••••••".len();
    assert_eq!((editing.anchor(), editing.focus()), (end, end));
}

/// A field without the keyboard tells a document nothing about what it shows.
#[test]
fn an_unfocused_field_carries_no_editing_state() {
    let (input, _, _built) = focused_input("ab");
    focus::clear();
    assert_eq!(editing_of(&input), None);
}

fn pasted(text: &str) -> Event {
    Event::Paste { text: text.into() }
}

/// With no hook a paste is inserted as it came, replacing the selection.
#[test]
fn a_paste_without_a_hook_replaces_the_selection() {
    let (mut input, value, _built) = focused_input("hello");
    input.on_event(&shifted(Key::Named(NamedKey::ArrowLeft)));
    input.on_event(&shifted(Key::Named(NamedKey::ArrowLeft)));
    assert_eq!(input.on_event(&pasted("p!")), EventResult::Handled);
    assert_eq!(value.get(), "help!");
    assert_eq!(input.editor.caret_at(&value.get()), 5);
}

/// The hook's text goes in where the pasted one would have, and what it was given is what arrived.
#[test]
fn a_hook_can_insert_other_text_in_place_of_the_selection() {
    let (input, value, _built) = focused_input("hello world");
    let heard = Rc::new(RefCell::new(Vec::new()));
    let hearing = Rc::clone(&heard);
    let mut input = input.on_paste(move |request| {
        hearing.borrow_mut().push(request.pasted.to_string());
        PasteAnswer::Insert(request.pasted.to_uppercase())
    });
    input.on_event(&chord(Key::Char('a')));
    input.on_event(&pasted("abc"));
    assert_eq!(value.get(), "ABC");
    assert_eq!(*heard.borrow(), ["abc"]);

    input.on_event(&pasted("x"));
    assert_eq!(
        value.get(),
        "ABCX",
        "with nothing selected it goes in at the caret"
    );
}

/// The application took the paste: the field inserts nothing and keeps its selection, and the application's own change to the value stands.
#[test]
fn a_paste_the_app_handled_inserts_nothing() {
    let (input, value, _built) = focused_input("hello");
    let taken = value;
    let mut input = input.on_paste(move |request| {
        taken.set(format!("app:{}", request.pasted));
        PasteAnswer::HandledByApp
    });
    assert_eq!(input.on_event(&pasted("block")), EventResult::Handled);
    assert_eq!(value.get(), "app:block");
}

#[test]
fn a_handled_paste_leaves_the_text_and_the_selection_alone() {
    let (input, value, _built) = focused_input("hello");
    let mut input = input.on_paste(|_| PasteAnswer::HandledByApp);
    input.on_event(&chord(Key::Char('a')));
    input.on_event(&pasted("block"));
    assert_eq!(value.get(), "hello");
    assert_eq!(input.editor.selection("hello"), Some((0, 5)));
}

/// An application that keeps a step per change of the value, as an undo does, finds one step for a transformed paste: the text from before it.
#[test]
fn a_transformed_paste_is_one_change_of_the_value() {
    let (input, value, _built) = focused_input("hello world");
    let steps = Rc::new(RefCell::new(Vec::<String>::new()));
    let kept = Rc::clone(&steps);
    reactive_core::effect(move || kept.borrow_mut().push(value.get()));
    let mut input = input.on_paste(|request| PasteAnswer::Insert(format!("<{}>", request.pasted)));
    input.on_event(&chord(Key::Char('a')));
    steps.borrow_mut().clear();

    input.on_event(&pasted("one two"));

    assert_eq!(value.get(), "<one two>");
    assert_eq!(
        *steps.borrow(),
        ["<one two>"],
        "no step between the cut and the insert"
    );
}

/// A field of one line flattens what the hook answers as it flattens a paste with no hook.
#[test]
fn a_single_line_field_keeps_one_line_whatever_the_hook_answers() {
    let (input, value, _built) = focused_input("");
    let mut input =
        input.on_paste(|request| PasteAnswer::Insert(format!("{}\nmore", request.pasted)));
    input.on_event(&pasted("a"));
    assert!(!value.get().contains('\n'), "{:?}", value.get());
}

/// Only the field that holds the keyboard hears a paste.
#[test]
fn a_paste_is_not_taken_by_a_field_that_is_not_the_keyboard_target() {
    let (mut input, value, _built) = focused_input("hi");
    focus::clear();
    assert_eq!(input.on_event(&pasted("x")), EventResult::Ignored);
    assert_eq!(value.get(), "hi");
}

/// The hook is told what the paste lands on: the value as it stands and the bytes it replaces, the caret as an empty range.
#[test]
fn a_hook_is_told_the_text_and_the_selection_the_paste_replaces() {
    let (input, _value, _built) = focused_input("hello world");
    let heard = Rc::new(RefCell::new(Vec::new()));
    let hearing = Rc::clone(&heard);
    let mut input = input.on_paste(move |request| {
        hearing
            .borrow_mut()
            .push((request.text.to_string(), request.selection));
        PasteAnswer::HandledByApp
    });
    input.on_event(&pasted("x"));
    input.on_event(&chord(Key::Char('a')));
    input.on_event(&pasted("x"));
    let heard = heard.borrow();
    assert_eq!(heard[0], ("hello world".to_string(), 11..11));
    assert_eq!(heard[1], ("hello world".to_string(), 0..11));
}

/// What a field draws in is followed with its own amendment, so a box sizing itself from the field's lines reads the lines the field draws.
#[test]
fn a_field_s_text_follows_the_size_it_draws_at() {
    reset_layout_runtime();
    let size = signal(10.0f32);
    let text = signal(crate::BoxText::initial());
    let _field = Input::new(
        signal(String::new()),
        Lines::One,
        LayoutStyle::new(),
        move || TextStyle::new(size.get(), Color::BLACK).with_line_height(2.0),
    )
    .unwrap()
    .track_text(text);
    assert_eq!((text.get().em, text.get().line), (10.0, 20.0));
    size.set(12.0);
    assert_eq!((text.get().em, text.get().line), (12.0, 24.0));
}

/// A field answers the clipboard chords with the primary modifier alone held and keeps no other chord of their letters, so Mod+Shift+V, Mod+Alt+C and the like reach the app's commands while the field has the caret, under either convention.
#[test]
fn a_clipboard_letter_with_more_than_the_primary_modifier_reaches_the_app_s_shortcuts() {
    use crate::layout_item::box_item;
    use crate::styled_container::StyledContainer;
    use crate::test_support::{Ran, bound};
    use crate::{CommandScope, CommandTable};
    use platform_core::KeyboardConvention;
    for convention in [KeyboardConvention::Mac, KeyboardConvention::Pc] {
        platform_core::set_keyboard_convention(convention);
        reset_layout_runtime();
        focus::clear();
        let value = signal("uno dos".to_string());
        let ran = Ran::default();
        let ((mut tree, field_focus), _built) = OwnedBuild::run(|| {
            let field = Input::new(
                value,
                Lines::One,
                LayoutStyle::new().width(200.0).height(20.0),
                || TextStyle::new(14.0, Color::BLACK),
            )
            .unwrap();
            let field_focus = field.focus_id();
            let root = StyledContainer::new(
                LayoutStyle::new().flex_column().width(200.0).height(100.0),
                |_| RectStyle::default(),
                vec![box_item(field)],
            )
            .unwrap()
            .commands(
                ["Mod+A", "Mod+Shift+V", "Mod+Alt+C", "Mod+Shift+A"]
                    .map(|keys| CommandTable::from(bound(CommandScope::Surface, keys, keys, &ran))),
            );
            compute_layout(
                root.layout_node(),
                AvailableSpace::Definite(200.0),
                AvailableSpace::Definite(100.0),
            )
            .unwrap();
            (
                ui_tree::ComponentList::new(crate::WindowRoot::new(box_item(root))),
                field_focus,
            )
        });
        focus::request(field_focus);
        let primary = convention.primary();
        let press = |letter: char, modifiers: ModifiersState| {
            Event::KeyPressed(KeyPress::typed(Key::Char(letter)).with_modifiers(modifiers))
        };

        tree.on_event(&press('a', primary));
        assert!(
            ran.borrow().is_empty(),
            "{convention:?}: the primary modifier alone with A selects all in the field"
        );
        for (letter, more, shortcut) in [
            (
                'v',
                ModifiersState {
                    is_shift: true,
                    ..primary
                },
                "Mod+Shift+V",
            ),
            (
                'c',
                ModifiersState {
                    is_alt: true,
                    ..primary
                },
                "Mod+Alt+C",
            ),
            (
                'a',
                ModifiersState {
                    is_shift: true,
                    ..primary
                },
                "Mod+Shift+A",
            ),
        ] {
            ran.borrow_mut().clear();
            tree.on_event(&press(letter, more));
            assert_eq!(
                *ran.borrow(),
                [shortcut],
                "{convention:?}: {letter} with {more:?} is the app's shortcut"
            );
        }
        assert_eq!(
            value.get(),
            "uno dos",
            "{convention:?}: the field typed nothing"
        );
    }
    platform_core::set_keyboard_convention(KeyboardConvention::native());
    focus::clear();
}

/// A field that takes only digits leaves out every other character, however it arrives.
#[test]
fn a_field_of_digits_leaves_out_what_is_not_a_digit_however_it_arrives() {
    let (input, value, _built) = focused_input("");
    let mut input = input.characters(Characters::Digits);
    input.on_event(&key(Key::Char('4')));
    input.on_event(&key(Key::Char('a')));
    input.on_event(&key(Key::Named(NamedKey::Space)));
    input.on_event(&pasted("2-0 5"));
    input.on_event(&ime(Ime::Commit("7x".into())));
    assert_eq!(value.get(), "42057");
    assert!(focus::perform(
        input.focus_id(),
        focus::AccessAction::SetValue(renderer_core::Value::Text("9 1z8".into()))
    ));
    assert_eq!(value.get(), "918");
}

/// A refused character typed over a selection leaves the selection's text where it was.
#[test]
fn a_refused_character_typed_over_a_selection_keeps_it() {
    let (input, value, _built) = focused_input("123");
    let mut input = input.characters(Characters::Digits);
    input.on_event(&chord(Key::Char('a')));
    input.on_event(&key(Key::Char('x')));
    assert_eq!(value.get(), "123");
}

/// A capped field takes no more than its cap, counting what a selection gives back.
#[test]
fn a_capped_field_never_holds_more_than_its_cap() {
    let (input, value, _built) = focused_input("12");
    let mut input = input.max_chars(Some(4));
    input.on_event(&pasted("3456"));
    assert_eq!(value.get(), "1234");
    input.on_event(&key(Key::Char('5')));
    input.on_event(&ime(Ime::Commit("6".into())));
    assert_eq!(value.get(), "1234");
    input.on_event(&shifted(Key::Named(NamedKey::ArrowLeft)));
    input.on_event(&pasted("ab"));
    assert_eq!(value.get(), "123a");
}

/// A document is told the characters the field takes and what it may offer to fill it with.
#[test]
fn the_document_hears_what_the_field_takes_and_offers() {
    let (input, _, _built) = focused_input("");
    let input = input
        .characters(Characters::Digits)
        .autofill(Autofill::OneTimeCode);
    let editing = editing_of(&input).expect("the focused field says what it shows");
    assert_eq!(editing.characters(), Characters::Digits);
    assert_eq!(editing.autofill(), Autofill::OneTimeCode);
}

/// An undrawn field draws nothing of its own, text, caret or selection, while it still takes keys and tells the document what it holds.
#[test]
fn an_undrawn_field_draws_nothing_and_still_takes_keys() {
    let (input, value, _built) = focused_input("12");
    let mut input = input.content_hidden();
    input.on_event(&shifted(Key::Named(NamedKey::ArrowLeft)));
    input.on_event(&key(Key::Char('3')));
    assert_eq!(value.get(), "13");
    let mut painted = 0;
    walk_view(&input.view(), &mut |_| painted += 1);
    assert_eq!(painted, 0, "nothing of the field is painted");
    assert!(
        editing_of(&input).is_some(),
        "the document still reads the field"
    );
}

/// A field overwriting when full pushes what follows the caret along while its cap leaves room, then types over it, so a full code still takes a character typed inside it.
#[test]
fn a_field_overwriting_when_full_types_over_what_follows_the_caret_only_once_full() {
    let (input, value, _built) = focused_input("124");
    let mut input = input.max_chars(Some(4)).overwrites_when_full();
    input.on_event(&key(Key::Named(NamedKey::Home)));
    input.on_event(&key(Key::Named(NamedKey::ArrowRight)));
    input.on_event(&key(Key::Named(NamedKey::ArrowRight)));
    input.on_event(&key(Key::Char('3')));
    assert_eq!(value.get(), "1234", "with room left it pushes along");
    input.on_event(&key(Key::Named(NamedKey::Home)));
    input.on_event(&key(Key::Named(NamedKey::ArrowRight)));
    input.on_event(&key(Key::Char('8')));
    input.on_event(&key(Key::Char('9')));
    assert_eq!(value.get(), "1894");
    input.on_event(&pasted("765"));
    assert_eq!(value.get(), "1897");
    input.on_event(&key(Key::Char('0')));
    assert_eq!(value.get(), "1897", "past the cap nothing is taken");
}

/// A field keeping capitals turns every letter that goes in into one, whichever way it arrives, and tells the document so.
#[test]
fn a_field_keeping_capitals_holds_every_letter_as_one() {
    let (input, value, _built) = focused_input("");
    let mut input = input.letter_case(LetterCase::Upper);
    input.on_event(&key(Key::Char('a')));
    input.on_event(&pasted("b7c"));
    input.on_event(&ime(Ime::Commit("d".into())));
    assert_eq!(value.get(), "AB7CD");
    let editing = editing_of(&input).expect("the focused field says what it shows");
    assert_eq!(editing.letter_case(), LetterCase::Upper);
}

/// A masked field keeps what was typed to itself: the copy and cut chords put nothing on the clipboard and take nothing out of the field, as a password field does; revealed, it is copied from as any other field.
#[test]
fn a_masked_field_cannot_be_copied_or_cut_until_it_is_revealed() {
    crate::test_support::install_thread_clipboard();
    let (input, value, _built) = focused_input("hunter");
    let shown = signal(false);
    let mut input = input.secret().revealed(move || shown.get());
    crate::test_support::take_copied();
    input.on_event(&chord(Key::Char('a')));
    assert_eq!(input.on_event(&chord(Key::Char('c'))), EventResult::Handled);
    assert_eq!(input.on_event(&chord(Key::Char('x'))), EventResult::Handled);
    assert_eq!(crate::test_support::take_copied(), None);
    assert_eq!(value.get(), "hunter");

    shown.set(true);
    input.on_event(&chord(Key::Char('c')));
    assert_eq!(
        crate::test_support::take_copied().as_deref(),
        Some("hunter")
    );
}

/// Revealed, a secret field shows and tells a document what it holds, and masks it again once it is hidden; the caret stays where it was.
#[test]
fn a_revealed_secret_field_is_shown_as_it_is_until_hidden_again() {
    let (input, value, _built) = focused_input("mañana");
    let shown = signal(false);
    let input = input.secret().revealed(move || shown.get());
    assert_eq!(input.editor.shown(&value.get()), "••••••");

    shown.set(true);
    assert_eq!(input.editor.shown(&value.get()), "mañana");
    let editing = editing_of(&input).expect("the focused field says what it shows");
    assert!(!editing.secret());
    assert_eq!(editing.text(), "mañana");
    assert_eq!(input.editor.caret_at(&value.get()), "mañana".len());

    shown.set(false);
    assert_eq!(input.editor.shown(&value.get()), "••••••");
    assert!(editing_of(&input).is_some_and(|editing| editing.secret()));
}

/// The kind of text a field holds reaches whoever raises a keyboard for it, and nothing it holds is filtered by it.
#[test]
fn a_field_tells_a_document_the_kind_of_text_it_holds_and_takes_any_character() {
    let (input, value, _built) = focused_input("");
    let mut input = input.text_kind(TextKind::Email);
    for c in ['a', '@', 'b'] {
        input.on_event(&key(Key::Char(c)));
    }
    assert_eq!(value.get(), "a@b");
    let editing = editing_of(&input).expect("the focused field says what it shows");
    assert_eq!(editing.kind(), TextKind::Email);
}

/// The direction the text of a field of `kind` is read in, on a surface read right to left.
fn read_on_a_right_to_left_surface(kind: TextKind) -> i18n_core::Direction {
    reset_layout_runtime();
    crate::context::set_direction(i18n_core::Direction::Rtl);
    let value = signal("ada@example.com".to_string());
    let ((input, root), _built) = OwnedBuild::run(|| {
        let input = Input::new(
            value,
            Lines::One,
            LayoutStyle::new().width(200.0).height(20.0),
            || TextStyle::new(14.0, Color::BLACK),
        )
        .unwrap()
        .text_kind(kind);
        let root = new_container(
            LayoutStyle::new().flex_column().width(200.0).height(100.0),
            &[input.layout_node()],
        )
        .unwrap();
        (input, root)
    });
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    let mut read = None;
    walk_view(&input.view(), &mut |command| {
        if let DrawCommand::Text { style, .. } = command {
            read = Some(style.direction);
        }
    });
    crate::context::set_direction(i18n_core::Direction::Ltr);
    read.expect("the field draws what it holds")
}

/// An address, a phone number or a number is written left to right whatever the language, so a field holding one reads it so on a right-to-left surface, where a field of words reads right to left.
#[test]
fn a_field_of_an_address_a_phone_or_a_number_reads_left_to_right_on_a_right_to_left_surface() {
    use i18n_core::Direction;
    for kind in [
        TextKind::Email,
        TextKind::Url,
        TextKind::Phone,
        TextKind::Digits,
        TextKind::Decimal,
        TextKind::Number,
    ] {
        assert_eq!(
            read_on_a_right_to_left_surface(kind),
            Direction::Ltr,
            "{kind:?}"
        );
    }
    assert_eq!(
        read_on_a_right_to_left_surface(TextKind::Text),
        Direction::Rtl
    );
}

/// The direction the hint of an empty field of `kind` is drawn in on a right-to-left surface.
fn hint_read_on_a_right_to_left_surface(
    kind: TextKind,
    hint: &'static str,
) -> i18n_core::Direction {
    reset_layout_runtime();
    crate::context::set_direction(i18n_core::Direction::Rtl);
    let value = signal(String::new());
    let ((input, root), _built) = OwnedBuild::run(|| {
        let input = Input::new(
            value,
            Lines::One,
            LayoutStyle::new().width(200.0).height(20.0),
            || TextStyle::new(14.0, Color::BLACK),
        )
        .unwrap()
        .placeholder(hint)
        .text_kind(kind);
        let root = new_container(
            LayoutStyle::new().flex_column().width(200.0).height(100.0),
            &[input.layout_node()],
        )
        .unwrap();
        (input, root)
    });
    compute_layout(
        root,
        AvailableSpace::Definite(200.0),
        AvailableSpace::Definite(100.0),
    )
    .unwrap();
    let mut read = None;
    walk_view(&input.view(), &mut |command| {
        if let DrawCommand::Text { text, style, .. } = command
            && **text == *hint
        {
            read = Some(style.direction);
        }
    });
    crate::context::set_direction(i18n_core::Direction::Ltr);
    read.expect("the empty field draws its hint")
}

/// A field of a kind written left to right shows its hint in the direction of the hint's own words, as a document's `dir="auto"` field does: an Arabic hint reads right to left, from the right, and a Latin one or one with no letter left to right. A field of words shows its hint in the page's direction whatever it is written in.
#[test]
fn the_hint_of_a_field_written_left_to_right_reads_in_its_own_direction() {
    use i18n_core::Direction;
    for kind in [
        TextKind::Email,
        TextKind::Url,
        TextKind::Phone,
        TextKind::Digits,
    ] {
        assert_eq!(
            hint_read_on_a_right_to_left_surface(kind, "البريد الإلكتروني"),
            Direction::Rtl,
            "{kind:?}"
        );
        assert_eq!(
            hint_read_on_a_right_to_left_surface(kind, "name@example.com"),
            Direction::Ltr,
            "{kind:?}"
        );
        assert_eq!(
            hint_read_on_a_right_to_left_surface(kind, "+1 555 0100"),
            Direction::Ltr,
            "{kind:?}"
        );
    }
    assert_eq!(
        hint_read_on_a_right_to_left_surface(TextKind::Text, "Search"),
        Direction::Rtl
    );
}

#[test]
fn a_hint_and_the_limits_of_a_field_follow_the_state_they_read() {
    let (input, value, _built) = focused_input("");
    let long = signal(false);
    let mut input = input
        .placeholder(Reactive::of(move || match long.get() {
            true => "Up to four letters".to_string(),
            false => "Two letters".to_string(),
        }))
        .max_chars(Reactive::of(move || Some(if long.get() { 4 } else { 2 })));
    let hint = |input: &Input| {
        let mut drawn = None;
        walk_view(&input.view(), &mut |command| {
            if let DrawCommand::Text { text, .. } = command {
                drawn = Some(text.to_string());
            }
        });
        drawn
    };
    assert_eq!(hint(&input).as_deref(), Some("Two letters"));

    long.set(true);
    assert_eq!(hint(&input).as_deref(), Some("Up to four letters"));
    for c in "abcdef".chars() {
        input.on_event(&key(Key::Char(c)));
    }
    assert_eq!(value.get(), "abcd");
}
