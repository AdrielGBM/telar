use std::time::Duration;

use telar::testing::{Scoped, advance_time, scoped, settle_motion, texts};
use telar::{
    AvailableSpace, Children, Color, ComponentList, ControlSize, DrawCommand, ImageData,
    ImageSource, LayoutItem, Reactive, ThemeTokens, compute_layout, relayout_if_dirty, set_theme,
    signal,
};

use crate::test_support::fresh_layout_runtime;
use crate::{AvatarGroupProps, AvatarProps, AvatarTokens, avatar, avatar_group};

fn mounted(props: AvatarProps) -> Scoped<ComponentList> {
    fresh_layout_runtime();
    scoped(|| {
        let avatar = avatar(props).unwrap();
        compute_layout(
            avatar.layout_node(),
            AvailableSpace::MaxContent,
            AvailableSpace::MaxContent,
        )
        .unwrap();
        ComponentList::new(avatar)
    })
}

fn named(label: &str) -> AvatarProps {
    AvatarProps::props().label(label.to_string()).build()
}

fn after(tree: &ComponentList, elapsed: Duration) {
    advance_time(elapsed);
    settle_motion();
    relayout_if_dirty();
    let _ = tree.commands();
    relayout_if_dirty();
}

/// The color the avatar fills its shape with where it has no picture.
fn filled(tree: &ComponentList) -> Color {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Rect { style, .. } => style
                .fill
                .map(|fill| fill.solid_color())
                .filter(|fill| fill.a > 0.0),
            _ => None,
        })
        .expect("the avatar fills its shape")
}

fn delay() -> Duration {
    AvatarTokens::default().stand_in_delay()
}

fn picture() -> ImageData {
    ImageData::new(vec![200, 120, 80, 255], 1, 1).expect("one pixel")
}

#[test]
fn with_no_picture_it_draws_the_first_letters_of_the_first_and_last_words() {
    for (label, initials) in [
        ("Tomás de la Rivera", "TR"),
        ("Mira", "M"),
        ("(Ada) Lovelace", "AL"),
        ("élodie martin", "ÉM"),
    ] {
        let tree = mounted(named(label));
        assert_eq!(texts(&tree), [initials], "{label}");
    }
}

#[test]
fn the_initials_of_a_script_whose_letters_join_stand_apart() {
    let tree = mounted(named("ليلى حداد"));
    assert_eq!(texts(&tree), ["ل\u{200C}ح"]);
}

#[test]
fn a_picture_shows_no_initials() {
    let tree = mounted(
        AvatarProps::props()
            .label("Mira Okafor")
            .src(picture())
            .build(),
    );
    assert!(texts(&tree).is_empty(), "{:?}", texts(&tree));
}

#[test]
fn a_picture_that_arrives_before_the_delay_never_shows_the_initials() {
    let source = signal(ImageSource::Loading);
    let tree = mounted(AvatarProps::props().label("Jun Park").src(source).build());
    after(&tree, delay() / 2);
    assert!(texts(&tree).is_empty(), "{:?}", texts(&tree));
    source.set(ImageSource::from(picture()));
    after(&tree, delay());
    assert!(texts(&tree).is_empty(), "{:?}", texts(&tree));
}

#[test]
fn a_picture_still_loading_after_the_delay_shows_the_initials() {
    let tree = mounted(
        AvatarProps::props()
            .label("Jun Park")
            .src(ImageSource::Loading)
            .build(),
    );
    assert!(texts(&tree).is_empty(), "{:?}", texts(&tree));
    after(&tree, delay());
    assert_eq!(texts(&tree), ["JP"]);
}

#[test]
fn the_initials_stay_while_another_picture_loads_in_place_of_one_still_loading() {
    let person = signal(1);
    let source = Reactive::of(move || {
        person.get();
        ImageSource::Loading
    });
    let tree = mounted(AvatarProps::props().label("Jun Park").src(source).build());
    after(&tree, delay());
    assert_eq!(texts(&tree), ["JP"]);
    person.set(2);
    after(&tree, Duration::ZERO);
    assert_eq!(texts(&tree), ["JP"]);
}

#[test]
fn a_picture_that_cannot_be_had_shows_the_initials_at_once() {
    let source = signal(ImageSource::Loading);
    let tree = mounted(AvatarProps::props().label("Jun Park").src(source).build());
    source.set(ImageSource::Failed);
    after(&tree, Duration::ZERO);
    assert_eq!(texts(&tree), ["JP"]);
}

#[test]
fn the_same_label_is_filled_with_the_same_hue_and_another_label_with_another() {
    let tomas = filled(&mounted(named("Tomás Rivera")));
    let again = filled(&mounted(named("Tomás Rivera")));
    assert_eq!(again, tomas);
    let leila = filled(&mounted(named("Leila Haddad")));
    assert_ne!(leila, tomas);
}

#[derive(Clone, ThemeTokens)]
#[theme(default(
    primary,
    on_primary,
    radius,
    spacing,
    icon_size,
    muted,
    scrollbar,
    ink,
    surface,
    surface_alt,
    border,
    success,
    warning,
    error,
    on_error,
    info,
    highlight_low,
    highlight_med,
    highlight_high
))]
struct PlainAvatars {
    #[theme(extension)]
    avatars: AvatarTokens,
}

#[test]
fn a_theme_that_turns_the_name_hues_off_fills_every_avatar_alike() {
    set_theme(PlainAvatars {
        avatars: AvatarTokens {
            name_hues: Some(false),
            ..AvatarTokens::default()
        },
    });
    let tomas = filled(&mounted(named("Tomás Rivera")));
    assert_eq!(filled(&mounted(named("Leila Haddad"))), tomas);
}

#[test]
fn an_indicator_holding_an_icon_leaves_whole_pixels_on_each_side_of_it() {
    let tree = mounted(
        AvatarProps::props()
            .label("Mira Okafor")
            .indicator("Away")
            .indicator_icon("lucide:moon")
            .build(),
    );
    let dot = tree
        .commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Rect { rect, style } if style.border.is_some() => Some(rect.width),
            _ => None,
        })
        .expect("the indicator is a ringed dot");
    let icon = crate::metrics::icon_size(ControlSize::Small);
    let margin = (dot - icon) / 2.0;
    assert!(margin > 0.0 && margin.fract() == 0.0, "{dot} round {icon}");
}

fn grouped(props: AvatarGroupProps) -> Scoped<Result<ComponentList, telar::LayoutError>> {
    fresh_layout_runtime();
    scoped(|| {
        let group = avatar_group(props)?;
        compute_layout(
            group.layout_node(),
            AvailableSpace::MaxContent,
            AvailableSpace::MaxContent,
        )
        .unwrap();
        Ok(ComponentList::new(group))
    })
}

fn people(avatars: impl Fn() -> Vec<AvatarProps> + 'static) -> Children {
    Children::new(move || avatars().into_iter().map(avatar).collect())
}

fn first_fill_width(tree: &ComponentList) -> f32 {
    tree.commands()
        .iter()
        .find_map(|command| match command {
            DrawCommand::Rect { rect, style }
                if style.fill.is_some_and(|fill| fill.solid_color().a > 0.0) =>
            {
                Some(rect.width)
            }
            _ => None,
        })
        .expect("an avatar fills its shape")
}

#[test]
fn nothing_a_group_fills_lets_the_avatar_beneath_show_through() {
    let tree = grouped(
        AvatarGroupProps::props()
            .label("People editing this file")
            .more(3usize)
            .children(people(|| vec![named("Ada Lovelace"), named("Jun Park")]))
            .build(),
    );
    let fills: Vec<Color> = tree
        .as_ref()
        .unwrap()
        .commands()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Rect { style, .. } => style.fill.map(|fill| fill.solid_color()),
            _ => None,
        })
        .filter(|fill| fill.a > 0.0)
        .collect();
    assert!(fills.len() >= 3, "{fills:?}");
    assert!(fills.iter().all(|fill| fill.a == 1.0), "{fills:?}");
}

#[test]
fn the_avatars_of_a_group_are_drawn_at_its_size() {
    let alone = first_fill_width(&mounted(
        AvatarProps::props()
            .label("Ada Lovelace")
            .size(ControlSize::Small)
            .build(),
    ));
    let tree = grouped(
        AvatarGroupProps::props()
            .label("People editing this file")
            .size(ControlSize::Small)
            .children(people(|| vec![named("Ada Lovelace"), named("Jun Park")]))
            .build(),
    );
    assert_eq!(first_fill_width(tree.as_ref().unwrap()), alone);
    drop(tree);
    assert_ne!(alone, first_fill_width(&mounted(named("Ada Lovelace"))));
}

#[test]
fn an_avatar_given_a_size_of_its_own_in_a_group_is_refused() {
    let tree = grouped(
        AvatarGroupProps::props()
            .label("People editing this file")
            .children(people(|| {
                vec![
                    AvatarProps::props()
                        .label("Ada Lovelace")
                        .size(ControlSize::Large)
                        .build(),
                ]
            }))
            .build(),
    );
    let refusal = tree.as_ref().err().expect("refused").to_string();
    assert!(refusal.contains("avatar_group"), "{refusal}");
}

#[test]
fn initials_given_are_drawn_in_place_of_the_worked_out_ones() {
    let tree = mounted(
        AvatarProps::props()
            .label("Dr. Ada Lovelace")
            .initials("AL")
            .build(),
    );
    assert_eq!(texts(&tree), ["AL"]);
}
