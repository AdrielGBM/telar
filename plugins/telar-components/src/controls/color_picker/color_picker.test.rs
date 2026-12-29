use std::cell::RefCell;
use std::rc::Rc;

use telar::testing::{Scoped, key_with, named, press, release, route};
use telar::{
    AvailableSpace, ComponentList, Direction, Event, Handler, NamedKey, compute_layout, focus,
    new_container, relayout_if_dirty,
};

use super::*;

/// Within a step or two of eight bits a channel: a press lands on a pixel, not on the exact edge of the area.
fn close(a: Color, b: Color) -> bool {
    a.to_rgba8()
        .iter()
        .zip(b.to_rgba8())
        .all(|(x, y)| x.abs_diff(y) <= 2)
}

#[test]
fn hsv_and_rgb_name_the_same_colors() {
    let red = Color::rgb(1.0, 0.0, 0.0);
    assert_eq!(to_hsv(red), (Some(0.0), 1.0, 1.0));
    let green = from_hsv(
        Hsv {
            h: 120.0,
            s: 1.0,
            v: 1.0,
        },
        1.0,
    );
    assert!(close(green, Color::rgb(0.0, 1.0, 0.0)));
    for color in [
        Color::from_rgb_u8(51, 102, 153),
        Color::from_rgb_u8(230, 25, 128),
        Color::from_rgb_u8(77, 77, 25),
    ] {
        let (h, s, v) = to_hsv(color);
        let back = from_hsv(
            Hsv {
                h: h.unwrap(),
                s,
                v,
            },
            1.0,
        );
        assert_eq!(
            back.to_rgba8(),
            color.to_rgba8(),
            "{color:?} came back {back:?}"
        );
    }
}

#[test]
fn a_gray_has_no_hue_of_its_own() {
    assert_eq!(to_hsv(Color::rgb(0.5, 0.5, 0.5)).0, None);
    let shown = Hsv {
        h: 200.0,
        s: 0.7,
        v: 0.4,
    };
    let gray = Picker::hsv_keeping(Color::rgb(0.5, 0.5, 0.5), shown);
    assert_eq!((gray.h, gray.s), (200.0, 0.0), "the hue stays where it was");
    let black = Picker::hsv_keeping(Color::BLACK, shown);
    assert_eq!(
        (black.h, black.s, black.v),
        (200.0, 0.7, 0.0),
        "black keeps the hue and the saturation"
    );
}

#[test]
fn hex_carries_the_alpha_only_when_it_is_shown_and_not_opaque() {
    assert_eq!(hex_of(Color::rgb(1.0, 0.0, 0.0), true), "#ff0000");
    assert_eq!(hex_of(Color::rgba(1.0, 0.0, 0.0, 0.5), true), "#ff000080");
    assert_eq!(hex_of(Color::rgba(1.0, 0.0, 0.0, 0.5), false), "#ff0000");
}

fn laid_out(props: ColorPickerProps, width: f32, height: f32) -> Scoped<ComponentList> {
    telar::testing::scoped(|| {
        let picker = color_picker(props).unwrap();
        let root = new_container(
            LayoutStyle::new().flex_column().width(width).height(height),
            &[picker.layout_node()],
        )
        .unwrap();
        compute_layout(
            root,
            AvailableSpace::Definite(width),
            AvailableSpace::Definite(height),
        )
        .unwrap();
        ComponentList::new(picker)
    })
}

struct Mounted {
    tree: Scoped<ComponentList>,
    value: RwSignal<Color>,
    changes: Rc<RefCell<Vec<Color>>>,
    commits: Rc<RefCell<Vec<(Color, Color)>>>,
}

impl Mounted {
    fn new(start: Color, alpha: bool) -> Self {
        crate::test_support::fresh_layout_runtime();
        telar::set_locale(telar::locale_tag!("en"));
        telar::testing::reset_keyboard();
        focus::clear();
        let value = signal(start);
        let changes = Rc::new(RefCell::new(Vec::new()));
        let commits = Rc::new(RefCell::new(Vec::new()));
        let (sink, kept) = (changes.clone(), commits.clone());
        let transaction = Transaction::new(value)
            .on_commit(move |before, after| kept.borrow_mut().push((*before, *after)));
        let props = ColorPickerProps::props()
            .label("Color")
            .label_hidden(true)
            .transaction(transaction)
            .alpha(alpha)
            .children(swatches(vec![
                (Color::rgb(1.0, 0.0, 0.0), "Red"),
                (Color::rgb(0.0, 0.0, 1.0), "Blue"),
            ]))
            .on_change(move |color| sink.borrow_mut().push(color))
            .build();
        let mut mounted = Self {
            tree: laid_out(props, 400.0, 500.0),
            value,
            changes,
            commits,
        };
        mounted.settle();
        mounted
    }

    fn settle(&mut self) {
        relayout_if_dirty();
        let _ = self.tree.commands();
    }

    fn send(&mut self, event: Event) {
        route(&mut self.tree, &event);
        self.settle();
    }

    fn node(&self, role: Role, name: &str) -> Option<telar::AccessNode> {
        telar::inspect::snapshot(&self.tree.commands())
            .into_iter()
            .find(|node| node.role == role && node.name == name)
    }

    fn rect(&self, role: Role, name: &str) -> Rect {
        self.node(role.clone(), name)
            .unwrap_or_else(|| panic!("a {role:?} named `{name}`"))
            .rect
    }

    fn focus(&mut self, role: Role, name: &str) {
        let id = self
            .node(role, name)
            .and_then(|node| node.id)
            .expect("a focusable control");
        focus::request(id.id);
        self.settle();
    }

    fn focused_name(&self) -> String {
        let held = focus::current();
        telar::inspect::snapshot(&self.tree.commands())
            .into_iter()
            .find(|node| node.id.is_some() && node.id == held.map(telar::AccessId::own))
            .map(|node| node.name)
            .unwrap_or_default()
    }

    fn click(&mut self, x: f32, y: f32) {
        self.send(press(x as f64, y as f64));
        self.send(release(x as f64, y as f64));
    }

    fn key(&mut self, key: NamedKey) {
        self.send(named(key));
    }

    /// Presses the part named `name` at `from` of it across and halfway down, and moves the pointer to `to` of it, still held.
    fn hold(&mut self, name: &str, from: f32, to: f32) {
        let part = self.rect(Role::Slider, name);
        let y = f64::from(part.y + part.height / 2.0);
        let x = |share: f32| f64::from(part.x + share * part.width);
        self.send(press(x(from), y));
        for step in 1..=4 {
            let share = from + (to - from) * step as f32 / 4.0;
            self.send(telar::testing::moved(x(share), y));
        }
    }

    fn let_go(&mut self) {
        self.send(release(0.0, 0.0));
    }
}

#[test]
fn pressing_the_area_sets_saturation_across_and_brightness_up() {
    let mut mounted = Mounted::new(Color::rgb(1.0, 0.0, 0.0), true);
    let area = mounted.rect(Role::Slider, "Saturation");
    mounted.click(area.x + area.width - 0.5, area.y + 0.5);
    assert!(close(mounted.value.get(), Color::rgb(1.0, 0.0, 0.0)));

    mounted.click(area.x + 0.5, area.y + 0.5);
    assert!(
        close(mounted.value.get(), Color::WHITE),
        "{:?}",
        mounted.value.get()
    );
    mounted.click(area.x + area.width / 2.0, area.y + area.height - 0.5);
    assert!(close(mounted.value.get(), Color::BLACK));
    assert!(!mounted.changes.borrow().is_empty());
}

#[test]
fn the_arrows_step_the_area_and_the_sliders() {
    let mut mounted = Mounted::new(Color::rgb(0.5, 0.25, 0.25), true);
    mounted.focus(Role::Slider, "Saturation");
    mounted.key(NamedKey::ArrowUp);
    let (_, _, v) = to_hsv(mounted.value.get());
    assert!((v - 0.51).abs() < 0.005, "{v}");
    assert_eq!(
        mounted.focused_name(),
        "Brightness",
        "the arrow up moved brightness, so its slider is what a reader hears"
    );

    mounted.focus(Role::Slider, "Hue");
    mounted.key(NamedKey::End);
    let (h, _, _) = to_hsv(mounted.value.get());
    assert!(
        h.unwrap() < 1.0 || h.unwrap() > 359.0,
        "the end of the hue is red again: {h:?}"
    );
    mounted.key(NamedKey::Home);
    mounted.key(NamedKey::ArrowRight);
    let (h, _, _) = to_hsv(mounted.value.get());
    assert!(
        (h.unwrap() - 1.0).abs() < 0.01,
        "an arrow steps the hue a whole degree: {h:?}"
    );

    mounted.focus(Role::Slider, "Opacity");
    mounted.key(NamedKey::Home);
    assert_eq!(mounted.value.get().a, 0.0);
}

/// A reader meets the area as two sliders and steps each without moving the other.
#[test]
fn each_axis_of_the_area_steps_on_its_own() {
    use telar::focus::AccessAction;
    let mut mounted = Mounted::new(Color::rgb(0.5, 0.25, 0.25), true);
    let reading = |mounted: &Mounted, name: &str| {
        mounted
            .node(Role::Slider, name)
            .and_then(|node| node.value)
            .and_then(|value| value.reading())
            .map(|reading| reading.now())
            .unwrap_or_else(|| panic!("a slider named `{name}` with a value"))
    };
    let id = |mounted: &Mounted, name: &str| {
        mounted
            .node(Role::Slider, name)
            .and_then(|node| node.id)
            .expect("a focusable slider")
            .id
    };
    assert_eq!(reading(&mounted, "Saturation"), 50.0);
    assert_eq!(reading(&mounted, "Brightness"), 50.0);

    assert!(focus::perform(
        id(&mounted, "Saturation"),
        AccessAction::Increment
    ));
    mounted.settle();
    assert_eq!(reading(&mounted, "Saturation"), 51.0);
    assert_eq!(reading(&mounted, "Brightness"), 50.0, "brightness stayed");

    assert!(focus::perform(
        id(&mounted, "Brightness"),
        AccessAction::Decrement
    ));
    mounted.settle();
    assert_eq!(reading(&mounted, "Brightness"), 49.0);
    assert_eq!(reading(&mounted, "Saturation"), 51.0, "saturation stayed");

    let stops = focus::tab_order()
        .into_iter()
        .filter(|stop| [id(&mounted, "Saturation"), id(&mounted, "Brightness")].contains(&stop.id))
        .count();
    assert_eq!(stops, 1, "the two sliders are one Tab stop");
}

#[test]
fn a_typed_hex_is_applied_on_enter_and_rejected_when_it_does_not_parse() {
    let mut mounted = Mounted::new(Color::rgb(1.0, 0.0, 0.0), true);
    mounted.focus(Role::TextInput, "Hex");
    mounted.send(key_with(
        Key::Char('a'),
        ModifiersState {
            is_ctrl: true,
            ..Default::default()
        },
    ));
    for c in "#00ff00".chars() {
        mounted.send(key_with(Key::Char(c), ModifiersState::default()));
    }
    mounted.key(NamedKey::Enter);
    assert!(close(mounted.value.get(), Color::rgb(0.0, 1.0, 0.0)));

    mounted.send(key_with(
        Key::Char('a'),
        ModifiersState {
            is_ctrl: true,
            ..Default::default()
        },
    ));
    for c in "nope".chars() {
        mounted.send(key_with(Key::Char(c), ModifiersState::default()));
    }
    mounted.key(NamedKey::Enter);
    assert!(close(mounted.value.get(), Color::rgb(0.0, 1.0, 0.0)));
}

#[test]
fn a_swatch_picks_its_color_and_the_swatches_follow_the_value() {
    let mut mounted = Mounted::new(Color::rgb(0.2, 0.2, 0.2), true);
    assert_eq!(
        mounted.node(Role::Button, "Blue").unwrap().toggled,
        Some(telar::Toggled::Off)
    );
    let blue = mounted.rect(Role::Button, "Blue");
    mounted.click(blue.x + blue.width / 2.0, blue.y + blue.height / 2.0);
    assert!(close(mounted.value.get(), Color::rgb(0.0, 0.0, 1.0)));

    mounted.value.set(Color::rgb(1.0, 0.0, 0.0));
    mounted.settle();
    assert_eq!(
        mounted.node(Role::Button, "Red").unwrap().toggled,
        Some(telar::Toggled::On)
    );
}

#[test]
fn without_alpha_there_is_no_opacity_slider() {
    let mounted = Mounted::new(Color::rgb(0.2, 0.2, 0.2), false);
    assert!(mounted.node(Role::Slider, "Opacity").is_none());
    assert!(mounted.node(Role::Slider, "Hue").is_some());
}

#[derive(Clone, Default)]
struct Plain {
    pickers: Option<ColorPickerTokens>,
}

impl telar::ThemeTokens for Plain {
    fn radius_control(&self) -> f32 {
        6.0
    }
    fn register_extensions(&self, extensions: &mut telar::ThemeExtensions) {
        if let Some(pickers) = &self.pickers {
            extensions.insert(pickers.clone());
        }
    }
}

/// Every box a picker showing `start` paints, in paint order: the area first.
fn painted(
    start: Color,
    style: Option<Handler<fn(RectStyle, Rect) -> RectStyle>>,
) -> Vec<(Rect, RectStyle)> {
    crate::test_support::fresh_layout_runtime();
    telar::set_locale(telar::locale_tag!("en"));
    telar::testing::scoped(|| {
        let mut props = ColorPickerProps::props()
            .label("Color")
            .label_hidden(true)
            .value(signal(start))
            .build();
        props.style = style;
        let picker = color_picker(props).unwrap();
        telar::testing::lay_out(picker.layout_node(), 400.0, 500.0);
        ComponentList::new(picker)
    })
    .commands()
    .iter()
    .filter_map(|command| match command {
        telar::DrawCommand::Rect { rect, style } => Some((*rect, **style)),
        _ => None,
    })
    .collect()
}

#[test]
fn the_area_is_rounded_like_a_control_and_takes_the_style_amendment() {
    telar::set_theme(Plain::default());
    let (area, style) = painted(Color::rgb(0.2, 0.4, 0.8), None)[0];
    assert_eq!(style.radius, BorderRadius::all(6.0));
    assert_eq!(
        area.width,
        ColorPickerTokens::default().width(ControlSize::Regular)
    );

    let square = |s: RectStyle, _: telar::Rect| s.with_radius(BorderRadius::all(0.0));
    let (_, style) = painted(Color::rgb(0.2, 0.4, 0.8), Some(square.into()))[0];
    assert_eq!(style.radius, BorderRadius::all(0.0));
}

#[test]
fn the_picker_tokens_set_its_width_and_corner() {
    telar::set_theme(Plain {
        pickers: Some(ColorPickerTokens {
            width: Some(300.0),
            radius: Some(2.0),
            ring: None,
        }),
    });
    let (area, style) = painted(Color::rgb(0.2, 0.4, 0.8), None)[0];
    assert_eq!(area.width, 300.0);
    assert_eq!(style.radius, BorderRadius::all(2.0));
}

#[test]
fn the_area_s_thumb_is_ringed_in_what_reads_on_the_color_it_shows() {
    telar::set_theme(Plain::default());
    for shown in [Color::rgb(1.0, 1.0, 1.0), Color::rgb(0.0, 0.0, 0.0)] {
        let thumb = painted(shown, None)
            .into_iter()
            .find(|(_, style)| style.fill.is_some() && style.border.is_some())
            .map(|(_, style)| style)
            .expect("the area's thumb is filled and ringed");
        let ring = thumb.border.expect("ringed").paint.solid_color();
        assert!(
            shown.contrast_ratio(ring) >= 3.0,
            "a thumb showing {shown:?} is ringed in {ring:?}"
        );
    }
}

/// Swatches as a caller hands them: an item per color holding a disc of it.
fn swatches(colors: Vec<(Color, &'static str)>) -> telar::Children {
    telar::Children::new(move || {
        colors
            .iter()
            .map(|&(color, name)| {
                let disc = telar::Children::one(move || {
                    let disc = telar::StyledContainer::new(
                        LayoutStyle::new().width(16.0).height(16.0),
                        move |_| telar::RectStyle::default().with_fill(color),
                        vec![],
                    )?;
                    Ok(telar::box_item(disc))
                });
                crate::toggle_item(
                    crate::ToggleItemProps::props()
                        .value(color)
                        .label(name)
                        .children(disc)
                        .build(),
                )
            })
            .collect()
    })
}

impl Mounted {
    fn choose_format(&mut self, format: &str) {
        let chooser = self.rect(Role::ComboBox, "Format");
        self.click(chooser.x + 4.0, chooser.y + 4.0);
        let option = self.rect(Role::Option, format);
        self.click(option.x + 4.0, option.y + 4.0);
    }

    fn reads(&self, role: Role, name: &str) -> f64 {
        self.node(role.clone(), name)
            .and_then(|node| node.value)
            .as_ref()
            .and_then(telar::Value::reading)
            .unwrap_or_else(|| panic!("a {role:?} named `{name}` reading a number"))
            .now()
    }
}

/// In RGB the color is a field per channel, from 0 to 255, each stepping its own channel.
#[test]
fn rgb_fields_write_each_channel_of_the_color() {
    let mut mounted = Mounted::new(Color::rgb(0.2, 0.4, 0.6), true);
    mounted.choose_format("RGB");
    assert_eq!(
        [
            mounted.reads(Role::SpinButton, "Red"),
            mounted.reads(Role::SpinButton, "Green"),
            mounted.reads(Role::SpinButton, "Blue"),
            mounted.reads(Role::SpinButton, "Opacity"),
        ],
        [51.0, 102.0, 153.0, 100.0]
    );
    mounted.focus(Role::SpinButton, "Red");
    mounted.key(NamedKey::ArrowUp);
    assert_eq!(mounted.value.get().to_rgba8(), [52, 102, 153, 255]);
}

/// In HSL the color is its hue in degrees and its saturation and lightness as percentages, stepping the lightness keeping the hue.
#[test]
fn hsl_fields_write_hue_saturation_and_lightness() {
    let mut mounted = Mounted::new(Color::rgb(1.0, 0.0, 0.0), false);
    mounted.choose_format("HSL");
    assert_eq!(
        [
            mounted.reads(Role::SpinButton, "Hue"),
            mounted.reads(Role::SpinButton, "Saturation"),
            mounted.reads(Role::SpinButton, "Lightness"),
        ],
        [0.0, 100.0, 50.0]
    );
    assert!(
        mounted.node(Role::SpinButton, "Opacity").is_none(),
        "no opacity without alpha"
    );
    mounted.focus(Role::SpinButton, "Lightness");
    mounted.key(NamedKey::ArrowDown);
    let [r, g, b, _] = mounted.value.get().to_rgba8();
    assert!(
        r < 255 && r > 240 && g == 0 && b == 0,
        "a darker red: {r} {g} {b}"
    );
}

fn exposed(tree: &ComponentList) -> Vec<telar::AccessNode> {
    telar::inspect::snapshot(&tree.commands())
}

/// A disabled picker leaves every part of it unavailable, and a drag on its area changes nothing.
#[test]
fn a_disabled_picker_takes_no_change() {
    crate::test_support::fresh_layout_runtime();
    let value = signal(Color::rgb(0.2, 0.4, 0.6));
    let picker = color_picker(
        ColorPickerProps::props()
            .label("Color")
            .label_hidden(true)
            .value(value)
            .disabled(true)
            .build(),
    )
    .unwrap();
    telar::testing::lay_out(picker.layout_node(), 400.0, 500.0);
    let mut tree = ComponentList::new(picker);
    let nodes = exposed(&tree);
    for (role, name) in [
        (Role::Slider, "Hue"),
        (Role::Slider, "Saturation"),
        (Role::TextInput, "Hex"),
        (Role::ComboBox, "Format"),
    ] {
        let node = nodes
            .iter()
            .find(|node| node.role == role && node.name == name)
            .unwrap_or_else(|| panic!("{name}"));
        assert!(!node.enabled, "{name} is disabled");
    }
    let area = nodes
        .iter()
        .find(|node| node.name == "Saturation")
        .expect("the area")
        .rect;
    let (x, y) = (area.x + 10.0, area.y + area.height - 10.0);
    route(&mut tree, &press(x as f64, y as f64));
    route(&mut tree, &release(x as f64, y as f64));
    assert_eq!(value.get().to_rgba8(), Color::rgb(0.2, 0.4, 0.6).to_rgba8());
}

/// Inside a field the picker, a group of controls named by its label, is what the field describes and marks invalid, and none of its parts is.
#[test]
fn in_a_field_the_picker_is_described_and_invalid_and_its_parts_are_not() {
    crate::test_support::fresh_layout_runtime();
    let mut props = crate::FieldProps::props()
        .description("Behind the bars")
        .build();
    props.error = telar::Reactive::constant(vec![String::from("Too light")]);
    let item = crate::field(crate::FieldProps {
        children: telar::Children::one(|| {
            color_picker(ColorPickerProps::props().label("Fill").build())
        }),
        ..props
    })
    .unwrap();
    telar::testing::lay_out(item.layout_node(), 400.0, 600.0);
    let tree = ComponentList::new(item);
    let nodes = exposed(&tree);
    let group = nodes
        .iter()
        .find(|node| node.role == Role::NamedGroup && node.name == "Fill")
        .expect("the picker is a group named by its label");
    assert!(group.invalid);
    assert_eq!(
        group.description.as_deref(),
        Some("Behind the bars Too light")
    );
    let hex = nodes
        .iter()
        .find(|node| node.role == Role::TextInput && node.name == "Hex")
        .expect("the hex field");
    assert!(!hex.invalid);
    assert_eq!(hex.description, None);
}

fn fields_at(width: f32) -> (Rect, Vec<Rect>) {
    crate::test_support::fresh_layout_runtime();
    telar::set_locale(telar::locale_tag!("en"));
    let mut mounted = Mounted {
        tree: laid_out(
            ColorPickerProps::props()
                .label("Color")
                .label_hidden(true)
                .build(),
            width,
            600.0,
        ),
        value: signal(Color::WHITE),
        changes: Rc::new(RefCell::new(Vec::new())),
        commits: Rc::new(RefCell::new(Vec::new())),
    };
    mounted.settle();
    mounted.choose_format("RGB");
    let format = mounted.rect(Role::ComboBox, "Format");
    let channels = ["Red", "Green", "Blue", "Opacity"]
        .map(|name| mounted.rect(Role::SpinButton, name))
        .to_vec();
    (format, channels)
}

/// The fields make room for themselves: beside the format where the picker is wide enough, under it where it is not, and in rows of their own where not even the channels fit on one line.
#[test]
fn the_channel_fields_wrap_where_the_picker_is_narrow() {
    let (format, channels) = fields_at(400.0);
    assert!(channels.iter().all(|field| field.y == format.y), "one line");

    let (format, channels) = fields_at(200.0);
    assert!(
        channels.iter().all(|field| field.y > format.y),
        "under the format"
    );
    assert!(
        channels.iter().all(|field| field.y == channels[0].y),
        "on one line"
    );

    let (_, channels) = fields_at(120.0);
    assert!(channels[2].y > channels[0].y, "the channels wrap");
}

/// Wrapped above the fields, the format select takes its whole line; beside them it keeps its own width.
#[test]
fn the_format_select_takes_its_line_when_alone_on_it() {
    let (format, _) = fields_at(200.0);
    let (beside, _) = fields_at(400.0);
    assert!(
        format.width > beside.width * 2.0,
        "alone: {format:?}, beside: {beside:?}"
    );
}

/// Inside a field with an error, the picker's swatches not pressed are framed in the danger tone, as a radio not chosen is ringed in it, and none of its parts is announced invalid beside it.
#[test]
fn an_invalid_picker_frames_its_swatches_not_pressed_in_the_danger_tone() {
    crate::test_support::fresh_layout_runtime();
    telar::set_locale(telar::locale_tag!("en"));
    focus::clear();
    let value = signal(Color::rgb(1.0, 0.0, 0.0));
    let tree = telar::testing::scoped(move || {
        let control = telar::Children::one(move || {
            color_picker(
                ColorPickerProps::props()
                    .label("Fill")
                    .value(value)
                    .children(swatches(vec![
                        (Color::rgb(1.0, 0.0, 0.0), "Red"),
                        (Color::rgb(0.0, 0.0, 1.0), "Blue"),
                        (Color::rgb(0.0, 1.0, 0.0), "Green"),
                    ]))
                    .build(),
            )
        });
        let mut props = crate::FieldProps::props().build();
        props.error = telar::Reactive::constant(vec![String::from("Pick a darker fill")]);
        let item = crate::field(crate::FieldProps {
            children: control,
            ..props
        })
        .unwrap();
        telar::testing::lay_out(item.layout_node(), 400.0, 600.0);
        ComponentList::new(item)
    });
    telar::relayout_if_dirty();
    let danger = tree
        .commands()
        .iter()
        .filter(|command| {
            matches!(command, telar::DrawCommand::Rect { style, .. }
                if style.border.is_some_and(|border| border.paint.solid_color() == crate::shared::error_ink()))
        })
        .count();
    assert_eq!(danger, 2, "Blue and Green, not the pressed Red");
    let invalid: Vec<String> = telar::inspect::snapshot(&tree.commands())
        .into_iter()
        .filter(|node| node.invalid)
        .map(|node| node.name)
        .collect();
    assert_eq!(invalid, ["Fill"], "the picker alone is announced invalid");
}

/// Runs `check` on a picker showing `start` in a page read left to right, then in one read right to left.
fn read_either_way(start: Color, check: impl Fn(&mut Mounted, Direction)) {
    for direction in [Direction::Ltr, Direction::Rtl] {
        let mut mounted = Mounted::new(start, true);
        telar::set_direction(direction);
        mounted.settle();
        check(&mut mounted, direction);
    }
    telar::set_direction(Direction::Ltr);
}

fn center(rect: Rect) -> Point {
    Point::new(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
}

/// Where the middle of the area's thumb is drawn.
fn area_thumb(mounted: &Mounted) -> Point {
    let thumb = telar::testing::drawn_where(&mounted.tree, |command| match command {
        telar::DrawCommand::Rect { rect, style } => {
            (style.border.is_some() && matches!(style.fill, Some(Paint::Solid(_)))).then_some(*rect)
        }
        _ => None,
    });
    center(thumb.expect("the area's thumb is filled and ringed").rect)
}

/// The color painted at `at` by the gradient laid there: the last of them, over any other.
fn painted_at(mounted: &Mounted, at: Point) -> Color {
    mounted
        .tree
        .commands()
        .iter()
        .rev()
        .find_map(|command| match command {
            telar::DrawCommand::Rect { rect, style } if rect.contains(at.x, at.y) => {
                match style.fill {
                    Some(Paint::Gradient(gradient)) => Some(gradient.color_at(at)),
                    _ => None,
                }
            }
            _ => None,
        })
        .expect("a gradient is painted there")
}

#[test]
fn the_area_s_thumb_stands_on_the_color_it_shows_whichever_way_the_page_reads() {
    let start = from_hsv(
        Hsv {
            h: 120.0,
            s: 0.25,
            v: 0.75,
        },
        1.0,
    );
    read_either_way(start, |mounted, direction| {
        let area = mounted.rect(Role::Slider, "Saturation");
        let stands = |mounted: &Mounted, s: f32, v: f32| {
            let thumb = area_thumb(mounted);
            let (x, y) = (area.x + s * area.width, area.y + (1.0 - v) * area.height);
            assert!(
                (thumb.x - x).abs() < 1.0 && (thumb.y - y).abs() < 1.0,
                "{direction:?}: {thumb:?} for {s} and {v} in {area:?}"
            );
        };
        stands(mounted, 0.25, 0.75);

        mounted.click(area.x + 0.8 * area.width, area.y + 0.6 * area.height);
        let (_, s, v) = to_hsv(mounted.value.get());
        assert!((s - 0.8).abs() < 0.01 && (v - 0.4).abs() < 0.01);
        stands(mounted, 0.8, 0.4);

        mounted.focus(Role::Slider, "Saturation");
        mounted.key(NamedKey::ArrowLeft);
        stands(mounted, 0.79, 0.4);
        mounted.key(NamedKey::ArrowRight);
        mounted.key(NamedKey::ArrowRight);
        stands(mounted, 0.81, 0.4);
    });
}

#[test]
fn a_track_paints_under_its_thumb_the_value_it_holds_whichever_way_the_page_reads() {
    let start = Color::rgba(0.5, 1.0, 0.0, 0.25);
    read_either_way(start, |mounted, direction| {
        let agrees = |mounted: &Mounted| {
            let hue = painted_at(mounted, center(mounted.rect(Role::Slider, "Hue")));
            let opacity = painted_at(mounted, center(mounted.rect(Role::Slider, "Opacity"))).a;
            let value = mounted.value.get();
            let near = |a: f32, b: f32| (a - b).abs() < 0.03;
            assert!(
                near(hue.r, value.r) && near(hue.g, value.g) && near(hue.b, value.b),
                "{direction:?}: {hue:?} under a thumb at {value:?}"
            );
            assert!(
                near(opacity, value.a),
                "{direction:?}: {opacity} under a thumb at {value:?}"
            );
        };
        agrees(mounted);

        for name in ["Hue", "Opacity"] {
            let thumb = center(mounted.rect(Role::Slider, name));
            let pressed = thumb.x
                + mounted.rect(Role::Slider, "Saturation").width / 4.0
                    * match direction {
                        Direction::Ltr => 1.0,
                        Direction::Rtl => -1.0,
                    };
            mounted.click(pressed, thumb.y);
            let at = center(mounted.rect(Role::Slider, name));
            assert!((at.x - pressed).abs() < 2.0, "{direction:?}: {at:?}");
            agrees(mounted);

            mounted.key(NamedKey::ArrowRight);
            mounted.key(NamedKey::ArrowRight);
            mounted.key(NamedKey::ArrowRight);
            let moved = center(mounted.rect(Role::Slider, name));
            assert!(moved.x > at.x, "{direction:?}: {moved:?} after {at:?}");
            agrees(mounted);
        }
    });
}

/// A drag on each part of the picker that changes the color, in the shares of what [`Mounted::hold`] presses.
const DRAGS: [(&str, f32, f32); 3] = [
    ("Saturation", 0.2, 0.8),
    ("Hue", 0.5, 8.0),
    ("Opacity", 0.5, -8.0),
];

/// The area, the hue and the opacity are parts of one color: a drag on any of them is one commit of its transaction, however many moves it made.
#[test]
fn a_drag_on_any_part_is_one_commit() {
    for (part, from, to) in DRAGS {
        let start = Color::rgb(0.5, 0.25, 0.25);
        let mut mounted = Mounted::new(start, true);
        mounted.hold(part, from, to);
        assert!(mounted.changes.borrow().len() > 1, "{part}");
        assert!(mounted.commits.borrow().is_empty(), "{part}");
        mounted.let_go();
        let commits = mounted.commits.borrow().clone();
        assert_eq!(commits, [(start, mounted.value.get())], "{part}");
    }
}

#[test]
fn a_drag_given_up_puts_the_color_back_and_commits_nothing() {
    for (part, from, to) in DRAGS {
        let start = Color::rgb(0.5, 0.25, 0.25);
        let mut mounted = Mounted::new(start, true);
        mounted.hold(part, from, to);
        assert_ne!(mounted.value.get(), start, "{part}");
        mounted.key(NamedKey::Escape);
        mounted.let_go();
        assert_eq!(mounted.value.get(), start, "{part}");
        assert_eq!(mounted.changes.borrow().last(), Some(&start), "{part}");
        assert!(mounted.commits.borrow().is_empty(), "{part}");
    }
}

/// A gray has no hue of its own, so the hue it is shown with moves alone: that is no change of the color, and one given up goes back with the rest.
#[test]
fn a_hue_moved_under_a_gray_changes_no_color_and_goes_back_when_given_up() {
    let mut mounted = Mounted::new(Color::rgb(0.5, 0.5, 0.5), true);
    mounted.hold("Hue", 0.5, 8.0);
    assert!(mounted.reads(Role::Slider, "Hue") > 0.0);
    mounted.key(NamedKey::Escape);
    mounted.let_go();
    assert_eq!(mounted.reads(Role::Slider, "Hue"), 0.0);

    mounted.hold("Hue", 0.5, 8.0);
    mounted.let_go();
    assert!(mounted.reads(Role::Slider, "Hue") > 0.0);
    assert!(mounted.changes.borrow().is_empty());
    assert!(mounted.commits.borrow().is_empty());
}

#[test]
fn a_press_on_the_area_s_thumb_changes_nothing_and_moving_it_starts_from_where_it_stood() {
    let start = Color::from_rgb_u8(51, 102, 153);
    let mut mounted = Mounted::new(start, true);
    let thumb = area_thumb(&mounted);
    mounted.click(thumb.x + 3.0, thumb.y - 3.0);
    assert_eq!(mounted.value.get(), start);
    assert!(mounted.commits.borrow().is_empty());
}

#[test]
fn an_arrow_a_swatch_and_a_typed_color_are_a_commit_each() {
    let mut mounted = Mounted::new(Color::rgb(0.5, 0.25, 0.25), true);
    mounted.focus(Role::Slider, "Saturation");
    mounted.key(NamedKey::ArrowRight);
    assert_eq!(mounted.commits.borrow().len(), 1);
    let blue = center(mounted.rect(Role::Button, "Blue"));
    mounted.click(blue.x, blue.y);
    assert_eq!(mounted.commits.borrow().len(), 2);
    mounted.click(blue.x, blue.y);
    assert_eq!(mounted.commits.borrow().len(), 2, "it was that color");

    mounted.focus(Role::TextInput, "Hex");
    mounted.send(key_with(
        Key::Char('a'),
        ModifiersState {
            is_ctrl: true,
            ..Default::default()
        },
    ));
    for c in "#00ff00".chars() {
        mounted.send(key_with(Key::Char(c), ModifiersState::default()));
    }
    focus::clear();
    mounted.settle();
    assert_eq!(mounted.value.get(), Color::rgb(0.0, 1.0, 0.0));
    assert_eq!(mounted.commits.borrow().len(), 3);
}

#[test]
fn a_drag_on_a_channel_s_number_is_one_commit_of_the_color() {
    let start = Color::from_rgb_u8(51, 102, 153);
    let mut mounted = Mounted::new(start, true);
    mounted.choose_format("RGB");
    let red = center(mounted.rect(Role::SpinButton, "Red"));
    mounted.send(press(f64::from(red.x), f64::from(red.y)));
    mounted.send(telar::testing::moved(red.x + 20.0, red.y));
    mounted.send(telar::testing::moved(red.x + 40.0, red.y));
    mounted.send(release(f64::from(red.x) + 40.0, f64::from(red.y)));
    let commits = mounted.commits.borrow().clone();
    assert_eq!(commits, [(start, Color::from_rgb_u8(61, 102, 153))]);
}
